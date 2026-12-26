//! A capa que a pessoa subiu. Mora no banco, porque não há de onde refazê-la.

use anyhow::Result;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use rusqlite::OptionalExtension;

use super::{PileWithDetails, find, not_found, require};
use crate::{App, error::Error, extract::Path, session::User};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const TYPES: [&str; 3] = ["image/webp", "image/png", "image/jpeg"];

pub fn router() -> Router<App> {
    Router::new()
        .route("/{id}/cover", get(read).put(write).delete(remove))
        .layer(DefaultBodyLimit::max(MAX_BYTES))
}

async fn read(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let (cover, cover_type, updated_at) = app
        .db
        .run(move |connection| {
            Ok(connection
                .query_row(
                    "SELECT cover, cover_type, updated_at FROM piles
                      WHERE id = ?1 AND user_id = ?2 AND cover IS NOT NULL AND cover_type IS NOT NULL",
                    [id, user.id],
                    |row| {
                        Ok((
                            row.get::<_, Vec<u8>>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    },
                )
                .optional()?)
        })
        .await?
        .ok_or_else(not_found)?;

    let etag = format!("W/\"{id}-{}\"", updated_at * 1000);
    if headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|seen| seen.as_bytes() == etag.as_bytes())
    {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let headers = [
        (header::CONTENT_TYPE, cover_type),
        (
            header::CACHE_CONTROL,
            "private, max-age=0, must-revalidate".into(),
        ),
        (header::ETAG, etag),
    ];
    Ok((headers, cover).into_response())
}

async fn write(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<PileWithDetails>, Error> {
    let cover_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .and_then(|value| TYPES.into_iter().find(|known| *known == value.trim()))
        .ok_or_else(|| {
            Error::refused(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                format!("Cover must be one of: {}", TYPES.join(", ")),
            )
        })?;
    let cover = body.map_err(|rejection| match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => Error::refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("Cover must be {MAX_BYTES} bytes or smaller"),
        ),
        status => Error::refused(status, rejection.body_text()),
    })?;
    if cover.is_empty() {
        return Err(Error::refused(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Cover cannot be empty",
        ));
    }
    store(app, user, id, Some((cover, cover_type))).await
}

async fn remove(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<PileWithDetails>, Error> {
    store(app, user, id, None).await
}

async fn store(
    app: App,
    user: User,
    id: i64,
    cover: Option<(Bytes, &'static str)>,
) -> Result<Json<PileWithDetails>, Error> {
    let pile = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            let (cover, cover_type) = cover.unzip();
            connection.execute(
                "UPDATE piles SET cover = ?1, cover_type = ?2, updated_at = unixepoch()
                  WHERE id = ?3",
                (cover.as_deref(), cover_type, id),
            )?;
            find(connection, id, user.id)
        })
        .await?;
    Ok(Json(pile))
}
