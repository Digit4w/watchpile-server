//! O que cada pessoa escolheu para si: quais tipos o app oferece a ela, e quem
//! responde a busca de cada um. As regras e os porquês estão em
//! `src/features/preferences/` do servidor Node.

use std::collections::BTreeMap;

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, put},
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::media_types;
use crate::{
    App,
    error::Error,
    extract::{Body, Path, Validate},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/media-types", get(media_types).put(set_media_types))
        .route("/search-sources", get(search_sources))
        .route("/search-sources/{media_type}", put(set_search_source))
}

/// O que está ESCONDIDO: tipo criado depois nasce visível para todo mundo.
#[derive(Serialize, Deserialize)]
pub struct Visibility {
    pub hidden: Vec<String>,
}

impl Validate for Visibility {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

fn visibility_of(connection: &Connection, user_id: i64) -> Result<Visibility> {
    let hidden = connection
        .prepare_cached(
            "SELECT media_type_slug FROM hidden_media_types WHERE user_id = ?1 ORDER BY 1",
        )?
        .query_map([user_id], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(Visibility { hidden })
}

async fn media_types(user: User, State(app): State<App>) -> Result<Json<Visibility>, Error> {
    let visibility = app
        .db
        .run(move |connection| visibility_of(connection, user.id))
        .await?;
    Ok(Json(visibility))
}

async fn set_media_types(
    user: User,
    State(app): State<App>,
    Body(Visibility { hidden }): Body<Visibility>,
) -> Result<Json<Visibility>, Error> {
    let visibility = app
        .db
        .run(move |connection| {
            let hidden = json!(hidden);
            let (unknown, visible): (bool, i64) = connection.query_row(
                "SELECT
                   EXISTS (SELECT 1 FROM json_each(?1)
                            WHERE value NOT IN (SELECT slug FROM media_types)),
                   (SELECT count(*) FROM media_types
                     WHERE slug NOT IN (SELECT value FROM json_each(?1)))",
                [&hidden],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if unknown {
                return Err(Error::bad_request("Unknown media type in the selection").into());
            }
            // Sem tipo nenhum à vista não há como criar obra nem buscar.
            if visible == 0 {
                return Err(Error::bad_request("Keep at least one media type visible").into());
            }
            let transaction = connection.transaction()?;
            transaction.execute(
                "DELETE FROM hidden_media_types WHERE user_id = ?1",
                [user.id],
            )?;
            transaction.execute(
                "INSERT INTO hidden_media_types (user_id, media_type_slug)
                 SELECT DISTINCT ?1, value FROM json_each(?2)",
                (user.id, &hidden),
            )?;
            transaction.commit()?;
            visibility_of(connection, user.id)
        })
        .await?;
    Ok(Json(visibility))
}

#[derive(Serialize, Deserialize)]
pub struct SearchSources {
    /// Tipo → provedor. Só o que a pessoa escolheu.
    pub sources: BTreeMap<String, String>,
}

/// Escolha por um provedor que deixou de servir o tipo não conta.
fn sources_of(connection: &Connection, user_id: i64) -> Result<SearchSources> {
    let sources = connection
        .prepare_cached(
            "SELECT media_type_slug, provider_slug
               FROM preferred_search_sources
               JOIN media_type_providers USING (media_type_slug, provider_slug)
              WHERE user_id = ?1",
        )?
        .query_map([user_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(SearchSources { sources })
}

async fn search_sources(user: User, State(app): State<App>) -> Result<Json<SearchSources>, Error> {
    let sources = app
        .db
        .run(move |connection| sources_of(connection, user.id))
        .await?;
    Ok(Json(sources))
}

#[derive(Deserialize)]
struct SourceChoice {
    /// Nulo desfaz a escolha, e a busca volta a seguir o padrão da instância.
    #[serde(deserialize_with = "Option::deserialize")]
    provider: Option<String>,
}

impl Validate for SourceChoice {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

async fn set_search_source(
    user: User,
    State(app): State<App>,
    Path(media_type): Path<String>,
    Body(SourceChoice { provider }): Body<SourceChoice>,
) -> Result<Json<SearchSources>, Error> {
    let sources = app
        .db
        .run(move |connection| {
            if !media_types::exists(connection, &media_type)? {
                return Err(Error::not_found("No media type with that slug").into());
            }
            match provider {
                None => connection.execute(
                    "DELETE FROM preferred_search_sources
                      WHERE user_id = ?1 AND media_type_slug = ?2",
                    (user.id, media_type),
                )?,
                Some(provider) => {
                    if !media_types::serves(connection, &media_type, &provider)? {
                        return Err(Error::bad_request(
                            "That provider does not serve that media type",
                        )
                        .into());
                    }
                    connection.execute(
                        "INSERT INTO preferred_search_sources
                           (user_id, media_type_slug, provider_slug)
                         VALUES (?1, ?2, ?3)
                         ON CONFLICT (user_id, media_type_slug)
                         DO UPDATE SET provider_slug = excluded.provider_slug",
                        (user.id, media_type, provider),
                    )?
                }
            };
            sources_of(connection, user.id)
        })
        .await?;
    Ok(Json(sources))
}
