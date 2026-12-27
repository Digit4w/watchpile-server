//! Quem alcança este servidor: só esta máquina, ou a rede toda. As regras e os
//! porquês estão em `src/features/network/` do servidor Node.

use axum::{Json, Router, extract::State, routing::get};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{
    App,
    config::Config,
    error::Error,
    extract::{Body, Validate},
    session::Admin,
};

const ALL_INTERFACES: &str = "0.0.0.0";
const LOOPBACK: &str = "127.0.0.1";

pub fn router() -> Router<App> {
    Router::new().route("/", get(state).put(set))
}

/// O ambiente vence o que o admin gravou, que vence o padrão. Onde a tela oferece
/// o controle o padrão é só a própria máquina, para ele não nascer aberto.
pub fn intended_host(config: &Config, connection: &Connection) -> rusqlite::Result<String> {
    if let Some(host) = &config.host {
        return Ok(host.clone());
    }
    let stored: Option<String> =
        connection.query_row("SELECT bind_host FROM settings WHERE id = 1", [], |row| {
            row.get(0)
        })?;
    let default = if config.host_control {
        LOOPBACK
    } else {
        ALL_INTERFACES
    };
    Ok(stored
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| default.into()))
}

pub fn allows_remote(host: &str) -> bool {
    !matches!(host, LOOPBACK | "::1" | "localhost")
}

/// Por que a tela não pode mudar isto.
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Lock {
    NotOffered,
    SetByEnvironment,
}

fn lock(config: &Config) -> Option<Lock> {
    if !config.host_control {
        Some(Lock::NotOffered)
    } else if config.host.is_some() {
        Some(Lock::SetByEnvironment)
    } else {
        None
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    /// Onde o servidor está ouvindo AGORA. O que foi gravado só vale depois de
    /// reiniciar.
    pub host: String,
    pub allows_remote: bool,
    pub intended_allows_remote: bool,
    pub restart_pending: bool,
    pub lock: Option<Lock>,
}

async fn state(_: Admin, State(app): State<App>) -> Result<Json<Network>, Error> {
    let config = app.config.clone();
    let intended = app
        .db
        .run(move |connection| Ok(intended_host(&config, connection)?))
        .await?;
    Ok(Json(Network {
        host: app.host.clone(),
        allows_remote: allows_remote(&app.host),
        intended_allows_remote: allows_remote(&intended),
        restart_pending: app.host != intended,
        lock: lock(&app.config),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewNetwork {
    allow_remote: bool,
}

impl Validate for NewNetwork {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

async fn set(
    admin: Admin,
    State(app): State<App>,
    Body(NewNetwork { allow_remote }): Body<NewNetwork>,
) -> Result<Json<Network>, Error> {
    match lock(&app.config) {
        Some(Lock::NotOffered) => {
            return Err(Error::conflict(
                "This installation does not decide its bind address here",
            ));
        }
        Some(Lock::SetByEnvironment) => {
            return Err(Error::conflict("WATCHPILE_HOST is set in the environment"));
        }
        None => {}
    }
    let host = if allow_remote {
        ALL_INTERFACES
    } else {
        LOOPBACK
    };
    app.db
        .run(move |connection| {
            connection.execute("UPDATE settings SET bind_host = ?1 WHERE id = 1", [host])?;
            Ok(())
        })
        .await?;
    state(admin, State(app)).await
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::intended_host;
    use crate::config::Config;

    #[test]
    fn the_environment_wins_over_the_stored_host() {
        let resolve = |host: &str, control: &str, stored: Option<&str>| {
            let config = Config::from_vars(|name| match name {
                "WATCHPILE_HOST" => Some(host.into()),
                "WATCHPILE_HOST_CONTROL" => Some(control.into()),
                _ => None,
            })
            .unwrap();
            let connection = Connection::open_in_memory().unwrap();
            connection
                .execute_batch("CREATE TABLE settings (id INTEGER, bind_host TEXT)")
                .unwrap();
            connection
                .execute("INSERT INTO settings VALUES (1, ?1)", [stored])
                .unwrap();
            intended_host(&config, &connection).unwrap()
        };
        assert_eq!(resolve("10.0.0.2", "ui", Some("0.0.0.0")), "10.0.0.2");
        assert_eq!(resolve("", "ui", Some("0.0.0.0")), "0.0.0.0");
        assert_eq!(resolve("", "ui", None), "127.0.0.1");
        assert_eq!(resolve("", "off", None), "0.0.0.0");
    }
}
