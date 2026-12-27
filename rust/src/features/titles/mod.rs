//! O detalhe de uma obra, servido em dois endereços com a mesma forma: pelo
//! provedor, para a que ainda não é de ninguém, e pela obra, para a que é. As
//! regras e os porquês estão em `src/features/titles/` do servidor Node.

pub mod snapshot;

use anyhow::Result;
use axum::{Json, extract::State, http::StatusCode};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    art,
    providers::{
        definition::{Binding, Provider},
        detail::{self, Link, Reason, Relation, Work},
        fields::encode,
        outbound::Manner,
        units::{self, Group, Unit},
    },
    search::{self, ProviderInfo},
};
use crate::{
    App,
    error::Error,
    extract::{Path, Query},
    session::User,
};

/// Uma obra no catálogo de um provedor. O id só é único dentro do tipo, e por isso
/// o tipo faz parte da identidade.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Title {
    pub provider: String,
    pub external_id: String,
    pub media_type: String,
}

impl Title {
    /// Provedor, id externo e tipo, nesta ordem.
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            provider: row.get(0)?,
            external_id: row.get(1)?,
            media_type: row.get(2)?,
        })
    }
}

/// De qual vínculo a obra fala: o que foi pedido, o que a pessoa escolheu, ou o
/// mais antigo. `None` é obra que não existe, de outra pessoa, ou sem vínculo.
pub fn source_of(
    connection: &Connection,
    entry_id: i64,
    user_id: i64,
    requested: Option<&str>,
) -> rusqlite::Result<Option<Title>> {
    connection
        .prepare_cached(
            "SELECT provider, external_id, entries.media_type
               FROM external_ids JOIN entries ON entries.id = entry_id
              WHERE entry_id = ?1 AND user_id = ?2
              ORDER BY provider IS NOT coalesce(?3, primary_provider),
                       external_ids.created_at, external_ids.id
              LIMIT 1",
        )?
        .query_row((entry_id, user_id, requested), Title::from_row)
        .optional()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub provider: ProviderInfo,
    pub external_id: String,
    pub title: String,
    pub year: Option<i64>,
    pub synopsis: Option<String>,
    pub art: Option<String>,
    pub subtype: Option<String>,
    pub total: Option<i64>,
    pub score: Option<f64>,
    pub votes: Option<i64>,
    pub relations: Vec<Relation>,
    pub recommendations: Vec<Relation>,
    pub links: Vec<Link>,
    pub owned_entry_id: Option<i64>,
    pub unit_groups: Vec<Group>,
    /// Como o provedor chama os grupos. Nulo quando não há nenhum.
    pub unit_group_label: Option<String>,
    pub has_units: bool,
    /// Presente quando o provedor não respondeu, e isto é a cópia guardada.
    pub snapshot: Option<Stale>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stale {
    pub fetched_at: String,
    pub reason: Reason,
}

fn no_such_title() -> Error {
    Error::not_found("The provider has no such title")
}

fn no_units() -> Error {
    Error::not_found("No units to list")
}

fn unavailable(reason: Reason) -> Error {
    Error::Refused(
        StatusCode::SERVICE_UNAVAILABLE,
        json!({ "message": "The provider could not answer", "reason": reason }),
    )
}

/// `owned` é a obra da biblioteca, e é ela que decide de onde vem a arte: a que é
/// da pessoa sai do nosso cache, e a que não é vem direto do provedor.
async fn resolve(
    app: &App,
    title: Title,
    provider: Provider,
    owned: Option<i64>,
) -> Result<Details, Error> {
    let key = title.clone();
    let (binding, tokens) = app
        .db
        .run(move |connection| {
            Ok((
                Binding::find(connection, &key.media_type, &key.provider)?.unwrap_or_default(),
                detail::type_tokens(connection, &key.provider)?,
            ))
        })
        .await?;
    let art = |theirs| match owned {
        Some(id) => Some(format!(
            "/api/entries/{id}/art?source={}",
            encode(&provider.slug)
        )),
        None => theirs,
    };

    let manner = Manner::default();
    let id = title.external_id.as_str();
    let body = match detail::fetch(app, &provider, &binding, id, None, manner).await? {
        Ok(body) => body,
        Err(Reason::NotFound) => return Err(no_such_title()),
        Err(reason) => {
            let key = title.clone();
            let stored = app
                .db
                .run(move |connection| Ok(snapshot::read(connection, &key)?))
                .await?
                .ok_or_else(|| unavailable(reason))?;
            return Ok(Details {
                provider: ProviderInfo::from(&provider),
                external_id: title.external_id,
                art: art(stored.art),
                title: stored.title,
                year: stored.year,
                synopsis: stored.synopsis,
                subtype: stored.subtype,
                total: stored.total,
                score: stored.score,
                votes: stored.votes,
                relations: Vec::new(),
                recommendations: Vec::new(),
                links: Vec::new(),
                owned_entry_id: owned,
                unit_groups: Vec::new(),
                unit_group_label: None,
                has_units: false,
                snapshot: Some(Stale {
                    fetched_at: stored.fetched_at,
                    reason,
                }),
            });
        }
    };

    let map = binding.detail_fields(&provider);
    let related =
        |body: &Value, map| detail::relations(body, map, &provider, &title.media_type, &tokens);
    // Vínculo é complemento: se o endereço dele falhar, a obra aparece sem.
    let relations = match binding.relations_path.as_deref() {
        Some(path) => detail::fetch(app, &provider, &binding, id, Some(path), manner)
            .await?
            .map(|body| related(&body, map.relations.as_ref()))
            .unwrap_or_default(),
        None => related(&body, map.relations.as_ref()),
    };
    let recommendations = related(&body, map.recommendations.as_ref());
    let unit_groups = units::groups(&body, map, &provider);
    let work = Work::read(&body, map, &provider, id);

    let key = title.clone();
    let work = app
        .db
        .run(move |connection| {
            snapshot::write(connection, &key, &work)?;
            Ok(work)
        })
        .await?;
    Ok(Details {
        provider: ProviderInfo::from(&provider),
        external_id: work.external_id,
        title: work.title,
        year: work.year,
        synopsis: work.synopsis,
        art: art(work.art),
        subtype: work.subtype,
        total: work.total,
        score: work.score,
        votes: work.votes,
        relations,
        recommendations,
        links: work.links,
        owned_entry_id: owned,
        unit_group_label: map
            .unit_groups
            .as_ref()
            .filter(|_| !unit_groups.is_empty())
            .and_then(|groups| groups.label.clone()),
        unit_groups,
        has_units: binding.units_path.is_some() && binding.unit_map.is_some(),
        snapshot: None,
    })
}

#[derive(Deserialize)]
pub struct TypeQuery {
    #[serde(rename = "type")]
    media_type: String,
}

pub async fn of_provider(
    user: User,
    State(app): State<App>,
    Path((provider, external_id)): Path<(String, String)>,
    Query(query): Query<TypeQuery>,
) -> Result<Json<Details>, Error> {
    let title = Title {
        provider,
        external_id,
        media_type: query.media_type,
    };
    let key = title.clone();
    let (provider, owned) = app
        .db
        .run(move |connection| {
            let provider = Provider::find(connection, &key.provider)?.ok_or_else(no_such_title)?;
            let id = key.external_id.as_str();
            let owned = search::owned(connection, user.id, &key.provider, &key.media_type, &[id])?;
            Ok((provider, owned.get(id).copied()))
        })
        .await?;
    Ok(Json(resolve(&app, title, provider, owned).await?))
}

pub async fn of_entry(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Details>, Error> {
    let (title, provider) = app
        .db
        .run(move |connection| {
            let title = source_of(connection, id, user.id, None)?.ok_or_else(no_such_title)?;
            let provider =
                Provider::find(connection, &title.provider)?.ok_or_else(no_such_title)?;
            Ok((title, provider))
        })
        .await?;
    Ok(Json(resolve(&app, title, provider, Some(id)).await?))
}

#[derive(Serialize, Deserialize)]
pub struct Units {
    pub units: Vec<Unit>,
}

async fn units_of(app: &App, title: Title, group: Option<i64>) -> Result<Json<Units>, Error> {
    let key = title.clone();
    let (provider, binding) = app
        .db
        .run(move |connection| {
            Ok((
                Provider::find(connection, &key.provider)?.ok_or_else(no_units)?,
                Binding::find(connection, &key.media_type, &key.provider)?.ok_or_else(no_units)?,
            ))
        })
        .await?;
    let units = units::fetch(app, &provider, &binding, &title.external_id, group)
        .await?
        .ok_or_else(no_units)?
        .map_err(|reason| match reason {
            Reason::NotFound => no_units(),
            reason => unavailable(reason),
        })?;
    Ok(Json(Units { units }))
}

#[derive(Deserialize)]
pub struct ProviderUnitsQuery {
    #[serde(rename = "type")]
    media_type: String,
    group: Option<i64>,
}

pub async fn provider_units(
    _: User,
    State(app): State<App>,
    Path((provider, external_id)): Path<(String, String)>,
    Query(query): Query<ProviderUnitsQuery>,
) -> Result<Json<Units>, Error> {
    let title = Title {
        provider,
        external_id,
        media_type: query.media_type,
    };
    units_of(&app, title, query.group).await
}

#[derive(Deserialize)]
pub struct GroupQuery {
    group: Option<i64>,
}

pub async fn entry_units(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(query): Query<GroupQuery>,
) -> Result<Json<Units>, Error> {
    let title = app
        .db
        .run(move |connection| Ok(source_of(connection, id, user.id, None)?.ok_or_else(no_units)?))
        .await?;
    units_of(&app, title, query.group).await
}

/// Relê a obra no provedor, passando por cima do que está guardado.
pub async fn refresh(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, Error> {
    let title = app
        .db
        .run(move |connection| {
            let nothing = || Error::not_found("Nothing to refresh");
            Ok(oldest_link(connection, id, user.id)?.ok_or_else(nothing)?)
        })
        .await?;
    let updated = if app.config.art_cache {
        art::fill(&app, &title, true).await?;
        app.db
            .run(move |connection| Ok(snapshot::spread_total(connection, &title)?))
            .await?
    } else {
        0
    };
    Ok(Json(json!({ "updated": updated })))
}

/// Aqui vale o vínculo mais antigo, e não o escolhido.
fn oldest_link(
    connection: &Connection,
    entry_id: i64,
    user_id: i64,
) -> rusqlite::Result<Option<Title>> {
    connection
        .query_row(
            "SELECT provider, external_id, external_ids.media_type
               FROM external_ids JOIN entries ON entries.id = entry_id
              WHERE entry_id = ?1 AND user_id = ?2 ORDER BY external_ids.id LIMIT 1",
            [entry_id, user_id],
            Title::from_row,
        )
        .optional()
}
