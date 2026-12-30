//! O cache de arte das obras, em disco e com teto. Ele se enche quando a arte é
//! pedida, ou logo depois de a obra ganhar um vínculo. As regras e os porquês
//! estão em `src/features/art/` do servidor Node.

use std::{
    collections::HashMap,
    fs, io,
    path::Path as FilePath,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context, Result};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use super::{
    notifications,
    providers::{
        definition::{Binding, FieldMap, Provider},
        detail::{self, Work},
        fields,
        limiter::Patience,
        outbound::{Manner, chain},
    },
    titles::{self, Title, snapshot},
};
use crate::{
    App,
    config::Config,
    error::Error,
    extract::{Path, Query},
    log::Level,
    session::User,
};

/// Um pôster tem dezenas de kilobytes. Isto é só para não guardar um engano.
const MAX_BYTES: usize = 5 * 1024 * 1024;

/// Quem está olhando para a carta espera pouco, e o trabalho de fundo pode esperar.
const ON_SCREEN: Manner = Manner {
    patience: Patience {
        wait: Duration::from_secs(5),
        background: false,
    },
    fresh: false,
};
const IN_BACKGROUND: Patience = Patience {
    wait: Duration::from_secs(60),
    background: true,
};

/// Entre uma obra e outra, para o servidor respirar.
const PAUSE: Duration = Duration::from_millis(100);

/// Quem está buscando qual arte. A carta de uma obra nova pede a dela enquanto o
/// servidor ainda a busca, e sem isto as duas idas gastariam o teto do provedor.
#[derive(Default)]
pub struct Filling(Mutex<HashMap<Title, Turn>>);

type Turn = Arc<tokio::sync::Mutex<()>>;

impl Filling {
    fn turn(&self, title: &Title) -> Turn {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        turns.entry(title.clone()).or_default().clone()
    }
}

struct Image {
    bytes: Vec<u8>,
    content_type: String,
}

#[derive(Deserialize)]
pub struct SourceQuery {
    source: Option<String>,
}

/// Toda falha é 404, porque quem pede é um `<img>`. O motivo vai para o log.
pub async fn serve(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(query): Query<SourceQuery>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let not_found = || Error::not_found("Entry not found");
    let title = app
        .db
        .run(move |connection| {
            let source = query.source.as_deref();
            Ok(titles::source_of(connection, id, user.id, source)?.ok_or_else(not_found)?)
        })
        .await?;
    let etag = format!("W/\"{}\"", &digest(&title)[..16]);
    let known = headers.get(header::IF_NONE_MATCH);
    if known.is_some_and(|known| known.as_bytes() == etag.as_bytes()) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }

    let image = match image_of(&app, &title).await? {
        Ok(image) => image,
        Err(reason) => {
            app.log.write(
                Level::Info,
                "art unavailable",
                json!({ "entryId": id, "provider": title.provider, "reason": reason }),
            );
            return Err(not_found());
        }
    };
    let headers = [
        (header::CONTENT_TYPE, image.content_type),
        (header::CACHE_CONTROL, "private, max-age=604800".to_owned()),
        (header::ETAG, etag),
    ];
    Ok((headers, image.bytes).into_response())
}

/// Por que não há arte, como vai para o log.
type Missing = Value;

async fn definition(app: &App, title: &Title) -> Result<Option<(Provider, Binding)>> {
    let key = title.clone();
    app.db
        .run(move |connection| {
            let binding = Binding::find(connection, &key.media_type, &key.provider)?;
            let provider = Provider::find(connection, &key.provider)?;
            Ok(provider.map(|provider| (provider, binding.unwrap_or_default())))
        })
        .await
}

