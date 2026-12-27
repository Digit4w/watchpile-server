//! Se saiu versão nova. As regras e os porquês estão em `src/features/updates/` do
//! servidor Node.
//!
//! Baixar e aplicar é de quem hospeda o servidor, e um container não troca a si
//! mesmo. O desktop em Rust é quem vai trazer essa parte.

use std::{cmp::Reverse, time::Duration};

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use reqwest::{
    Method,
    header::{ACCEPT, HeaderMap, HeaderValue, USER_AGENT},
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use super::providers::outbound::{body_text, chain};
use crate::{
    App, VERSION,
    db::iso,
    error::Error,
    extract::{Body, Validate},
    log::Level,
    session::Admin,
};

const TIMEOUT: Duration = Duration::from_secs(10);

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(state))
        .route("/check", post(check_now).put(set_check))
        .route("/download", post(download))
        .route("/install", post(install))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Updates {
    pub current: String,
    pub enabled: bool,
    pub latest: Option<String>,
    pub latest_url: Option<String>,
    pub checked_at: Option<String>,
    pub update_available: bool,
    can_install: bool,
    install_hint: Option<String>,
    download: Value,
}

impl Updates {
    pub fn read(connection: &Connection) -> rusqlite::Result<Self> {
        connection.query_row(
            &format!(
                "SELECT update_check_enabled, update_latest_version, update_latest_url, {}
                   FROM settings WHERE id = 1",
                iso!("update_checked_at")
            ),
            [],
            |row| {
                let latest: Option<String> = row.get(1)?;
                Ok(Self {
                    current: VERSION.into(),
                    enabled: row.get(0)?,
                    update_available: latest.as_deref().is_some_and(|v| is_newer(v, VERSION)),
                    latest,
                    latest_url: row.get(2)?,
                    checked_at: row.get(3)?,
                    can_install: false,
                    install_hint: None,
                    download: json!({
                        "state": "idle", "version": null, "received": null,
                        "total": null, "reason": null,
                    }),
                })
            },
        )
    }

    /// A versão que vale avisar, e onde ela está.
    pub fn news(self) -> Option<(String, String)> {
        let version = self
            .latest
            .filter(|_| self.enabled && self.update_available)?;
        Some((version, self.latest_url.unwrap_or_default()))
    }
}

async fn read(app: &App) -> Result<Json<Updates>, Error> {
    let updates = app
        .db
        .run(|connection| Ok(Updates::read(connection)?))
        .await?;
    Ok(Json(updates))
}

async fn state(_: Admin, State(app): State<App>) -> Result<Json<Updates>, Error> {
    read(&app).await
}

#[derive(Deserialize)]
struct Check {
    enabled: bool,
}

impl Validate for Check {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Desligar também esquece o que já foi visto: é o gesto de não querer saber.
async fn set_check(
    _: Admin,
    State(app): State<App>,
    Body(Check { enabled }): Body<Check>,
) -> Result<Json<Updates>, Error> {
    app.db
        .run(move |connection| {
            connection.execute(
                "UPDATE settings SET update_check_enabled = ?1,
                        update_latest_version = iif(?1, update_latest_version, NULL),
                        update_latest_url = iif(?1, update_latest_url, NULL)
                  WHERE id = 1",
                [enabled],
            )?;
            Ok(())
        })
        .await?;
    read(&app).await
}

async fn check_now(_: Admin, State(app): State<App>) -> Result<Json<Updates>, Error> {
    if !read(&app).await?.enabled {
        return Err(Error::conflict("Update checking is turned off"));
    }
    check(&app).await?;
    read(&app).await
}

async fn download(_: Admin) -> Error {
    Error::conflict("This install cannot apply an update")
}

async fn install(_: Admin) -> Error {
    Error::conflict("There is no downloaded update to apply")
}

/// Pergunta de novo se a última vez faz mais de um dia, sem ninguém esperar pela
/// resposta. A data é gravada antes, para dois pedidos juntos não perguntarem duas
/// vezes.
pub async fn check_if_stale(app: &App) -> Result<()> {
    let stale = app
        .db
        .run(|connection| {
            Ok(connection.execute(
                "UPDATE settings SET update_checked_at = unixepoch()
                  WHERE id = 1 AND update_check_enabled
                    AND coalesce(update_checked_at, 0) <= unixepoch() - 86400",
                [],
            )? > 0)
        })
        .await?;
    if stale {
        let app = app.clone();
        tokio::spawn(async move {
            if let Err(error) = check(&app).await {
                app.log.write(
                    Level::Error,
                    "update check failed",
                    json!({ "err": { "message": format!("{error:#}") } }),
                );
            }
        });
    }
    Ok(())
}

/// Sem resposta fica valendo o que já se sabia. A data anda do mesmo jeito, senão
/// uma instalação sem internet perguntaria a cada leitura do sino.
async fn check(app: &App) -> Result<()> {
    let releases = releases(app).await?;
    app.db
        .run(move |connection| {
            connection.execute(
                "UPDATE settings SET update_checked_at = unixepoch() WHERE id = 1",
                [],
            )?;
            if let Some(releases) = releases {
                let (version, url) = newest(releases)
                    .map(|release| (release.tag_name, release.html_url))
                    .unzip();
                // Quem desligou enquanto a resposta vinha não quer mais saber.
                connection.execute(
                    "UPDATE settings SET update_latest_version = ?1, update_latest_url = ?2
                      WHERE id = 1 AND update_check_enabled",
                    (version, url),
                )?;
            }
            Ok(())
        })
        .await
}

#[derive(Deserialize, Debug)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: Value,
}

