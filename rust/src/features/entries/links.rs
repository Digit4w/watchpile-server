//! Os vínculos de uma obra com os provedores, e de qual deles ela fala.

use anyhow::Result;
use axum::{Json, extract::State, http::StatusCode};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Source, not_found, owner_of};
use crate::{
    App,
    error::Error,
    extract::{Body, Path, Validate},
    features::{art, media_types, titles::Title},
    session::User,
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Provider {
    pub slug: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub provider: Provider,
    pub external_id: String,
    /// É deste que a obra fala agora.
    pub effective: bool,
    /// E foi a pessoa quem escolheu.
    pub chosen: bool,
}

struct Owned {
    id: i64,
    media_type: String,
    primary: Option<String>,
}

fn entry(connection: &Connection, id: i64, user_id: i64) -> Result<Owned> {
    connection
        .query_row(
            "SELECT id, media_type, primary_provider FROM entries WHERE id = ?1 AND user_id = ?2",
            [id, user_id],
            |row| {
                Ok(Owned {
                    id: row.get(0)?,
                    media_type: row.get(1)?,
                    primary: row.get(2)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| not_found().into())
}

/// Do mais antigo para o mais novo. Sem escolha, ou com a escolha desvinculada,
/// vale o mais antigo.
fn links_of(connection: &Connection, entry: &Owned) -> rusqlite::Result<Vec<Link>> {
    let mut links: Vec<Link> = connection
        .prepare_cached(
            "SELECT provider, name, external_id FROM external_ids
               JOIN providers ON providers.slug = provider
              WHERE entry_id = ?1 ORDER BY external_ids.created_at, external_ids.id",
        )?
        .query_map([entry.id], |row| {
            let slug: String = row.get(0)?;
            let chosen = entry.primary.as_ref() == Some(&slug);
            Ok(Link {
                provider: Provider {
                    slug,
                    name: row.get(1)?,
                },
                external_id: row.get(2)?,
                effective: chosen,
                chosen,
            })
        })?
        .collect::<Result<_, _>>()?;
    if !links.iter().any(|link| link.effective)
        && let Some(oldest) = links.first_mut()
    {
        oldest.effective = true;
    }
    Ok(links)
}

fn is_linked(connection: &Connection, id: i64, provider: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM external_ids WHERE entry_id = ?1 AND provider = ?2)",
        (id, provider),
        |row| row.get(0),
    )
}

fn not_linked() -> Error {
    Error::not_found("This title is not linked to that provider")
}

pub async fn list(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Link>>, Error> {
    let links = app
        .db
        .run(move |connection| Ok(links_of(connection, &entry(connection, id, user.id)?)?))
        .await?;
    Ok(Json(links))
}

pub async fn set_primary(
    user: User,
    State(app): State<App>,
    Path((id, provider)): Path<(i64, String)>,
) -> Result<Json<Vec<Link>>, Error> {
    let links = app
        .db
        .run(move |connection| {
            let mut entry = entry(connection, id, user.id)?;
            if !is_linked(connection, id, &provider)? {
                return Err(not_linked().into());
            }
            connection.execute(
                "UPDATE entries SET primary_provider = ?1 WHERE id = ?2",
                (&provider, id),
            )?;
            entry.primary = Some(provider);
            Ok(links_of(connection, &entry)?)
        })
        .await?;
    Ok(Json(links))
}

impl Validate for Source {
    fn validate(&self) -> Result<(), String> {
        if self.provider.is_empty() || self.external_id.is_empty() {
            return Err("a link must name a provider and an id".into());
        }
        Ok(())
    }
}

pub async fn create(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(source): Body<Source>,
) -> Result<(StatusCode, Json<Link>), Error> {
    let (link, title) = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            let entry = entry(&transaction, id, user.id)?;
            let known: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM providers WHERE slug = ?1)",
                [&source.provider],
                |row| row.get(0),
            )?;
            if !known {
                return Err(Error::bad_request("Unknown provider").into());
            }
            if !media_types::serves(&transaction, &entry.media_type, &source.provider)? {
                let message = "That provider does not serve this type";
                return Err(Error::bad_request(message).into());
            }
            if is_linked(&transaction, id, &source.provider)? {
                return Err(Error::conflict("This title is already linked to it").into());
            }
            if let Some(other) = owner_of(&transaction, &source, &entry.media_type, user.id)? {
                return Err(Error::Refused(
                    StatusCode::CONFLICT,
                    json!({
                        "message": "Another title in your library already claims it",
                        "entryId": other,
                    }),
                )
                .into());
            }
            transaction.execute(
                "INSERT INTO external_ids (entry_id, provider, external_id, media_type)
                 VALUES (?1, ?2, ?3, ?4)",
                (id, &source.provider, &source.external_id, &entry.media_type),
            )?;
            let link = links_of(&transaction, &entry)?
                .into_iter()
                .find(|link| link.provider.slug == source.provider)
                .ok_or_else(not_linked)?;
            transaction.commit()?;
            Ok((
                link,
                Title {
                    provider: source.provider,
                    external_id: source.external_id,
                    media_type: entry.media_type,
                },
            ))
        })
        .await?;
    art::warm(&app, vec![title]);
    Ok((StatusCode::CREATED, Json(link)))
}

/// A obra fica, com o progresso, as pilhas e o log.
pub async fn remove(
    user: User,
    State(app): State<App>,
    Path((id, provider)): Path<(i64, String)>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            entry(&transaction, id, user.id)?;
            let removed = transaction.execute(
                "DELETE FROM external_ids WHERE entry_id = ?1 AND provider = ?2",
                (id, &provider),
            )?;
            if removed == 0 {
                return Err(not_linked().into());
            }
            transaction.execute(
                "UPDATE entries SET primary_provider = NULL WHERE id = ?1 AND primary_provider = ?2",
                (id, &provider),
            )?;
            transaction.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