/// A arte guardada, ou a que o provedor tem agora.
async fn image_of(app: &App, title: &Title) -> Result<Result<Image, Missing>> {
    if let Some(image) = stored(app, title).await? {
        return Ok(Ok(image));
    }
    let turn = app.filling.turn(title);
    let waited = tokio::time::timeout(ON_SCREEN.patience.wait, turn.lock()).await;
    if waited.is_ok()
        && let Some(image) = stored(app, title).await?
    {
        return Ok(Ok(image));
    }
    let Some((provider, binding)) = definition(app, title).await? else {
        return Ok(Err(json!("no-provider")));
    };
    let id = &title.external_id;
    let body = match detail::fetch(app, &provider, &binding, id, None, ON_SCREEN).await? {
        Ok(body) => body,
        Err(reason) => return Ok(Err(json!(reason))),
    };
    let map = binding.detail_fields(&provider);
    match download(app, &provider, map, &body, title).await {
        Ok(image) if app.config.art_cache => Ok(Ok(store(app, title, image).await?)),
        image => Ok(image),
    }
}

async fn stored(app: &App, title: &Title) -> Result<Option<Image>> {
    if !app.config.art_cache {
        return Ok(None);
    }
    let (config, title) = (app.config.clone(), title.clone());
    app.db
        .run(move |connection| Ok(read(connection, &config, &title)?))
        .await
}

/// A imagem para onde o detalhe aponta.
async fn download(
    app: &App,
    provider: &Provider,
    map: &FieldMap,
    body: &Value,
    title: &Title,
) -> Result<Image, Missing> {
    let address = map
        .art
        .as_ref()
        .and_then(|path| fields::art(body, path, provider))
        .and_then(|address| Url::parse(&address).ok())
        .ok_or_else(|| json!("no-art"))?;
    let warn = |message: &str, detail: Value| {
        app.log.write(
            Level::Warn,
            message,
            json!({
                "provider": title.provider, "externalId": title.external_id, "detail": detail,
            }),
        );
    };
    let unreachable = |error: reqwest::Error| {
        warn("art image unreachable", json!(chain(&error.without_url())));
        json!("unreachable")
    };
    let refused = |message, detail| {
        warn(message, detail);
        Err(json!("provider-error"))
    };

    let mut response = app
        .outbound
        .download(address, provider.timeout)
        .await
        .map_err(unreachable)?;
    if !response.status().is_success() {
        return refused("art image refused", json!(response.status().as_u16()));
    }
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    // Uma página de erro guardada como pôster encheria o cache de lixo.
    if !content_type.starts_with("image/") {
        return refused("art response is not an image", json!(content_type));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BYTES {
            return refused("art image size out of range", json!(bytes.len()));
        }
    }
    if bytes.is_empty() {
        return refused("art image size out of range", json!(0));
    }
    Ok(Image {
        bytes,
        content_type,
    })
}

async fn store(app: &App, title: &Title, image: Image) -> Result<Image> {
    let (config, title) = (app.config.clone(), title.clone());
    app.db
        .run(move |connection| {
            write(connection, &config, &title, &image)?;
            Ok(image)
        })
        .await
}

