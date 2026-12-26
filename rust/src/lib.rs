//! O servidor do Watchpile em Rust. Por que ele existe e o que falta estão no
//! `README.md` ao lado.

pub mod config;
mod db;
mod error;
mod extract;
mod features;
mod http;
mod log;
mod password;
mod session;

use std::{ops::Deref, sync::Arc};

use anyhow::{Context, Result};
use axum::{ServiceExt, extract::Request};
use serde_json::json;
use tokio::net::TcpListener;

use config::Config;
use db::Db;
use log::{Level, Log};

pub const VERSION: &str = env!("WATCHPILE_VERSION");

/// O que toda rota alcança.
#[derive(Clone)]
pub struct App(Arc<Inner>);

pub struct Inner {
    config: Config,
    db: Db,
    log: Log,
    session_secret: String,
}

impl Deref for App {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

/// O servidor de pé. Quem o subiu é dono do processo, e é quem chama `close`.
pub struct Server {
    pub host: String,
    pub port: u16,
    app: App,
}

impl Server {
    /// Sobe sem saber se está num container ou dentro do desktop.
    pub async fn start(config: Config) -> Result<Self> {
        let log = Log::open(
            config.log_level,
            &config.log_dir,
            config.log_max_bytes,
            config.log_files,
        )
        .with_context(|| format!("cannot write logs to {}", config.log_dir.display()))?;
        let db = Db::open(&config.db_path)?;
        let session_secret = db.run(session::load_secret).await?;
        log.hide(&session_secret);

        let stored: Option<String> = db
            .run(|connection| {
                Ok(connection.query_row(
                    "SELECT bind_host FROM settings WHERE id = 1",
                    [],
                    |row| row.get(0),
                )?)
            })
            .await?;
        let host = resolve_host(&config, stored);
        let listener = TcpListener::bind((host.as_str(), config.port))
            .await
            .with_context(|| format!("cannot listen on {host}:{}", config.port))?;
        let port = listener.local_addr()?.port();

        let app = App(Arc::new(Inner {
            config,
            db,
            log,
            session_secret,
        }));
        let service = ServiceExt::<Request>::into_make_service(http::service(app.clone()));
        // `axum::serve` não termina sozinho: erro de conexão ele trata e segue.
        tokio::spawn(async move { axum::serve(listener, service).await });

        app.log.write(
            Level::Info,
            "Watchpile server listening",
            json!({ "host": host, "port": port }),
        );
        Ok(Self { host, port, app })
    }

    /// Fecha o banco. Requisição em andamento é cortada.
    pub fn close(self) -> Result<()> {
        self.app.db.close()
    }
}

/// O ambiente vence o que o admin gravou, que vence o padrão. Onde a tela oferece
/// o controle o padrão é só a própria máquina, para ele não nascer aberto.
fn resolve_host(config: &Config, stored: Option<String>) -> String {
    let default = if config.host_control {
        "127.0.0.1"
    } else {
        "0.0.0.0"
    };
    config
        .host
        .clone()
        .or(stored)
        .unwrap_or_else(|| default.into())
}

#[cfg(test)]
mod test {
    use std::{env, fs, path::Path, path::PathBuf};

    /// Pasta que some no fim do teste.
    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            let name = crate::session::random_hex::<8>().unwrap();
            let path = env::temp_dir().join(format!("watchpile-{name}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_environment_wins_over_the_stored_host() {
        let resolve = |host: &str, control: &str, stored: Option<&str>| {
            let config = crate::Config::from_vars(|name| match name {
                "WATCHPILE_HOST" => Some(host.into()),
                "WATCHPILE_HOST_CONTROL" => Some(control.into()),
                _ => None,
            })
            .unwrap();
            crate::resolve_host(&config, stored.map(Into::into))
        };
        assert_eq!(resolve("10.0.0.2", "ui", Some("0.0.0.0")), "10.0.0.2");
        assert_eq!(resolve("", "ui", Some("0.0.0.0")), "0.0.0.0");
        assert_eq!(resolve("", "ui", None), "127.0.0.1");
        assert_eq!(resolve("", "off", None), "0.0.0.0");
    }
}
