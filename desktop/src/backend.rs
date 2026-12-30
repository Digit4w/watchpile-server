//! O servidor, dentro deste processo. Ele não sabe que está num desktop: o que
//! muda são as mesmas variáveis de ambiente que o container usa.
use anyhow::{Context as _, Result};
use std::path::{Path, PathBuf};
use tokio::runtime::Runtime;
use watchpile_server::Server;
use watchpile_server::api::Installer;
use watchpile_server::config::{Config, DEFAULT_PORT};

pub struct Backend {
    /// As tarefas do servidor vivem nele.
    _runtime: Runtime,
    server: Server,
    pub data_dir: PathBuf,
}

impl Backend {
    /// Sobe com os dados na pasta do app, ou onde o ambiente mandar.
    pub fn start(installer: Option<Installer>) -> Result<Self> {
        Self::start_configured(
            |name| std::env::var(name).ok(),
            |config| {
                config.installer = installer;
                #[cfg(feature = "driver")]
                if let Ok(feed) = std::env::var("WATCHPILE_DRIVER_UPDATE_FEED")
                    && !feed.trim().is_empty()
                {
                    config.update_feed = feed;
                }
            },
        )
    }

    #[cfg(test)]
    pub fn start_with(var: impl Fn(&str) -> Option<String>) -> Result<Self> {
        Self::start_configured(var, |_| {})
    }

    pub fn start_configured(
        var: impl Fn(&str) -> Option<String>,
        configure: impl FnOnce(&mut Config),
    ) -> Result<Self> {
        let default_db = data_dir().map(|dir| dir.join("watchpile.db"));
        let client_dist = client_dist();
        let mut config = Config::from_vars(|name| {
            var(name).or_else(|| match name {
                "WATCHPILE_DB_PATH" => default_db.as_ref()?.to_str().map(str::to_owned),
                // Qualquer porta livre: a janela a descobre sozinha.
                "PORT" => Some("0".to_owned()),
                "WATCHPILE_HOST_CONTROL" => Some("ui".to_owned()),
                "WATCHPILE_CLIENT_DIST_PATH" => client_dist.as_ref()?.to_str().map(str::to_owned),
                _ => None,
            })
        })?;
        // Quem abre de outro aparelho digita o endereço, e ele não pode mudar a cada vez.
        config.open_port = var("PORT")
            .is_none_or(|port| port.trim().is_empty())
            .then_some(DEFAULT_PORT);
        configure(&mut config);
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

/// O client web, para quem abre de outro aparelho. Empacotado ele viaja com o app, e em
/// desenvolvimento é o build do repositório ao lado.
fn client_dist() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        return Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/dist"));
    }
    // Onde o `package.mjs` o deixa em cada sistema.
    let beside = std::env::current_exe().ok()?;
    Some(beside.parent()?.join(if cfg!(target_os = "macos") {
        "../Resources/client-dist"
    } else if cfg!(windows) {
        "client-dist"
    } else {
        "../lib/watchpile/client-dist"
    }))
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
