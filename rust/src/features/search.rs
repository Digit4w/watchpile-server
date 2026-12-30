//! A busca: um tipo, um provedor. Quando não há onde procurar, a resposta diz por
//! quê, em vez de uma lista vazia. Os porquês estão em `src/features/search/` do
//! servidor Node.

use std::collections::HashMap;

use anyhow::Context;
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    media_types,
    providers::{
        definition::{Binding, Provider},
        outbound::Failure,
        search::{self, Found},
    },
    titles,
};
use crate::{
    App,
    error::Error,
    extract::{Query, search_term},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(search))
        .route("/{provider}/{external_id}", get(titles::of_provider))
        .route(
            "/{provider}/{external_id}/units",
            get(titles::provider_units),
        )
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(rename = "type")]
    media_type: String,
    #[serde(default, deserialize_with = "search_term")]
    q: Option<String>,
    provider: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Results {
    pub results: Vec<Found>,
    pub provider: ProviderInfo,
    /// Quem mais poderia ter respondido.
    pub sources: Vec<ProviderName>,
    /// Dos resultados, o que já é da pessoa: id externo → id da obra.
    pub owned: HashMap<String, i64>,
    pub cached: bool,
}

#[derive(Serialize, Deserialize)]
pub struct ProviderInfo {
    pub slug: String,
    pub name: String,
    pub attribution: Option<String>,
}

