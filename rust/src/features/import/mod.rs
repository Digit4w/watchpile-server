//! Trazer a biblioteca de outro lugar, e os outros trabalhos longos que rodam em
//! segundo plano: buscar a arte que falta e reler os provedores. As regras e os
//! porquês estão em `src/features/import/` do servidor Node.

mod anilist;
pub mod apply;
mod csv;
pub mod jobs;
mod mal;
mod run;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::StatusCode,
    routing::{delete, get, post},
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    providers::{
        credentials::{self, Source as Origin},
        definition::Provider,
    },
    titles::Title,
};
use crate::{
    App,
    error::Error,
    extract::{Body, Path, Query, Validate},
    log::Log,
    session::User,
};
use jobs::{Job, Kind, Mode};
use run::Source;

/// O maior arquivo que se aceita.
pub const CSV_MAX_BYTES: usize = 20 * 1024 * 1024;

pub fn router() -> Router<App> {
    let csv = post(from_csv).layer(DefaultBodyLimit::max(CSV_MAX_BYTES));
    Router::new()
        .route("/status", get(status))
        .route("/csv", csv)
        .route("/anilist", post(from_anilist))
        .route("/mal", post(from_mal))
        .route("/{id}/cancel", post(cancel))
        .route("/{id}/dismiss", post(dismiss))
        .route("/history", delete(clear_history))
}

#[derive(Serialize, Deserialize)]
pub struct SourceState {
    pub slug: String,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Status {
    pub sources: Vec<SourceState>,
    /// O import que ocupa o servidor, de quem for. Um por vez.
    pub running: Option<Job>,
    pub mine: bool,
    /// O último desta pessoa.
    pub latest: Option<Job>,
    /// A busca de arte em andamento, ou a que caiu e ninguém dispensou.
    pub enriching: Option<Job>,
    pub refreshing: Option<Job>,
    /// Quantas obras do catálogo estão sem arte ou sem a cópia do detalhe.
    pub pending: usize,
}

fn mal_client_id(connection: &Connection, log: &Log) -> rusqlite::Result<Option<String>> {
    let stored = Provider::find(connection, mal::PROVIDER)?
        .map(|provider| provider.credential_values)
        .unwrap_or_default();
    let found = credentials::resolve(log, mal::PROVIDER, "client_id", &stored);
    Ok((found.source != Origin::None).then_some(found.value))
}

async fn status(user: User, State(app): State<App>) -> Result<Json<Status>, Error> {
    let state = app.clone();
    let status = app
        .db
        .run(move |connection| {
            let has_mal = mal_client_id(connection, &state.log)?.is_some();
            let always = |slug: &str| SourceState {
                slug: slug.to_owned(),
                available: true,
                reason: None,
            };
            let running = jobs::running(connection, Kind::Import)?;
            Ok(Status {
                sources: vec![
                    always("csv"),
                    SourceState {
                        slug: mal::PROVIDER.to_owned(),
                        available: has_mal,
                        reason: (!has_mal).then(|| "not-configured".to_owned()),
                    },
                    always("anilist"),
                ],
                mine: running.as_ref().is_some_and(|job| job.user_id == user.id),
                running,
                latest: jobs::latest(connection, user.id, Kind::Import)?,
                enriching: jobs::latest(connection, user.id, Kind::Enrich)?
                    .filter(Job::needs_attention),
                refreshing: jobs::latest(connection, user.id, Kind::Refresh)?,
                pending: pending(connection, user.id)?.len(),
            })
        })
        .await?;
    Ok(Json(status))
}

#[derive(Deserialize)]
struct ModeQuery {
    #[serde(default)]
    mode: Mode,
}

async fn from_csv(
    user: User,
    State(app): State<App>,
    Query(ModeQuery { mode }): Query<ModeQuery>,
    body: Result<Bytes, BytesRejection>,
) -> Result<(StatusCode, Json<Job>), Error> {
    let body = body.map_err(|rejection| match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => Error::refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "The file is larger than the limit",
        ),
        status => Error::refused(status, rejection.body_text()),
    })?;
    let text = String::from_utf8_lossy(&body).into_owned();
    if text.trim().is_empty() {
        return Err(Error::bad_request("The request body is empty"));
    }
    begin(&app, user.id, Source::Csv(text), mode).await
}

#[derive(Deserialize)]
struct Profile {
    username: String,
}

impl Validate for Profile {
    fn validate(&self) -> Result<(), String> {
        match self.username.trim().encode_utf16().count() {
            1..=64 => Ok(()),
            _ => Err("username must have between 1 and 64 characters".into()),
        }
    }
}

async fn from_anilist(
    user: User,
    State(app): State<App>,
    Query(ModeQuery { mode }): Query<ModeQuery>,
    Body(Profile { username }): Body<Profile>,
) -> Result<(StatusCode, Json<Job>), Error> {
    let username = username.trim().to_owned();
    begin(&app, user.id, Source::Anilist { username }, mode).await
}

