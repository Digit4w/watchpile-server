//! Pilhas: agrupamento manual de obras. As regras de produto e os porquês estão
//! em `src/features/piles/` do servidor Node.

mod cover;
mod entries;
pub mod membership;

use anyhow::Result;
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use rusqlite::{Connection, Row};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    db::{Changes, contains, iso, json, owns},
    error::Error,
    extract::{Body, Path, Query, Validate, filled, present, search_term},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(get_by_id).patch(update).delete(remove))
        .merge(entries::router())
        .merge(cover::router())
}

/// Uma pilha sem dizer de quem ela é, e sem os bytes da capa.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pile {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub remove_when_completed: bool,
    pub pinned_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub has_cover: bool,
}

impl Pile {
    pub const COLUMNS: &str = concat!(
        "piles.id, piles.name, piles.description, piles.remove_when_completed, ",
        iso!("piles.pinned_at"),
        ", ",
        iso!("piles.created_at"),
        ", ",
        iso!("piles.updated_at"),
        ", piles.cover IS NOT NULL",
    );

    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
            remove_when_completed: row.get(3)?,
            pinned_at: row.get(4)?,
            created_at: row.get(5)?,
            updated_at: row.get(6)?,
            has_cover: row.get(7)?,
        })
    }
}

/// A pilha com o que o ladrilho desenha: quantas obras tem, e as quatro primeiras.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PileWithDetails {
    #[serde(flatten)]
    pub pile: Pile,
    pub entry_count: i64,
    pub preview: Vec<Preview>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Preview {
    pub id: i64,
    pub title: String,
}

fn select(tail: &str) -> String {
    format!(
        "SELECT {},
                (SELECT count(*) FROM pile_entries WHERE pile_id = piles.id) AS entry_count,
                (SELECT json_group_array(json_object('id', id, 'title', title)) FROM (
                   SELECT entries.id, entries.title
                     FROM pile_entries JOIN entries ON entries.id = pile_entries.entry_id
                    WHERE pile_entries.pile_id = piles.id
                    ORDER BY pile_entries.position, pile_entries.entry_id
                    LIMIT 4))
           FROM piles WHERE piles.user_id = ?1 {tail}",
        Pile::COLUMNS
    )
}

fn with_details(row: &Row) -> rusqlite::Result<PileWithDetails> {
    Ok(PileWithDetails {
        pile: Pile::from_row(row)?,
        entry_count: row.get(8)?,
        preview: json(row, 9)?,
    })
}

fn find(connection: &Connection, id: i64, user_id: i64) -> Result<PileWithDetails> {
    connection
        .query_row(&select("AND piles.id = ?2"), [user_id, id], with_details)
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => not_found().into(),
            error => error.into(),
        })
}

fn not_found() -> Error {
    Error::not_found("Pile not found")
}

fn require(connection: &Connection, id: i64, user_id: i64) -> Result<()> {
    if owns(connection, "piles", id, user_id)? {
        Ok(())
    } else {
        Err(not_found().into())
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Updated,
    Added,
    Name,
    Size,
}

impl Sort {
    fn order(self) -> &'static str {
        match self {
            Self::Updated => "piles.updated_at DESC, piles.id DESC",
            Self::Added => "piles.created_at DESC, piles.id DESC",
            Self::Name => "piles.name COLLATE NOCASE, piles.id",
            Self::Size => "entry_count DESC, piles.id",
        }
    }
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "search_term")]
    q: Option<String>,
    #[serde(default)]
    sort: Sort,
}

async fn list(
    user: User,
    State(app): State<App>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<PileWithDetails>>, Error> {
    let piles = app
        .db
        .run(move |connection| {
            let sql = select(&format!(
                r"AND (?2 IS NULL OR piles.name LIKE ?2 ESCAPE '\') ORDER BY {}",
                query.sort.order()
            ));
            let name = query.q.as_deref().map(contains);
            let piles = connection
                .prepare_cached(&sql)?
                .query_map((user.id, name), with_details)?
                .collect::<Result<_, _>>()?;
            Ok(piles)
        })
        .await?;
    Ok(Json(piles))
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("name must not be empty".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewPile {
    name: String,
    description: Option<String>,
    #[serde(default)]
    remove_when_completed: bool,
}

impl Validate for NewPile {
    fn validate(&self) -> Result<(), String> {
        check_name(&self.name)
    }
}

async fn create(
    user: User,
    State(app): State<App>,
    Body(pile): Body<NewPile>,
) -> Result<(StatusCode, Json<PileWithDetails>), Error> {
    let created = app
        .db
        .run(move |connection| {
            connection.execute(
                "INSERT INTO piles (user_id, name, description, remove_when_completed)
                 VALUES (?1, ?2, ?3, ?4)",
                (
                    user.id,
                    pile.name,
                    filled(pile.description),
                    pile.remove_when_completed,
                ),
            )?;
            find(connection, connection.last_insert_rowid(), user.id)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn get_by_id(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<PileWithDetails>, Error> {
    let pile = app
        .db
        .run(move |connection| find(connection, id, user.id))
        .await?;
    Ok(Json(pile))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PilePatch {
    #[serde(default, deserialize_with = "present")]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    description: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    remove_when_completed: Option<bool>,
    /// O cliente diz a intenção, e quem escolhe o instante é o servidor.
    #[serde(default, deserialize_with = "present")]
    pinned: Option<bool>,
}

impl Validate for PilePatch {
    fn validate(&self) -> Result<(), String> {
        self.name.as_deref().map_or(Ok(()), check_name)
    }
}

async fn update(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(patch): Body<PilePatch>,
) -> Result<Json<PileWithDetails>, Error> {
    let updated = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let now: i64 = connection.query_row("SELECT unixepoch()", [], |row| row.get(0))?;
            let mut changes = Changes::default();
            changes.set("name", patch.name);
            changes.set("description", patch.description.map(filled));
            changes.set("remove_when_completed", patch.remove_when_completed);
            changes.set(
                "pinned_at",
                patch.pinned.map(|pinned| pinned.then_some(now)),
            );
            changes.apply(connection, "piles", id)?;
            find(connection, id, user.id)
        })
        .await?;
    Ok(Json(updated))
}

/// As obras ficam: só o vínculo delas com a pilha cai, em cascata.
async fn remove(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            require(connection, id, user.id)?;
            connection.execute("DELETE FROM piles WHERE id = ?1", [id])?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
        .map_err(Error::from)
}
