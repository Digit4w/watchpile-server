use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, patch},
};
use rusqlite::Connection;
use serde::Deserialize;

use super::{membership, require};
use crate::{
    App,
    error::Error,
    extract::{Body, Move, Path, Validate},
    features::entries::{self, Entry},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/{id}/entries", get(list).post(add))
        .route("/{id}/entries/{entry_id}", patch(reorder).delete(remove))
}

fn entries_of(connection: &Connection, pile_id: i64) -> Result<Vec<Entry>> {
    Ok(connection
        .prepare_cached(&format!(
            "SELECT {} FROM pile_entries JOIN entries ON entries.id = pile_entries.entry_id
              WHERE pile_entries.pile_id = ?1
              ORDER BY pile_entries.position, pile_entries.entry_id",
            Entry::COLUMNS
        ))?
        .query_map([pile_id], Entry::from_row)?
        .collect::<Result<_, _>>()?)
}

fn not_in_pile() -> Error {
    Error::not_found("Entry not found in this pile")
}

async fn list(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Entry>>, Error> {
    let entries = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            entries_of(connection, id)
        })
        .await?;
    Ok(Json(entries))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewMember {
    entry_id: i64,
}

impl Validate for NewMember {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

async fn add(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(NewMember { entry_id }): Body<NewMember>,
) -> Result<(StatusCode, Json<Entry>), Error> {
    let entry = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let entry = entries::find(connection, entry_id, user.id)?;
            let transaction = connection.transaction()?;
            if !membership::append(&transaction, id, entry_id)? {
                return Err(Error::conflict("The entry is already in this pile").into());
            }
            transaction.commit()?;
            Ok(entry)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn reorder(
    user: User,
    State(app): State<App>,
    Path((id, entry_id)): Path<(i64, i64)>,
    Body(Move { after }): Body<Move>,
) -> Result<Json<Vec<Entry>>, Error> {
    let entries = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let is_member = |entry_id: i64| {
                connection.query_row(
                    "SELECT EXISTS (SELECT 1 FROM pile_entries
                                     WHERE pile_id = ?1 AND entry_id = ?2)",
                    [id, entry_id],
                    |row| row.get::<_, bool>(0),
                )
            };
            if !is_member(entry_id)? {
                return Err(not_in_pile().into());
            }
            if let Some(after) = after {
                if after == entry_id {
                    return Err(Error::unprocessable("An entry cannot sit behind itself").into());
                }
                if !is_member(after)? {
                    return Err(Error::unprocessable("Anchor entry is not in this pile").into());
                }
            }
            let transaction = connection.transaction()?;
            membership::reorder(&transaction, id, entry_id, after)?;
            transaction.commit()?;
            entries_of(connection, id)
        })
        .await?;
    Ok(Json(entries))
}

async fn remove(
    user: User,
    State(app): State<App>,
    Path((id, entry_id)): Path<(i64, i64)>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let transaction = connection.transaction()?;
            if !membership::take_out(&transaction, id, entry_id)? {
                return Err(not_in_pile().into());
            }
            transaction.commit()?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
        .map_err(Error::from)
}
