//! A biblioteca: uma linha por obra, com o estado de quem a tem. As regras e os
//! porquês estão em `src/features/entries/` do servidor Node.

mod links;

pub use links::Link;

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{delete, get, post, put},
};
use rusqlite::{
    Connection, OptionalExtension, Row, ToSql,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    art, import, media_types,
    piles::{Pile, membership},
    search,
    titles::{self, Title},
};
use crate::{
    App,
    db::{Changes, Instant, contains, iso, owns},
    error::Error,
    extract::{Body, Path, Query, Validate, present, search_term},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list).post(create).delete(remove_all))
        .route("/refresh", post(import::refresh_library))
        .route("/fill", post(import::fill_missing))
        .route("/{id}", get(get_by_id).patch(update).delete(remove))
        .route("/{id}/history", get(history))
        .route("/{id}/progress", post(add_progress))
        .route("/{id}/piles", get(list_piles))
        .route("/{id}/links", get(links::list).post(links::create))
        .route("/{id}/links/{provider}", delete(links::remove))
        .route("/{id}/links/{provider}/primary", put(links::set_primary))
        .route("/{id}/art", get(art::serve))
        .route("/{id}/details", get(titles::of_entry))
        .route("/{id}/units", get(titles::entry_units))
        .route("/{id}/refresh", post(titles::refresh))
}

/// Uma obra sem dizer de quem ela é.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub media_type: String,
    pub title: String,
    pub status: Status,
    pub rating: Option<f64>,
    pub notes: Option<String>,
    pub progress: i64,
    pub total: Option<i64>,
    pub time_spent: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    /// O endereço da arte, quando a obra tem vínculo de onde tirá-la.
    pub art: Option<String>,
}

impl Entry {
    pub const COLUMNS: &str = concat!(
        "entries.id, entries.media_type, entries.title, entries.status, entries.rating, ",
        "entries.notes, entries.progress, entries.total, entries.time_spent, ",
        iso!("entries.created_at"),
        ", ",
        iso!("entries.updated_at"),
        ", EXISTS (SELECT 1 FROM external_ids WHERE external_ids.entry_id = entries.id)",
    );

    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let id = row.get(0)?;
        Ok(Self {
            id,
            media_type: row.get(1)?,
            title: row.get(2)?,
            status: row.get(3)?,
            rating: row.get(4)?,
            notes: row.get(5)?,
            progress: row.get(6)?,
            total: row.get(7)?,
            time_spent: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
            art: row
                .get::<_, bool>(11)?
                .then(|| format!("/api/entries/{id}/art")),
        })
    }
}

fn not_found() -> Error {
    Error::not_found("Entry not found")
}

pub fn find(connection: &Connection, id: i64, user_id: i64) -> Result<Entry> {
    connection
        .query_row(
            &format!(
                "SELECT {} FROM entries WHERE id = ?1 AND user_id = ?2",
                Entry::COLUMNS
            ),
            [id, user_id],
            Entry::from_row,
        )
        .optional()?
        .ok_or_else(|| not_found().into())
}

fn require(connection: &Connection, id: i64, user_id: i64) -> Result<()> {
    if owns(connection, "entries", id, user_id)? {
        Ok(())
    } else {
        Err(not_found().into())
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Watching,
    Completed,
    Dropped,
    #[default]
    Planned,
    OnHold,
}

impl ToSql for Status {
    fn to_sql(&self, to: Assign) -> rusqlite::Result<()> {
        match self {
            Self::Watching => "watching",
            Self::Completed => "completed",
            Self::Dropped => "dropped",
            Self::Planned => "planned",
            Self::OnHold => "on-hold",
        }
        .to_sql(to)
    }
}

impl FromSql for Status {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match value.as_str()? {
            "watching" => Self::Watching,
            "completed" => Self::Completed,
            "dropped" => Self::Dropped,
            "planned" => Self::Planned,
            "on-hold" => Self::OnHold,
            _ => return Err(FromSqlError::InvalidType),
        })
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Updated,
    Added,
    Title,
    Rating,
}

