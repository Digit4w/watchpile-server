//! O instalador da versão nova, do GitHub até o disco.
//!
//! O estado mora na memória e o arquivo se apaga no boot seguinte: um nunca existe sem
//! o outro.

use std::{
    io::ErrorKind,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::{fs, io::AsyncWriteExt, time::timeout};
use url::Url;

use super::{anonymous, asset, asset::Asset, is_newer, newest, releases};
use crate::{App, VERSION, config::Config, log::Level};

/// Conexão lenta baixa por muito tempo; a que parou de mandar é que se abandona.
const LONGEST: Duration = Duration::from_secs(2 * 60 * 60);
const SILENCE: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Idle,
    Downloading,
    Ready,
    Failed,
}

/// Quem escreve a frase é a tela.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    /// Nenhum arquivo da release serve esta máquina.
    NoAsset,
    NoRelease,
    Failed,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Download {
    pub state: State,
    pub version: Option<String>,
    pub received: Option<u64>,
    /// Vazio enquanto não se sabe, ou quando quem manda não diz.
    pub total: Option<u64>,
    pub reason: Option<Failure>,
}

#[derive(Default)]
pub struct Downloading(Mutex<Current>);

#[derive(Default)]
struct Current {
    shown: Download,
    file: Option<PathBuf>,
}

impl Downloading {
    fn lock(&self) -> MutexGuard<'_, Current> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn shown(&self) -> Download {
        self.lock().shown.clone()
    }

    /// O instalador pronto. Se alguém o apagou, dá para baixar de novo.
    pub fn file(&self) -> Option<PathBuf> {
        let mut current = self.lock();
        if current.file.as_ref().is_some_and(|file| !file.is_file()) {
            *current = Current::default();
        }
        current.file.clone()
    }

    fn arrived(&self, version: &str, received: u64, total: Option<u64>) {
        self.lock().shown = Download {
            state: State::Downloading,
            version: Some(version.into()),
            received: Some(received),
            total,
            reason: None,
        };
    }
}

/// O que sobrou da atualização que trouxe até esta versão.
pub fn clear_leftovers(config: &Config) {
    if config.installer.is_some() {
        let _ = std::fs::remove_dir_all(&config.update_dir);
    }
}

/// Começa e não espera. Pedir de novo no meio do caminho não começa outro.
pub fn start(app: &App) {
    {
        let mut current = app.downloading.lock();
        if current.shown.state == State::Downloading {
            return;
        }
        *current = Current::default();
        current.shown.state = State::Downloading;
        current.shown.received = Some(0);
    }
    let app = app.clone();
    tokio::spawn(async move {
        let fetched = fetch(&app).await.unwrap_or_else(|error| {
            app.log.write(
                Level::Warn,
                "update download failed",
                json!({ "err": { "message": format!("{error:#}") } }),
            );
            Err(Failure::Failed)
        });
        let mut current = app.downloading.lock();
        match fetched {
            Ok(file) => {
                current.shown.state = State::Ready;
                (current.shown.received, current.shown.total) = (None, None);
                current.file = Some(file);
            }
            Err(reason) => {
                current.shown = Download {
                    state: State::Failed,
                    reason: Some(reason),
                    ..Download::default()
                };
            }
        }
    });
}

/// Pergunta de novo o que há: o que a consulta do dia guardou não diz os arquivos.
async fn fetch(app: &App) -> Result<Result<PathBuf, Failure>> {
    let release = releases(app)
        .await?
        .and_then(newest)
        .filter(|release| is_newer(&release.tag_name, VERSION));
    let Some(release) = release else {
        return Ok(Err(Failure::NoRelease));
    };
    let Some(asset) = asset::for_this_machine(release.assets()) else {
        return Ok(Err(Failure::NoAsset));
    };
    save(app, &release.tag_name, asset).await.map(Ok)
}

