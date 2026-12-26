//! O wizard de primeiro uso. As regras e os porquês estão em
//! `src/features/setup/` do servidor Node.

use anyhow::ensure;
use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::auth::Credentials;
use crate::{
    App,
    error::Error,
    extract::{Body, Validate},
    password,
    session::{self, Admin, User},
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/status", get(status))
        .route("/account", post(account))
        .route("/instance", post(instance))
}

fn has_user(connection: &Connection) -> rusqlite::Result<bool> {
    connection.query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |row| row.get(0))
}

fn is_configured(connection: &Connection) -> rusqlite::Result<bool> {
    let configured_at: Option<Option<i64>> = connection
        .query_row(
            "SELECT instance_setup_at FROM settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    Ok(configured_at.flatten().is_some())
}

#[derive(Serialize)]
struct Status {
    /// O passo que falta: `account`, depois `instance`, depois nenhum.
    pending: Option<&'static str>,
}

async fn status(State(app): State<App>) -> Result<Json<Status>, Error> {
    let pending = app
        .db
        .run(|connection| {
            Ok(if !has_user(connection)? {
                Some("account")
            } else if !is_configured(connection)? {
                Some("instance")
            } else {
                None
            })
        })
        .await?;
    Ok(Json(Status { pending }))
}

async fn account(
    State(app): State<App>,
    Body(credentials): Body<Credentials>,
) -> Result<impl IntoResponse, Error> {
    let secret = app.session_secret.clone();
    let (user, cookie) = app
        .db
        .run(move |connection| {
            if has_user(connection)? {
                return Err(Error::conflict("Setup already completed").into());
            }
            let hash = password::hash(&credentials.password)?;
            let transaction = connection.transaction()?;
            transaction.execute(
                "INSERT INTO users (username, password_hash, is_admin) VALUES (?1, ?2, 1)",
                (&credentials.username, hash),
            )?;
            let user = User {
                id: transaction.last_insert_rowid(),
                username: credentials.username,
                is_admin: true,
            };
            let cookie = session::create(&transaction, &secret, user.id)?;
            transaction.commit()?;
            Ok((user, cookie))
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, cookie)],
        Json(user),
    ))
}

#[derive(Deserialize)]
struct InstanceSetup {
    language: String,
    /// Os tipos que FICAM. A migration já semeou todos, e este passo apaga o resto.
    keep: Vec<String>,
}

impl Validate for InstanceSetup {
    fn validate(&self) -> Result<(), String> {
        if !is_locale(&self.language) {
            return Err("Locale must look like \"en\" or \"pt-BR\"".into());
        }
        if self.keep.is_empty() {
            return Err("Pick at least one media type".into());
        }
        Ok(())
    }
}

/// `en` ou `pt-BR`.
fn is_locale(value: &str) -> bool {
    let (language, region) = match value.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (value, None),
    };
    language.len() == 2
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && region.is_none_or(|region| {
            region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_uppercase())
        })
}

async fn instance(
    _: Admin,
    State(app): State<App>,
    Body(setup): Body<InstanceSetup>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            if is_configured(connection)? {
                return Err(Error::conflict("The instance is already configured").into());
            }
            let keep = json!(setup.keep).to_string();
            let transaction = connection.transaction()?;
            let unknown: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM json_each(?1)
                                 WHERE value NOT IN (SELECT slug FROM media_types))",
                [&keep],
                |row| row.get(0),
            )?;
            if unknown {
                return Err(Error::bad_request("Unknown media type in the selection").into());
            }
            transaction.execute(
                "DELETE FROM media_types WHERE slug NOT IN (SELECT value FROM json_each(?1))",
                [&keep],
            )?;
            let saved = transaction.execute(
                "UPDATE settings SET instance_language = ?1, instance_setup_at = unixepoch()
                  WHERE id = 1",
                [setup.language],
            )?;
            // Um UPDATE que não acha a linha não é erro em SQL, e aqui seria um
            // 204 com nada gravado.
            ensure!(
                saved == 1,
                "settings row is missing, cannot record the setup"
            );
            transaction.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::is_locale;

    #[test]
    fn accepts_only_the_catalog_locale_shape() {
        for value in ["en", "pt-BR"] {
            assert!(is_locale(value), "{value}");
        }
        for value in ["", "EN", "eng", "pt-br", "pt-", "pt-BR-x", "é"] {
            assert!(!is_locale(value), "{value}");
        }
    }
}