impl Sort {
    fn order(self) -> &'static str {
        match self {
            Self::Updated => "entries.updated_at DESC, entries.id DESC",
            Self::Added => "entries.created_at DESC, entries.id DESC",
            Self::Title => "entries.title COLLATE NOCASE, entries.id",
            Self::Rating => "entries.rating DESC NULLS LAST, entries.id",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    media_type: Option<String>,
    status: Option<Status>,
    #[serde(default, deserialize_with = "search_term")]
    q: Option<String>,
    #[serde(default)]
    sort: Sort,
}

async fn list(
    user: User,
    State(app): State<App>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<Entry>>, Error> {
    let entries = app
        .db
        .run(move |connection| {
            let sql = format!(
                r"SELECT {} FROM entries
                   WHERE user_id = ?1
                     AND (?2 IS NULL OR ?2 = '' OR media_type = ?2)
                     AND (?3 IS NULL OR status = ?3)
                     AND (?4 IS NULL OR title LIKE ?4 ESCAPE '\')
                   ORDER BY {}",
                Entry::COLUMNS,
                query.sort.order()
            );
            let title = query.q.as_deref().map(contains);
            let entries = connection
                .prepare_cached(&sql)?
                .query_map(
                    (user.id, query.media_type, query.status, title),
                    Entry::from_row,
                )?
                .collect::<Result<_, _>>()?;
            Ok(entries)
        })
        .await?;
    Ok(Json(entries))
}

fn check_title(title: &str) -> Result<(), String> {
    if title.is_empty() {
        return Err("title must not be empty".into());
    }
    Ok(())
}

fn check_rating(rating: f64) -> Result<(), String> {
    if !(0.0..=10.0).contains(&rating) {
        return Err("rating must be between 0 and 10".into());
    }
    if (rating * 10.0).fract() != 0.0 {
        return Err("Rating accepts at most one decimal place".into());
    }
    Ok(())
}

fn check_total(total: i64) -> Result<(), String> {
    if total < 1 {
        return Err("total must be greater than zero".into());
    }
    Ok(())
}

fn check_media_type(connection: &Connection, slug: &str) -> Result<()> {
    if media_types::exists(connection, slug)? {
        Ok(())
    } else {
        Err(Error::bad_request("Unknown media type").into())
    }
}

/// De onde a obra veio, quando ela foi adicionada pela busca.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    provider: String,
    external_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewEntry {
    media_type: String,
    title: String,
    #[serde(default)]
    status: Status,
    rating: Option<f64>,
    notes: Option<String>,
    total: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    source: Option<Source>,
    #[serde(default)]
    pile_ids: Vec<i64>,
}

impl Validate for NewEntry {
    fn validate(&self) -> Result<(), String> {
        check_title(&self.title)?;
        self.rating.map_or(Ok(()), check_rating)?;
        self.total.map_or(Ok(()), check_total)?;
        match &self.source {
            Some(source) if source.provider.is_empty() || source.external_id.is_empty() => {
                Err("source must name a provider and an id".into())
            }
            _ => Ok(()),
        }
    }
}

/// A obra que esta pessoa já tem com este vínculo.
fn owner_of(
    connection: &Connection,
    source: &Source,
    media_type: &str,
    user_id: i64,
) -> rusqlite::Result<Option<i64>> {
    let id = source.external_id.as_str();
    let owned = search::owned(connection, user_id, &source.provider, media_type, &[id])?;
    Ok(owned.get(id).copied())
}

/// O provedor existe, e esta pessoa ainda não tem esta obra dele? O id externo só
/// identifica a obra junto com o tipo.
fn check_source(
    connection: &Connection,
    source: &Source,
    media_type: &str,
    user_id: i64,
) -> Result<()> {
    let known: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM providers WHERE slug = ?1)",
        [&source.provider],
        |row| row.get(0),
    )?;
    if !known {
        return Err(Error::bad_request("Unknown provider").into());
    }
    let owned = owner_of(connection, source, media_type, user_id)?;
    match owned {
        Some(entry_id) => Err(Error::Refused(
            StatusCode::CONFLICT,
            json!({
                "message": "That title is already in your library",
                "entryId": entry_id,
            }),
        )
        .into()),
        None => Ok(()),
    }
}

/// A obra, o vínculo e as pilhas entram juntos ou não entram.
async fn create(
    user: User,
    State(app): State<App>,
    Body(entry): Body<NewEntry>,
) -> Result<(StatusCode, Json<Entry>), Error> {
    let source = entry.source.as_ref().map(|source| Title {
        provider: source.provider.clone(),
        external_id: source.external_id.clone(),
        media_type: entry.media_type.clone(),
    });
    let created = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            check_media_type(&transaction, &entry.media_type)?;
            if !membership::owns_all(&transaction, &entry.pile_ids, user.id)? {
                return Err(Error::bad_request("Unknown pile").into());
            }
            if let Some(source) = &entry.source {
                check_source(&transaction, source, &entry.media_type, user.id)?;
            }
            transaction.execute(
                "INSERT INTO entries (user_id, media_type, title, status, rating, notes, total)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                (
                    user.id,
                    &entry.media_type,
                    entry.title,
                    entry.status,
                    entry.rating,
                    entry.notes,
                    entry.total,
                ),
            )?;
            let id = transaction.last_insert_rowid();
            if let Some(source) = entry.source {
                transaction.execute(
                    "INSERT INTO external_ids (entry_id, provider, external_id, media_type)
                     VALUES (?1, ?2, ?3, ?4)",
                    (id, source.provider, source.external_id, &entry.media_type),
                )?;
            }
            for pile_id in entry.pile_ids {
                membership::append(&transaction, pile_id, id)?;
            }
            let created = find(&transaction, id, user.id)?;
            transaction.commit()?;
            Ok(created)
        })
        .await?;
    art::warm(&app, source.into_iter().collect());
    Ok((StatusCode::CREATED, Json(created)))
}

