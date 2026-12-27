//! O servidor do Watchpile em Rust. Por que ele existe e o que falta estão no
//! `README.md` ao lado.

pub mod api;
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
use features::{art, import::jobs, network, providers::outbound::Outbound};
use log::{Level, Log};

pub const VERSION: &str = env!("WATCHPILE_VERSION");

/// O que toda rota alcança.
#[derive(Clone)]
pub struct App(Arc<Inner>);

pub struct Inner {
    config: Config,
    /// Onde o servidor está ouvindo.
    host: String,
    db: Db,
    log: Log,
    session_secret: String,
    outbound: Outbound,
    filling: art::Filling,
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
        db.run(|connection| Ok(jobs::close_interrupted(connection)?))
            .await?;
        let session_secret = db.run(session::load_secret).await?;
        log.hide(&session_secret);

        let settings = config.clone();
        let host = db
            .run(move |connection| Ok(network::intended_host(&settings, connection)?))
            .await?;
        let listener = TcpListener::bind((host.as_str(), config.port))
            .await
            .with_context(|| format!("cannot listen on {host}:{}", config.port))?;
        let port = listener.local_addr()?.port();

        let app = App(Arc::new(Inner {
            config,
            host: host.clone(),
            db,
            log,
            session_secret,
            outbound: Outbound::new()?,
            filling: art::Filling::default(),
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
}