async fn save(app: &App, version: &str, asset: Asset) -> Result<PathBuf> {
    let url = Url::parse(&asset.url)?;
    let dir = &app.config.update_dir;
    app.downloading.arrived(version, 0, None);
    if let Err(error) = fs::remove_dir_all(dir).await
        && error.kind() != ErrorKind::NotFound
    {
        return Err(error).context("cannot clear the last download");
    }
    fs::create_dir_all(dir).await?;
    // O nome vem de fora, e a extensão dele é o que faz o sistema saber abrir.
    let safe = |letter: char| letter.is_ascii_alphanumeric() || "-._".contains(letter);
    let name = asset.name.replace(|letter| !safe(letter), "_");
    let path = dir.join(name);

    let mut response = app
        .outbound
        .send(Method::GET, url, anonymous(), None, LONGEST)
        .await?
        .error_for_status()?;
    let total = response.content_length();
    let mut file = fs::File::create(&path).await?;
    let (mut hash, mut received) = (Sha256::new(), 0);
    while let Some(chunk) = timeout(SILENCE, response.chunk())
        .await
        .context("the download stopped coming")??
    {
        file.write_all(&chunk).await?;
        hash.update(&chunk);
        received += chunk.len() as u64;
        app.downloading.arrived(version, received, total);
    }
    file.sync_all().await?;
    // É um programa, e vai rodar.
    let digest = format!("sha256:{}", hex::encode(hash.finalize()));
    if asset.digest.is_some_and(|expected| expected != digest) {
        fs::remove_file(&path).await?;
        bail!("the downloaded file is not the published one");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use axum::{Router, http::StatusCode, response::Redirect, routing::get};
    use serde_json::Value;
    use tokio::{io::AsyncReadExt, net::TcpListener, sync::oneshot};

    use super::*;
    use crate::{Server, features::updates::installer::Installer, test::TempDir};

    const FILE: &[u8] = b"a new version";

    /// Um GitHub com uma release só, e um servidor que o consulta.
    async fn server(dir: &TempDir, tag: &str, digest: Option<&str>, file: Router) -> Server {
        let github = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = github.local_addr().unwrap();
        let named = |name: &str| {
            json!({
                "name": name, "digest": digest,
                "browser_download_url": format!("http://{at}/file"),
            })
        };
        // Um que serve cada máquina em que os testes rodam, e lixo que não derruba o resto.
        let releases = json!([{
            "tag_name": tag, "html_url": "https://example.test/",
            "assets": [
                null, { "name": 7 },
                named("../W-arm64.dmg"), named("../W-x64.dmg"),
                named("../W-arm64.AppImage"), named("../W-x64.AppImage"),
                named("../W-arm64.exe"), named("../W-x64.exe"),
            ],
        }]);
        let github_app = file.route("/releases", get(async || axum::Json::<Value>(releases)));
        tokio::spawn(async move { axum::serve(github, github_app).await });

        let mut config = Config::from_vars(|name| match name {
            "WATCHPILE_DB_PATH" => Some(dir.path().join("w.db").to_str()?.into()),
            "PORT" => Some("0".into()),
            "LOG_LEVEL" => Some("silent".into()),
            _ => None,
        })
        .unwrap();
        config.update_feed = format!("http://{at}/releases");
        config.installer = Some(Installer::new("", |_| Ok(())));
        Server::start(config).await.unwrap()
    }

    async fn ended(app: &App) -> Download {
        for _ in 0..500 {
            let shown = app.downloading.shown();
            if shown.state != State::Downloading {
                return shown;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("still downloading");
    }

    fn whole() -> Router {
        Router::new().route("/file", get(async || FILE))
    }

    fn failed(reason: Failure) -> Download {
        Download {
            state: State::Failed,
            reason: Some(reason),
            ..Download::default()
        }
    }

    #[tokio::test]
    async fn saves_the_published_file_and_only_that_one() {
        let dir = TempDir::new();
        let digest = format!("sha256:{}", hex::encode(Sha256::digest(FILE)));
        let server = server(&dir, "v99.0.0", Some(&digest), whole()).await;
        let app = &server.app;
        assert_eq!(app.downloading.shown(), Download::default());

        // O que sobrou de uma tentativa anterior sai.
        std::fs::create_dir_all(&app.config.update_dir).unwrap();
        std::fs::write(app.config.update_dir.join("old.dmg"), "old").unwrap();
        start(app);
        assert_eq!(app.downloading.shown().state, State::Downloading);
        assert_eq!(app.downloading.file(), None);
        let shown = ended(app).await;
        assert_eq!(shown.state, State::Ready);
        assert_eq!(shown.version.as_deref(), Some("v99.0.0"));
        let file = app.downloading.file().unwrap();
        // O nome tentava sair da pasta.
        assert_eq!(file.parent().unwrap(), app.config.update_dir);
        assert_eq!(std::fs::read(&file).unwrap(), FILE);
        assert_eq!(
            std::fs::read_dir(&app.config.update_dir).unwrap().count(),
            1
        );

        // Apagado por fora, ele deixa de estar pronto.
        std::fs::remove_file(file).unwrap();
        assert_eq!(app.downloading.file(), None);
        assert_eq!(app.downloading.shown(), Download::default());

        // E o próximo boot leva o que sobrar.
        assert!(app.config.update_dir.exists());
        clear_leftovers(&app.config);
        assert!(!app.config.update_dir.exists());
    }

    #[tokio::test]
    async fn refuses_a_file_that_is_not_the_published_one() {
        let dir = TempDir::new();
        let other = format!("sha256:{}", hex::encode(Sha256::digest("other")));
        let server = server(&dir, "v99.0.0", Some(&other), whole()).await;
        start(&server.app);
        assert_eq!(ended(&server.app).await, failed(Failure::Failed));
        assert_eq!(server.app.downloading.file(), None);
        let left = std::fs::read_dir(&server.app.config.update_dir).unwrap();
        assert_eq!(left.count(), 0);
    }

    /// Manda metade, e o resto quando `rest` diz. Sem o resto, a conexão cai.
    async fn halves(rest: oneshot::Receiver<()>) -> Router {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut asked = vec![0; 4096];
            let length = socket.read(&mut asked).await.unwrap();
            let asked = String::from_utf8_lossy(&asked[..length]).to_lowercase();
            assert!(asked.contains("user-agent: watchpile\r\n"), "{asked}");
            let head = b"HTTP/1.1 200 OK\r\ncontent-length: 6\r\n\r\nabc";
            socket.write_all(head).await.unwrap();
            if rest.await.is_ok() {
                socket.write_all(b"def").await.unwrap();
            }
        });
        // O GitHub também manda buscar em outro endereço.
        let elsewhere = Redirect::temporary(&format!("http://{at}/"));
        Router::new().route("/file", get(async || elsewhere))
    }

    #[tokio::test]
    async fn tells_how_much_came_and_never_downloads_twice() {
        for completes in [true, false] {
            let dir = TempDir::new();
            let (go_on, rest) = oneshot::channel();
            let server = server(&dir, "v99.0.0", None, halves(rest).await).await;
            let app = &server.app;
            start(app);
            let half = Download {
                state: State::Downloading,
                version: Some("v99.0.0".into()),
                received: Some(3),
                total: Some(6),
                reason: None,
            };
            for _ in 0..500 {
                if app.downloading.shown() == half {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            start(app);
            assert_eq!(app.downloading.shown(), half);
            if completes {
                go_on.send(()).unwrap();
                assert_eq!(ended(app).await.state, State::Ready);
                let file = app.downloading.file().unwrap();
                assert_eq!(std::fs::read(file).unwrap(), b"abcdef");
            } else {
                drop(go_on);
                assert_eq!(ended(app).await, failed(Failure::Failed));
            }
        }
    }

    #[tokio::test]
    async fn says_why_there_is_nothing_to_install() {
        let refused = Router::new().route("/file", get(async || StatusCode::NOT_FOUND));
        for (tag, file, reason) in [
            ("v0.0.1", whole(), Failure::NoRelease),
            ("v99.0.0", refused, Failure::Failed),
        ] {
            let dir = TempDir::new();
            let server = server(&dir, tag, None, file).await;
            start(&server.app);
            assert_eq!(ended(&server.app).await, failed(reason));
        }
    }
}