impl From<&Provider> for ProviderInfo {
    fn from(provider: &Provider) -> Self {
        Self {
            slug: provider.slug.clone(),
            name: provider.name.clone(),
            attribution: provider.attribution.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ProviderName {
    pub slug: String,
    pub name: String,
}

/// Por que não houve onde procurar.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Obstacle {
    NoProvider,
    NotConfigured,
    RateLimited,
    ProviderRefused,
    ProviderDown,
    Unreachable,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub message: String,
    pub reason: Obstacle,
    /// O que o provedor escreveu.
    pub provider_message: Option<String>,
}

/// Quem responde: o pedido, a preferência da pessoa, o padrão do admin, ou o
/// primeiro por slug. Preferência por quem não serve mais o tipo é ignorada, e o
/// pedido por ele não.
fn choose<'a>(
    associated: &[&'a str],
    requested: Option<&str>,
    preferred: Option<&str>,
    default: Option<&str>,
) -> Option<&'a str> {
    let find = |slug: &str| associated.iter().copied().find(|other| *other == slug);
    match requested {
        Some(requested) => find(requested),
        None => preferred
            .and_then(find)
            .or_else(|| default.and_then(find))
            .or_else(|| associated.first().copied()),
    }
}

/// Quem serve o tipo, por slug.
fn sources(connection: &Connection, media_type: &str) -> rusqlite::Result<Vec<ProviderName>> {
    connection
        .prepare_cached(
            "SELECT slug, name FROM media_type_providers
               JOIN providers ON providers.slug = provider_slug
              WHERE media_type_slug = ?1 ORDER BY slug",
        )?
        .query_map([media_type], |row| {
            Ok(ProviderName {
                slug: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect()
}

/// Destes ids, quais já são obra desta pessoa. O id externo só identifica a obra
/// junto com o tipo.
pub fn owned(
    connection: &Connection,
    user_id: i64,
    provider: &str,
    media_type: &str,
    external_ids: &[&str],
) -> rusqlite::Result<HashMap<String, i64>> {
    connection
        .prepare_cached(
            "SELECT external_id, entry_id FROM external_ids
               JOIN entries ON entries.id = entry_id
              WHERE user_id = ?1 AND provider = ?2 AND external_ids.media_type = ?3
                AND external_id IN (SELECT value FROM json_each(?4))",
        )?
        .query_map(
            (user_id, provider, media_type, json!(external_ids)),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
        .collect()
}

fn unavailable(reason: Obstacle, message: String, provider_message: Option<String>) -> Error {
    Error::Refused(
        StatusCode::SERVICE_UNAVAILABLE,
        json!(Refusal {
            message,
            reason,
            provider_message,
        }),
    )
}

fn no_provider() -> Error {
    unavailable(
        Obstacle::NoProvider,
        "No provider is set up for this media type, so there is nowhere to search. An admin can connect one in settings.".into(),
        None,
    )
}

fn refusal(name: &str, failure: Failure) -> Error {
    let refused = |status, sentence| {
        unavailable(
            Obstacle::ProviderRefused,
            format!("{name} refused the search ({status}). An admin can check its settings."),
            sentence,
        )
    };
    match failure {
        Failure::MissingCredential(_) | Failure::UnsupportedAuth => unavailable(
            Obstacle::NotConfigured,
            format!(
                "{name} needs to be configured before it can be searched. An admin can do that in settings."
            ),
            None,
        ),
        Failure::RateLimited => unavailable(
            Obstacle::RateLimited,
            "Too many searches at once. Try again in a moment.".into(),
            None,
        ),
        Failure::Refused(status, sentence) => refused(status, sentence),
        Failure::TokenRefused(status) => refused(status, None),
        Failure::Down(status) => unavailable(
            Obstacle::ProviderDown,
            format!(
                "{name} is failing on its own side ({status}). Nothing to fix here — try again later."
            ),
            None,
        ),
        Failure::Unreachable | Failure::TokenUnreachable | Failure::NotFound => unavailable(
            Obstacle::Unreachable,
            format!("{name} could not be reached."),
            None,
        ),
    }
}

async fn search(
    user: User,
    State(app): State<App>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Results>, Error> {
    let term = query
        .q
        .ok_or_else(|| Error::bad_request("q must not be empty"))?;
    let media_type = query.media_type.clone();
    let (provider, binding, sources) = app
        .db
        .run(move |connection| {
            if !media_types::exists(connection, &media_type)? {
                return Err(Error::not_found("No media type with that slug").into());
            }
            let sources = sources(connection, &media_type)?;
            let slugs: Vec<&str> = sources.iter().map(|source| source.slug.as_str()).collect();
            if slugs.is_empty() {
                return Err(no_provider().into());
            }
            let preferred: Option<String> = connection
                .query_row(
                    "SELECT provider_slug FROM preferred_search_sources
                      WHERE user_id = ?1 AND media_type_slug = ?2",
                    (user.id, &media_type),
                    |row| row.get(0),
                )
                .optional()?;
            let default: Option<String> = connection.query_row(
                "SELECT default_provider_slug FROM media_types WHERE slug = ?1",
                [&media_type],
                |row| row.get(0),
            )?;
            let requested = query.provider.as_deref();
            let chosen = choose(&slugs, requested, preferred.as_deref(), default.as_deref())
                .ok_or_else(|| {
                    let requested = requested.unwrap_or_default();
                    Error::bad_request(format!("{requested} does not serve \"{media_type}\"."))
                })?;
            let provider = Provider::find(connection, chosen)?.context("no such provider")?;
            let binding =
                Binding::find(connection, &media_type, chosen)?.context("no such pair")?;
            Ok((provider, binding, sources))
        })
        .await?;

    let results = search::search(&app, &provider, &binding, &term)
        .await?
        .map_err(|failure| refusal(&provider.name, failure))?;
    let info = ProviderInfo::from(&provider);
    let (media_type, slug) = (query.media_type, provider.slug);
    let (found, owned) = app
        .db
        .run(move |connection| {
            let ids: Vec<&str> = results
                .found
                .iter()
                .map(|found| found.external_id.as_str())
                .collect();
            let owned = owned(connection, user.id, &slug, &media_type, &ids)?;
            Ok((results.found, owned))
        })
        .await?;
    Ok(Json(Results {
        results: found,
        provider: info,
        sources,
        owned,
        cached: results.cached,
    }))
}

#[cfg(test)]
mod tests {
    use super::choose;

    #[test]
    fn follows_the_request_then_the_preference_then_the_default() {
        let serving = ["anilist", "kitsu", "mal"];
        for (requested, preferred, default, chosen) in [
            (Some("mal"), Some("kitsu"), Some("anilist"), Some("mal")),
            (None, Some("kitsu"), Some("mal"), Some("kitsu")),
            (None, Some("gone"), Some("mal"), Some("mal")),
            (None, None, Some("gone"), Some("anilist")),
            (None, None, None, Some("anilist")),
            // Quem pediu por nome precisa saber que não dá.
            (Some("gone"), Some("kitsu"), Some("mal"), None),
        ] {
            assert_eq!(choose(&serving, requested, preferred, default), chosen);
        }
        assert_eq!(choose(&[], None, None, Some("mal")), None);
    }
}
