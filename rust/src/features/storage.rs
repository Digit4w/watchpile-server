//! O que cada cache ocupa, e como esvaziar um sem tocar no outro.

use axum::{
    Json, Router,
    extract::State,
    routing::{delete, get},
};
use serde::{Deserialize, Serialize};

use super::{art, providers::cache};
use crate::{App, error::Error, session::Admin};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(usage))
        .route("/provider-cache", delete(clear_provider_cache))
        .route("/art-cache", delete(clear_art_cache))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    pub provider_cache: cache::Usage,
    pub art_cache: art::Usage,
}

#[derive(Serialize, Deserialize)]
pub struct Cleared<T> {
    pub cleared: T,
}

async fn usage(_: Admin, State(app): State<App>) -> Result<Json<Storage>, Error> {
    let limit = app.config.art_max_bytes;
    let storage = app
        .db
        .run(move |connection| {
            Ok(Storage {
                provider_cache: cache::usage(connection)?,
                art_cache: art::usage(connection, limit)?,
            })
        })
        .await?;
    Ok(Json(storage))
}

async fn clear_provider_cache(
    _: Admin,
    State(app): State<App>,
) -> Result<Json<Cleared<cache::Usage>>, Error> {
    let cleared = app
        .db
        .run(|connection| Ok(cache::clear(connection)?))
        .await?;
    Ok(Json(Cleared { cleared }))
}

async fn clear_art_cache(
    _: Admin,
    State(app): State<App>,
) -> Result<Json<Cleared<art::Usage>>, Error> {
    let config = app.config.clone();
    let cleared = app
        .db
        .run(move |connection| art::clear(connection, &config.art_dir, config.art_max_bytes))
        .await?;
    Ok(Json(Cleared { cleared }))
}
