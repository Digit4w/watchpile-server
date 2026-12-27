//! O servidor, dentro deste processo. Ele não sabe que está num desktop: o que
//! muda são as mesmas variáveis de ambiente que o container usa.
use anyhow::{Context as _, Result};
use std::path::{Path, PathBuf};
use tokio::runtime::Runtime;
use watchpile_server::{Server, config::Config};

pub struct Backend {
    /// As tarefas do servidor vivem nele.
    _runtime: Runtime,
    server: Server,
    pub data_dir: PathBuf,
}

impl Backend {
    /// Sobe com os dados na pasta do app, ou onde o ambiente mandar.
    pub fn start() -> Result<Self> {
        Self::start_with(|name| std::env::var(name).ok())
    }

    pub fn start_with(var: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let default_db = data_dir().map(|dir| dir.join("watchpile.db"));
        let config = Config::from_vars(|name| {
            var(name).or_else(|| match name {
                "WATCHPILE_DB_PATH" => default_db.as_ref()?.to_str().map(str::to_owned),
                // Qualquer porta livre: quem usa o app não digita o endereço.
                "PORT" => Some("0".to_owned()),
                "WATCHPILE_HOST_CONTROL" => Some("ui".to_owned()),
                "WATCHPILE_SERVE_CLIENT" => Some("false".to_owned()),
                _ => None,
            })
        })?;
        let data_dir = config
            .db_path
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("watchpile-server")
            .enable_all()
            .build()?;
        let server = runtime
            .block_on(Server::start(config))
            .context("the server did not start")?;
        Ok(Self {
            _runtime: runtime,
            server,
            data_dir,
        })
    }

    pub fn origin(&self) -> String {
        // Aberto à rede ele escuta em `0.0.0.0`, que não é endereço de destino.
        format!("http://127.0.0.1:{}", self.server.port)
    }

    pub fn close(self) -> Result<()> {
        self.server.close()
    }
}

/// A mesma pasta do app em Electron, para quem troca de um para o outro achar a
/// própria biblioteca. Em desenvolvimento é outra, para não tocar nela.
fn data_dir() -> Option<PathBuf> {
    let name = if cfg!(debug_assertions) {
        "Watchpile Dev"
    } else {
        "Watchpile"
    };
    Some(dirs::config_dir()?.join(name))
}