/// `/releases` e não `/releases/latest`, que esconde os pré-lançamentos.
async fn releases(app: &App) -> Result<Option<Vec<Release>>> {
    let url = Url::parse(&format!(
        "https://api.github.com/repos/{}/releases?per_page=10",
        app.config.update_repo
    ))?;
    let headers = HeaderMap::from_iter([
        (
            ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        ),
        // Sem a versão: a tela promete que isto não conta nada da instalação.
        (USER_AGENT, HeaderValue::from_static("Watchpile")),
    ]);
    let warn = |message: &str, fields: Value| app.log.write(Level::Warn, message, fields);
    let answer = async {
        let response = app
            .outbound
            .send(Method::GET, url, headers, None, TIMEOUT)
            .await?;
        Ok::<_, reqwest::Error>((response.status(), body_text(response).await?))
    };
    let (status, body) = match answer.await {
        Ok(answer) => answer,
        Err(error) => {
            let fields = json!({ "err": { "message": chain(&error) } });
            warn("update feed unreachable", fields);
            return Ok(None);
        }
    };
    if !status.is_success() {
        let fields = json!({ "status": status.as_u16() });
        warn("update feed refused", fields);
        return Ok(None);
    }
    let Ok(items) = serde_json::from_str::<Vec<Value>>(&body) else {
        warn("update feed is not a list of releases", json!({}));
        return Ok(None);
    };
    Ok(Some(
        items
            .into_iter()
            .filter_map(|item| serde_json::from_value(item).ok())
            .collect(),
    ))
}

/// A mais nova pela VERSÃO: a ordem da lista é a de criação. Tag que não é uma
/// versão não disputa.
fn newest(releases: Vec<Release>) -> Option<Release> {
    releases
        .into_iter()
        .filter(|release| release.draft != true && version(&release.tag_name).is_some())
        .min_by_key(|release| Reverse(version(&release.tag_name)))
}

/// Número a número. O que não é uma versão nunca é mais nova.
fn is_newer(candidate: &str, installed: &str) -> bool {
    match (version(candidate), version(installed)) {
        (Some(candidate), Some(installed)) => candidate > installed,
        _ => false,
    }
}

/// `v0.2.0-rc.1` é lida como `0.2.0`.
fn version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let numbers = text.split(['-', '+']).next()?;
    let mut parts = numbers.split('.').map(|part| {
        let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse().ok().filter(|_| digits)
    });
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_number_by_number() {
        for (candidate, installed, newer) in [
            ("0.10.0", "0.9.0", true),
            ("0.9.0", "0.10.0", false),
            ("v0.1.0", "0.1.0", false),
            ("v0.2.0", "0.1.0", true),
            ("1.0.0", "0.99.99", true),
            ("0.2.0-rc.1", "0.1.0", true),
            ("0.1.0-rc.1", "0.1.0", false),
            ("0.1.0", "0.1.10", false),
        ] {
            assert_eq!(is_newer(candidate, installed), newer, "{candidate}");
        }
        for junk in ["", "latest", "v", "1", "1.2", "1.2.3.4", "+1.2.3", "1.+2.3"] {
            assert!(!is_newer(junk, "0.1.0"), "{junk}");
            assert!(!is_newer("9.9.9", junk), "{junk}");
        }
    }

    #[test]
    fn picks_the_newest_published_release() {
        let release = |tag: &str, draft: bool| Release {
            tag_name: tag.into(),
            html_url: String::new(),
            draft: draft.into(),
        };
        let found = newest(vec![
            release("nightly", false),
            release("v0.1.0", false),
            release("v0.10.0", false),
            release("v9.0.0", true),
            release("v0.9.0", false),
        ]);
        assert_eq!(found.unwrap().tag_name, "v0.10.0");
        assert!(newest(vec![release("nightly", false)]).is_none());
    }
}