async fn get_by_id(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Entry>, Error> {
    let entry = app
        .db
        .run(move |connection| find(connection, id, user.id))
        .await?;
    Ok(Json(entry))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EntryPatch {
    #[serde(default, deserialize_with = "present")]
    media_type: Option<String>,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    status: Option<Status>,
    #[serde(default, deserialize_with = "present")]
    rating: Option<Option<f64>>,
    #[serde(default, deserialize_with = "present")]
    notes: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    total: Option<Option<i64>>,
    /// Em minutos.
    #[serde(default, deserialize_with = "present")]
    time_spent: Option<Option<i64>>,
}

impl Validate for EntryPatch {
    fn validate(&self) -> Result<(), String> {
        self.title.as_deref().map_or(Ok(()), check_title)?;
        self.rating.flatten().map_or(Ok(()), check_rating)?;
        self.total.flatten().map_or(Ok(()), check_total)?;
        if self.time_spent.flatten().is_some_and(|minutes| minutes < 0) {
            return Err("timeSpent must not be negative".into());
        }
        Ok(())
    }
}

async fn update(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(patch): Body<EntryPatch>,
) -> Result<Json<Entry>, Error> {
    let updated = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            if let Some(media_type) = &patch.media_type {
                check_media_type(&transaction, media_type)?;
            }
            require(&transaction, id, user.id)?;
            let mut changes = Changes::default();
            changes.set("media_type", patch.media_type);
            changes.set("title", patch.title);
            changes.set("status", patch.status);
            changes.set("rating", patch.rating);
            changes.set("notes", patch.notes);
            changes.set("total", patch.total);
            changes.set("time_spent", patch.time_spent);
            changes.apply(&transaction, "entries", id)?;
            if patch.status == Some(Status::Completed) {
                membership::drop_from_auto_clearing(&transaction, id)?;
            }
            let updated = find(&transaction, id, user.id)?;
            transaction.commit()?;
            Ok(updated)
        })
        .await?;
    Ok(Json(updated))
}

