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
use features::{
    art,
    import::jobs,
    network,
    providers::outbound::Outbound,
    updates::download::{self, Downloading},
};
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
    downloading: Downloading,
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
        download::clear_leftovers(&config);
        let db = Db::open(&config.db_path)?;
        db.run(|connection| Ok(jobs::close_interrupted(connection)?))
            .await?;
        let session_secret = db.run(session::load_secret).await?;
        log.hide(&session_secret);

        let settings = config.clone();
        let host = db
            .run(move |connection| Ok(network::intended_host(&settings, connection)?))
            .await?;
        let first = config.open_port.filter(|_| network::allows_remote(&host));
        let first = match first {
            Some(port) => TcpListener::bind((host.as_str(), port)).await.ok(),
            None => None,
        };
        let listener = match first {
            Some(listener) => listener,
            None => TcpListener::bind((host.as_str(), config.port))
                .await
                .with_context(|| format!("cannot listen on {host}:{}", config.port))?,
        };
        let port = listener.local_addr()?.port();

        let app = App(Arc::new(Inner {
            config,
            host: host.clone(),
            db,
            log,
            session_secret,
            outbound: Outbound::new()?,
            filling: art::Filling::default(),
            downloading: Downloading::default(),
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
mod tests {
    use std::net::{Ipv4Addr, TcpListener};

    use super::{Server, config::Config, test::TempDir};

    #[tokio::test]
    async fn keeps_its_address_when_the_network_can_reach_it() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let wanted = taken.local_addr().unwrap().port();
        let port = async |host: &str| {
            let dir = TempDir::new();
            let mut config = Config::from_vars(|name| match name {
                "WATCHPILE_DB_PATH" => Some(dir.path().join("w.db").to_str()?.into()),
                "WATCHPILE_HOST" => Some(host.into()),
                "PORT" => Some("0".into()),
                "LOG_LEVEL" => Some("silent".into()),
                _ => None,
            })
            .unwrap();
            config.open_port = Some(wanted);
            let server = Server::start(config).await.unwrap();
            let port = server.port;
            server.close().unwrap();
            port
        };
        // `127.1` é esta máquina escrita de um jeito que não parece ser, e com ele o
        // teste não se abre à rede de verdade.
        const OPEN: &str = "127.1";
        // Ocupada, ele abre em outra em vez de não abrir.
        assert_ne!(port(OPEN).await, wanted);
        drop(taken);
        // Fechado, a porta de sempre fica para quem a estiver usando.
        assert_ne!(port("127.0.0.1").await, wanted);
        assert_eq!(port(OPEN).await, wanted);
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