/// Enche o cache de uma obra: a arte e a cópia do detalhe, que saem da mesma
/// resposta. Com `again` busca tudo de novo, mesmo o que já tem. Devolve se foi
/// preciso buscar.
pub async fn fill(app: &App, title: &Title, again: bool) -> Result<bool> {
    if !app.config.art_cache {
        return Ok(false);
    }
    let turn = app.filling.turn(title);
    let _turn = turn.lock().await;
    let key = title.clone();
    let (has_art, has_snapshot): (bool, bool) = app
        .db
        .run(move |connection| {
            Ok(connection.query_row(
                "SELECT EXISTS (SELECT 1 FROM art_cache WHERE provider = ?1
                                   AND external_id = ?2 AND media_type = ?3),
                        EXISTS (SELECT 1 FROM title_snapshots WHERE provider = ?1
                                   AND external_id = ?2 AND media_type = ?3)",
                [&key.provider, &key.external_id, &key.media_type],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        })
        .await?;
    if has_art && has_snapshot && !again {
        return Ok(false);
    }
    let Some((provider, binding)) = definition(app, title).await? else {
        return Ok(false);
    };
    let manner = Manner {
        patience: IN_BACKGROUND,
        fresh: again,
    };
    let id = &title.external_id;
    let Ok(body) = detail::fetch(app, &provider, &binding, id, None, manner).await? else {
        return Ok(true);
    };
    let map = binding.detail_fields(&provider);
    let (key, work) = (title.clone(), Work::read(&body, map, &provider, id));
    app.db
        .run(move |connection| Ok(snapshot::write(connection, &key, &work)?))
        .await?;
    if (!has_art || again)
        && let Ok(image) = download(app, &provider, map, &body, title).await
    {
        store(app, title, image).await?;
    }
    Ok(true)
}

/// O mesmo, para quem tem outras obras na fila: a falha de uma vai para o log.
pub async fn fill_quietly(app: &App, title: &Title, again: bool) {
    let fetched = fill(app, title, again).await.unwrap_or_else(|error| {
        app.log.write(
            Level::Error,
            "art fill failed",
            json!({
                "provider": title.provider,
                "externalId": title.external_id,
                "err": { "message": format!("{error:#}") },
            }),
        );
        true
    });
    if fetched {
        tokio::time::sleep(PAUSE).await;
    }
}

/// Busca as artes depois de responder. Quem adicionou a obra não espera a rede.
pub fn warm(app: &App, titles: Vec<Title>) {
    let app = app.clone();
    tokio::spawn(async move {
        for title in titles {
            fill_quietly(&app, &title, false).await;
        }
    });
}

/// O id vem de terceiro, e um hash não tem como sair da pasta.
fn digest(title: &Title) -> String {
    let Title {
        provider,
        external_id,
        media_type,
    } = title;
    hex::encode(Sha256::digest(format!(
        "{provider} {external_id} {media_type}"
    )))
}

/// Ler marca como usada, que é o que faz a mais esquecida sair primeiro.
fn read(
    connection: &Connection,
    config: &Config,
    title: &Title,
) -> rusqlite::Result<Option<Image>> {
    let row: Option<(i64, String, String)> = connection
        .prepare_cached(
            "SELECT id, file_name, content_type FROM art_cache
              WHERE provider = ?1 AND external_id = ?2 AND media_type = ?3",
        )?
        .query_row(
            [&title.provider, &title.external_id, &title.media_type],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((id, file_name, content_type)) = row else {
        return Ok(None);
    };
    let Ok(bytes) = fs::read(config.art_dir.join(file_name)) else {
        // Alguém apagou o arquivo por fora: o índice acompanha, e a arte volta.
        connection.execute("DELETE FROM art_cache WHERE id = ?1", [id])?;
        return Ok(None);
    };
    connection
        .prepare_cached("UPDATE art_cache SET last_used_at = unixepoch() WHERE id = ?1")?
        .execute([id])?;
    Ok(Some(Image {
        bytes,
        content_type,
    }))
}

fn write(connection: &Connection, config: &Config, title: &Title, image: &Image) -> Result<()> {
    let dir = &config.art_dir;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    make_room(connection, config, image.bytes.len() as i64)?;

    let extension = match &image.content_type {
        kind if kind.contains("png") => "png",
        kind if kind.contains("webp") => "webp",
        _ => "jpg",
    };
    let file_name = format!("{}.{extension}", digest(title));
    let path = dir.join(&file_name);
    fs::write(&path, &image.bytes).with_context(|| format!("cannot write {}", path.display()))?;
    connection.execute(
        "INSERT INTO art_cache (provider, external_id, media_type, file_name, content_type, bytes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (provider, external_id, media_type) DO UPDATE SET
            file_name = excluded.file_name, content_type = excluded.content_type,
            bytes = excluded.bytes, last_used_at = unixepoch()",
        (
            &title.provider,
            &title.external_id,
            &title.media_type,
            file_name,
            &image.content_type,
            image.bytes.len() as i64,
        ),
    )?;
    Ok(())
}

/// Tira as mais esquecidas até a nova caber. Na primeira vez, avisa o admin que o
/// teto foi atingido.
fn make_room(connection: &Connection, config: &Config, incoming: i64) -> Result<()> {
    let limit = i64::try_from(config.art_max_bytes).unwrap_or(i64::MAX);
    // Sai quem, contando da mais recente para trás, não cabe mais.
    let mut statement = connection.prepare_cached(
        "SELECT id, file_name FROM (
            SELECT id, file_name,
                   sum(bytes) OVER (ORDER BY last_used_at DESC, id DESC) AS kept
              FROM art_cache)
          WHERE kept > ?1",
    )?;
    let evicted: Vec<(i64, String)> = statement
        .query_map([limit - incoming], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if evicted.is_empty() {
        return Ok(());
    }
    for (id, file_name) in evicted {
        delete_file(&config.art_dir.join(file_name))?;
        connection.execute("DELETE FROM art_cache WHERE id = ?1", [id])?;
    }
    notifications::emit_once(
        connection,
        "art-cache-full",
        json!({ "limitBytes": limit }),
        "instance:art-cache-full",
    )?;
    Ok(())
}

fn delete_file(path: &FilePath) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot delete {}", path.display()))
        }
        _ => Ok(()),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub files: i64,
    pub bytes: i64,
    pub limit_bytes: u64,
}