#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
enum Origin {
    #[default]
    Manual,
    Import,
    Scrobble,
}

impl ToSql for Origin {
    fn to_sql(&self, to: Assign) -> rusqlite::Result<()> {
        match self {
            Self::Manual => "manual",
            Self::Import => "import",
            Self::Scrobble => "scrobble",
        }
        .to_sql(to)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProgressChange {
    delta: i64,
    occurred_at: Option<Instant>,
    #[serde(default)]
    origin: Origin,
}

impl Validate for ProgressChange {
    fn validate(&self) -> Result<(), String> {
        if self.delta == 0 {
            return Err("Delta must not be zero".into());
        }
        Ok(())
    }
}

/// O contador anda e o log ganha uma linha. Correção é outra linha, com delta
/// negativo.
async fn add_progress(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(change): Body<ProgressChange>,
) -> Result<Json<Entry>, Error> {
    let updated = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            let occurred_at = match change.occurred_at {
                Some(instant) => Some(
                    instant
                        .to_seconds(&transaction)?
                        .ok_or_else(|| Error::bad_request("occurredAt is not a date"))?,
                ),
                None => None,
            };
            let entry = find(&transaction, id, user.id)?;
            let progress = entry
                .progress
                .checked_add(change.delta)
                .ok_or_else(|| Error::bad_request("delta is out of range"))?;
            if progress < 0 {
                return Err(Error::unprocessable("Progress cannot go below zero").into());
            }
            if entry.total.is_some_and(|total| progress > total) {
                return Err(Error::unprocessable("Progress cannot go past the known total").into());
            }
            transaction.execute(
                "INSERT INTO event_log (entry_id, type, delta, origin, occurred_at)
                 VALUES (?1, 'progress_delta', ?2, ?3, coalesce(?4, unixepoch()))",
                (id, change.delta, change.origin, occurred_at),
            )?;
            let mut changes = Changes::default();
            changes.set("progress", Some(progress));
            changes.apply(&transaction, "entries", id)?;
            let updated = find(&transaction, id, user.id)?;
            transaction.commit()?;
            Ok(updated)
        })
        .await?;
    Ok(Json(updated))
}

async fn remove(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            require(connection, id, user.id)?;
            connection.execute("DELETE FROM entries WHERE id = ?1", [id])?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
        .map_err(Error::from)
}

/// A biblioteca inteira de quem pediu, e só a dela.
async fn remove_all(user: User, State(app): State<App>) -> Result<Json<Value>, Error> {
    let deleted = app
        .db
        .run(move |connection| {
            Ok(connection.execute("DELETE FROM entries WHERE user_id = ?1", [user.id])?)
        })
        .await?;
    Ok(Json(json!({ "deleted": deleted })))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub started_at: Option<String>,
    pub last_at: Option<String>,
    pub events: i64,
}

/// Quando a obra começou, quando andou por último e quantas vezes andou.
async fn history(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<History>, Error> {
    let history = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            Ok(connection.query_row(
                concat!(
                    "SELECT ",
                    iso!("min(occurred_at)"),
                    ", ",
                    iso!("max(occurred_at)"),
                    ", count(*) FROM event_log WHERE entry_id = ?1 AND type = 'progress_delta'"
                ),
                [id],
                |row| {
                    Ok(History {
                        started_at: row.get(0)?,
                        last_at: row.get(1)?,
                        events: row.get(2)?,
                    })
                },
            )?)
        })
        .await?;
    Ok(Json(history))
}

async fn list_piles(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Pile>>, Error> {
    let piles = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let piles = connection
                .prepare_cached(&format!(
                    "SELECT {} FROM pile_entries JOIN piles ON piles.id = pile_entries.pile_id
                      WHERE pile_entries.entry_id = ?1 ORDER BY piles.name, piles.id",
                    Pile::COLUMNS
                ))?
                .query_map([id], Pile::from_row)?
                .collect::<Result<_, _>>()?;
            Ok(piles)
        })
        .await?;
    Ok(Json(piles))
}