async fn from_mal(
    user: User,
    State(app): State<App>,
    Query(ModeQuery { mode }): Query<ModeQuery>,
    Body(Profile { username }): Body<Profile>,
) -> Result<(StatusCode, Json<Job>), Error> {
    let state = app.clone();
    let client_id = app
        .db
        .run(move |connection| Ok(mal_client_id(connection, &state.log)?))
        .await?
        .ok_or_else(|| {
            Error::refused(
                StatusCode::SERVICE_UNAVAILABLE,
                "This server has no Client ID for that source yet",
            )
        })?;
    let username = username.trim().to_owned();
    let source = Source::Mal {
        username,
        client_id,
    };
    begin(&app, user.id, source, mode).await
}

/// 202: o pedido foi aceito, e o trabalho está começando.
async fn begin(
    app: &App,
    user_id: i64,
    source: Source,
    mode: Mode,
) -> Result<(StatusCode, Json<Job>), Error> {
    let slug = source.slug();
    let job = app
        .db
        .run(move |connection| {
            Ok(jobs::start(
                connection,
                user_id,
                Kind::Import,
                Some(slug),
                mode,
            )?)
        })
        .await?
        .ok_or_else(|| Error::conflict("An import is already running on this server"))?;
    run::import(app, &job, source, mode);
    Ok((StatusCode::ACCEPTED, Json(job)))
}

/// Pede para parar. O que já entrou fica.
async fn cancel(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Job>, Error> {
    let job = app
        .db
        .run(move |connection| Ok(jobs::request_cancel(connection, id, user.id)?))
        .await?
        .ok_or_else(|| Error::conflict("There is nothing of yours running to stop"))?;
    Ok(Json(job))
}

/// Tira o aviso de um trabalho que caiu. A linha fica no histórico.
async fn dismiss(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Job>, Error> {
    let job = app
        .db
        .run(move |connection| Ok(jobs::dismiss(connection, id, user.id)?))
        .await?
        .ok_or_else(|| Error::not_found("No such job to dismiss"))?;
    Ok(Json(job))
}

async fn clear_history(user: User, State(app): State<App>) -> Result<Json<Value>, Error> {
    let deleted = app
        .db
        .run(move |connection| Ok(jobs::clear_history(connection, user.id)?))
        .await?;
    Ok(Json(json!({ "deleted": deleted })))
}

/// As obras do catálogo de que esta pessoa tem um vínculo, e que estão sem arte ou
/// sem a cópia do detalhe.
fn pending(connection: &Connection, user_id: i64) -> rusqlite::Result<Vec<Title>> {
    connection
        .prepare_cached(
            "SELECT provider, external_id, link.media_type
               FROM external_ids AS link JOIN entries ON entries.id = entry_id
              WHERE user_id = ?1
                AND NOT (EXISTS (SELECT 1 FROM art_cache AS art
                                  WHERE art.provider = link.provider
                                    AND art.external_id = link.external_id
                                    AND art.media_type = link.media_type)
                     AND EXISTS (SELECT 1 FROM title_snapshots AS copy
                                  WHERE copy.provider = link.provider
                                    AND copy.external_id = link.external_id
                                    AND copy.media_type = link.media_type))
              GROUP BY provider, external_id, link.media_type ORDER BY min(link.id)",
        )?
        .query_map([user_id], Title::from_row)?
        .collect()
}

/// O vínculo mais antigo de cada obra.
fn linked(connection: &Connection, user_id: i64) -> rusqlite::Result<Vec<Title>> {
    connection
        .prepare_cached(
            "SELECT provider, external_id, media_type FROM external_ids
              WHERE id IN (SELECT min(external_ids.id)
                             FROM external_ids JOIN entries ON entries.id = entry_id
                            WHERE user_id = ?1 GROUP BY entry_id)
              ORDER BY entry_id",
        )?
        .query_map([user_id], Title::from_row)?
        .collect()
}

/// Busca a arte e o detalhe que faltam. Serve também para continuar o que parou.
pub async fn fill_missing(
    user: User,
    State(app): State<App>,
) -> Result<(StatusCode, Json<Value>), Error> {
    let titles = app
        .db
        .run(move |connection| Ok(pending(connection, user.id)?))
        .await?;
    if titles.is_empty() {
        return Err(Error::unprocessable("Nothing is missing"));
    }
    let busy = "Something is already filling in";
    sweep(&app, user.id, Kind::Enrich, titles, busy).await
}

/// Relê no provedor cada obra da biblioteca.
pub async fn refresh_library(
    user: User,
    State(app): State<App>,
) -> Result<(StatusCode, Json<Value>), Error> {
    let titles = app
        .db
        .run(move |connection| Ok(linked(connection, user.id)?))
        .await?;
    if titles.is_empty() {
        return Err(Error::unprocessable("Nothing to refresh"));
    }
    let busy = "A refresh is already running";
    sweep(&app, user.id, Kind::Refresh, titles, busy).await
}

async fn sweep(
    app: &App,
    user_id: i64,
    kind: Kind,
    titles: Vec<Title>,
    busy: &str,
) -> Result<(StatusCode, Json<Value>), Error> {
    let total = titles.len();
    let id = run::sweep(app, user_id, kind, None, Mode::Skip, titles)
        .await?
        .ok_or_else(|| Error::conflict(busy))?;
    let started = json!({ "id": id, "total": total });
    Ok((StatusCode::ACCEPTED, Json(started)))
}