pub fn usage(connection: &Connection, limit_bytes: u64) -> rusqlite::Result<Usage> {
    connection.query_row(
        "SELECT count(*), coalesce(sum(bytes), 0) FROM art_cache",
        [],
        |row| {
            Ok(Usage {
                files: row.get(0)?,
                bytes: row.get(1)?,
                limit_bytes,
            })
        },
    )
}

/// Apaga os arquivos e o índice, e devolve o que havia. Só os arquivos que o
/// índice conhece: a pasta pode ser de quem hospeda.
pub fn clear(connection: &Connection, dir: &FilePath, limit_bytes: u64) -> Result<Usage> {
    let usage = usage(connection, limit_bytes)?;
    let mut files = connection.prepare("SELECT file_name FROM art_cache")?;
    for name in files.query_map([], |row| row.get::<_, String>(0))? {
        delete_file(&dir.join(name?))?;
    }
    connection.execute("DELETE FROM art_cache", [])?;
    Ok(usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, test::TempDir};

    fn title(id: &str) -> Title {
        Title {
            provider: "tmdb".into(),
            external_id: id.into(),
            media_type: "movie".into(),
        }
    }

    fn image(bytes: usize) -> Image {
        Image {
            bytes: vec![1; bytes],
            content_type: "image/webp".into(),
        }
    }

    #[tokio::test]
    async fn drops_the_least_recently_used_to_stay_under_the_ceiling() {
        let dir = TempDir::new();
        let mut config = Config::from_vars(|_| None).unwrap();
        config.art_dir = dir.path().join("art");
        config.art_max_bytes = 100;
        let db = Db::open(&dir.path().join("watchpile.db")).unwrap();
        db.run(move |connection| {
            let mut used_at = 0;
            let mut add = |connection: &Connection, id: &str, bytes| {
                write(connection, &config, &title(id), &image(bytes)).unwrap();
                used_at += 1;
                connection
                    .execute(
                        "UPDATE art_cache SET last_used_at = ?1 WHERE external_id = ?2",
                        (used_at, id),
                    )
                    .unwrap();
            };
            add(connection, "a", 40);
            add(connection, "b", 40);
            // Vista agora, a mais antiga deixa de ser a mais esquecida.
            assert!(read(connection, &config, &title("a"))?.is_some());
            add(connection, "c", 40);

            let has = |id| Ok::<_, anyhow::Error>(read(connection, &config, &title(id))?.is_some());
            assert_eq!((has("a")?, has("b")?, has("c")?), (true, false, true));
            assert_eq!(fs::read_dir(&config.art_dir)?.count(), 2);

            // Arquivo apagado por fora não vira arte quebrada.
            fs::remove_file(config.art_dir.join(format!("{}.webp", digest(&title("a")))))?;
            assert!(!has("a")?);

            // O aviso do teto é um só.
            add(connection, "d", 40);
            add(connection, "e", 90);
            let warned: i64 = connection.query_row(
                "SELECT count(*) FROM notifications WHERE kind = 'art-cache-full'",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(warned, 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
