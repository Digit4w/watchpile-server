//! Os tipos de mídia que esta instalação conhece. São vocabulário da instância:
//! todo mundo lê, e só o admin escreve. As regras e os porquês estão em
//! `src/features/media-types/` do servidor Node.

mod icons;
mod slug;

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, patch, put},
};
use indexmap::IndexMap;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    App,
    db::{self, Changes},
    error::Error,
    extract::{Body, Path, Query, Validate, check_locale, filled, present},
    session::{Admin, User},
};

pub use icons::ICONS;

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/templates", get(templates))
        .route("/{slug}", patch(update).delete(remove))
        .route("/{slug}/providers/{provider}", put(link).delete(unlink))
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedName {
    pub name: String,
    pub plural: String,
    pub progress_unit: Option<String>,
}

/// O nome em cada idioma. A ordem importa: na falta de um idioma melhor, vale o
/// primeiro.
pub type Names = IndexMap<String, LocalizedName>;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MediaType {
    pub slug: String,
    pub icon: String,
    pub counts_progress: bool,
    pub tracks_time: bool,
    /// Quem pode responder a busca deste tipo.
    pub providers: Vec<String>,
    /// Quem responde. Nulo quando há mais de um e ninguém escolheu.
    pub effective_provider: Option<String>,
    pub entry_count: i64,
    #[serde(flatten)]
    pub resolved: LocalizedName,
    pub names: Names,
}

const COLUMNS: &str = "
    slug, icon, counts_progress, tracks_time, default_provider_slug,
    (SELECT count(*) FROM entries WHERE entries.media_type = media_types.slug),
    (SELECT json_group_array(provider_slug) FROM (
       SELECT provider_slug FROM media_type_providers
        WHERE media_type_slug = media_types.slug ORDER BY rowid)),
    (SELECT json_group_object(locale, json_object(
              'name', name, 'plural', plural, 'progressUnit', progress_unit)) FROM (
       SELECT * FROM media_type_names WHERE media_type_id = media_types.id ORDER BY locale))";

/// Quem lê, depois a instância, depois o primeiro que houver.
fn resolve(names: &Names, viewer: Option<&str>, instance: &str) -> Option<LocalizedName> {
    viewer
        .and_then(|locale| names.get(locale))
        .or_else(|| names.get(instance))
        .or_else(|| names.values().next())
        .cloned()
}

fn from_row(row: &Row, viewer: Option<&str>, instance: &str) -> rusqlite::Result<MediaType> {
    let slug: String = row.get(0)?;
    let chosen: Option<String> = row.get(4)?;
    let providers: Vec<String> = db::json(row, 6)?;
    let names: Names = db::json(row, 7)?;
    Ok(MediaType {
        icon: row.get(1)?,
        counts_progress: row.get(2)?,
        tracks_time: row.get(3)?,
        effective_provider: chosen.or_else(|| match providers.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }),
        entry_count: row.get(5)?,
        resolved: resolve(&names, viewer, instance).unwrap_or_else(|| LocalizedName {
            name: slug.clone(),
            plural: slug.clone(),
            progress_unit: None,
        }),
        slug,
        providers,
        names,
    })
}

fn instance_language(connection: &Connection) -> rusqlite::Result<String> {
    let language = connection
        .query_row("SELECT instance_language FROM settings", [], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(language.unwrap_or_else(|| "en".into()))
}

fn find(connection: &Connection, slug: &str) -> Result<MediaType> {
    let instance = instance_language(connection)?;
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM media_types WHERE slug = ?1"),
            [slug],
            |row| from_row(row, None, &instance),
        )
        .optional()?
        .ok_or_else(|| Error::not_found("Media type not found").into())
}

pub fn exists(connection: &Connection, slug: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM media_types WHERE slug = ?1)",
        [slug],
        |row| row.get(0),
    )
}

fn require(connection: &Connection, slug: &str) -> Result<()> {
    if exists(connection, slug)? {
        Ok(())
    } else {
        Err(Error::not_found("Media type not found").into())
    }
}

/// Este provedor responde a busca deste tipo?
pub fn serves(connection: &Connection, slug: &str, provider: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM media_type_providers
                         WHERE media_type_slug = ?1 AND provider_slug = ?2)",
        [slug, provider],
        |row| row.get(0),
    )
}

fn in_use(message: &str, entry_count: i64) -> Error {
    Error::Refused(
        StatusCode::CONFLICT,
        json!({ "message": message, "entryCount": entry_count }),
    )
}

#[derive(Deserialize)]
struct ListQuery {
    locale: Option<String>,
}

async fn list(
    _: User,
    State(app): State<App>,
    Query(ListQuery { locale }): Query<ListQuery>,
) -> Result<Json<Vec<MediaType>>, Error> {
    if let Some(locale) = &locale {
        check_locale(locale).map_err(Error::bad_request)?;
    }
    let types = app
        .db
        .run(move |connection| {
            let instance = instance_language(connection)?;
            let types = connection
                .prepare_cached(&format!("SELECT {COLUMNS} FROM media_types ORDER BY id"))?
                .query_map([], |row| from_row(row, locale.as_deref(), &instance))?
                .collect::<Result<_, _>>()?;
            Ok(types)
        })
        .await?;
    Ok(Json(types))
}

/// Um tipo que o produto embarca.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub slug: String,
    pub icon: String,
    pub counts_progress: bool,
    pub tracks_time: bool,
    pub names: Names,
    /// Já está nesta instalação.
    #[serde(default)]
    pub installed: bool,
}

async fn templates(_: Admin, State(app): State<App>) -> Result<Json<Vec<Template>>, Error> {
    let templates = app
        .db
        .run(|connection| {
            let mut templates: Vec<Template> =
                serde_json::from_str(include_str!("templates.json"))?;
            for template in &mut templates {
                template.installed = exists(connection, &template.slug)?;
            }
            Ok(templates)
        })
        .await?;
    Ok(Json(templates))
}

fn check_icon(icon: &str) -> Result<(), String> {
    if icons::ICONS.contains(&icon) {
        Ok(())
    } else {
        Err("Unknown icon".into())
    }
}

fn check_names(names: &Names) -> Result<(), String> {
    if names.is_empty() {
        return Err("At least one language must be filled in".into());
    }
    for (locale, text) in names {
        check_locale(locale)?;
        if text.name.trim().is_empty() || text.plural.trim().is_empty() {
            return Err("name and plural must not be empty".into());
        }
    }
    Ok(())
}

/// Troca o conjunto inteiro: idioma que não veio some.
fn write_names(connection: &Connection, slug: &str, names: Names) -> Result<()> {
    connection.execute(
        "DELETE FROM media_type_names
          WHERE media_type_id = (SELECT id FROM media_types WHERE slug = ?1)",
        [slug],
    )?;
    for (locale, text) in names {
        connection.execute(
            "INSERT INTO media_type_names (media_type_id, locale, name, plural, progress_unit)
             SELECT id, ?2, ?3, ?4, ?5 FROM media_types WHERE slug = ?1",
            (
                slug,
                locale,
                text.name.trim(),
                text.plural.trim(),
                filled(text.progress_unit),
            ),
        )?;
    }
    Ok(())
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewMediaType {
    icon: String,
    #[serde(default = "yes")]
    counts_progress: bool,
    #[serde(default)]
    tracks_time: bool,
    names: Names,
}

impl Validate for NewMediaType {
    fn validate(&self) -> Result<(), String> {
        check_icon(&self.icon)?;
        check_names(&self.names)
    }
}

async fn create(
    _: Admin,
    State(app): State<App>,
    Body(new): Body<NewMediaType>,
) -> Result<(StatusCode, Json<MediaType>), Error> {
    let created = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            let taken = transaction
                .prepare("SELECT slug FROM media_types")?
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<String>, _>>()?;
            let slug = slug::unique_slug(&new.names[0].name, &taken);
            transaction.execute(
                "INSERT INTO media_types (slug, icon, counts_progress, tracks_time)
                 VALUES (?1, ?2, ?3, ?4)",
                (&slug, new.icon, new.counts_progress, new.tracks_time),
            )?;
            write_names(&transaction, &slug, new.names)?;
            let created = find(&transaction, &slug)?;
            transaction.commit()?;
            Ok(created)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaTypePatch {
    #[serde(default, deserialize_with = "present")]
    icon: Option<String>,
    #[serde(default, deserialize_with = "present")]
    counts_progress: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    tracks_time: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    names: Option<Names>,
    /// Nulo desfaz a escolha.
    #[serde(default, deserialize_with = "present")]
    default_provider: Option<Option<String>>,
}

impl Validate for MediaTypePatch {
    fn validate(&self) -> Result<(), String> {
        self.icon.as_deref().map_or(Ok(()), check_icon)?;
        self.names.as_ref().map_or(Ok(()), check_names)
    }
}

async fn update(
    _: Admin,
    State(app): State<App>,
    Path(slug): Path<String>,
    Body(patch): Body<MediaTypePatch>,
) -> Result<Json<MediaType>, Error> {
    let updated = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            let id = transaction
                .query_row(
                    "SELECT id FROM media_types WHERE slug = ?1",
                    [&slug],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| Error::not_found("Media type not found"))?;
            if let Some(Some(provider)) = &patch.default_provider
                && !serves(&transaction, &slug, provider)?
            {
                return Err(Error::bad_request(format!(
                    "\"{provider}\" does not serve this media type"
                ))
                .into());
            }
            let mut changes = Changes::default();
            changes.set("icon", patch.icon);
            changes.set("counts_progress", patch.counts_progress);
            changes.set("tracks_time", patch.tracks_time);
            changes.set("default_provider_slug", patch.default_provider);
            changes.apply(&transaction, "media_types", id)?;
            if let Some(names) = patch.names {
                write_names(&transaction, &slug, names)?;
            }
            let updated = find(&transaction, &slug)?;
            transaction.commit()?;
            Ok(updated)
        })
        .await?;
    Ok(Json(updated))
}

/// Tipo em uso não se apaga, e a resposta diz por quantas obras.
async fn remove(
    _: Admin,
    State(app): State<App>,
    Path(slug): Path<String>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            require(connection, &slug)?;
            let entry_count = connection.query_row(
                "SELECT count(*) FROM entries WHERE media_type = ?1",
                [&slug],
                |row| row.get(0),
            )?;
            if entry_count > 0 {
                return Err(in_use(
                    "Titles still use this type. Change their type first.",
                    entry_count,
                )
                .into());
            }
            connection.execute("DELETE FROM media_types WHERE slug = ?1", [&slug])?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
        .map_err(Error::from)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewLink {
    copy_from: String,
}

impl Validate for NewLink {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Um provedor passa a servir este tipo com a receita que já usa em outro. Par
/// sem receita responderia a busca com as obras do tipo errado.
async fn link(
    _: Admin,
    State(app): State<App>,
    Path((slug, provider)): Path<(String, String)>,
    Body(NewLink { copy_from }): Body<NewLink>,
) -> Result<Json<MediaType>, Error> {
    let linked = app
        .db
        .run(move |connection| {
            require(connection, &slug)?;
            if !serves(connection, &copy_from, &provider)? {
                return Err(Error::bad_request(format!(
                    "{provider} does not serve {copy_from}, so there is no recipe to copy."
                ))
                .into());
            }
            if copy_from == slug {
                return Err(Error::bad_request("A type cannot copy its own recipe.").into());
            }
            connection.execute(
                "INSERT INTO media_type_providers
                   (media_type_slug, provider_slug, search_path, search_body, field_map,
                    detail_path, detail_body, detail_field_map, provider_type_token,
                    relations_path, units_path, unit_map)
                 SELECT ?1, provider_slug, search_path, search_body, field_map,
                        detail_path, detail_body, detail_field_map, provider_type_token,
                        relations_path, units_path, unit_map
                   FROM media_type_providers
                  WHERE media_type_slug = ?2 AND provider_slug = ?3
                 ON CONFLICT (media_type_slug, provider_slug) DO UPDATE SET
                    search_path = excluded.search_path,
                    search_body = excluded.search_body,
                    field_map = excluded.field_map,
                    detail_path = excluded.detail_path,
                    detail_body = excluded.detail_body,
                    detail_field_map = excluded.detail_field_map,
                    provider_type_token = excluded.provider_type_token,
                    relations_path = excluded.relations_path,
                    units_path = excluded.units_path,
                    unit_map = excluded.unit_map",
                [&slug, &copy_from, &provider],
            )?;
            find(connection, &slug)
        })
        .await?;
    Ok(Json(linked))
}

async fn unlink(
    _: Admin,
    State(app): State<App>,
    Path((slug, provider)): Path<(String, String)>,
) -> Result<Json<MediaType>, Error> {
    let unlinked = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            if !serves(&transaction, &slug, &provider)? {
                return Err(Error::not_found("That provider does not serve this type").into());
            }
            let entry_count = transaction.query_row(
                "SELECT count(*) FROM external_ids WHERE media_type = ?1 AND provider = ?2",
                [&slug, &provider],
                |row| row.get(0),
            )?;
            if entry_count > 0 {
                return Err(in_use(
                    "Titles of this type already point at this provider. Unlink them first.",
                    entry_count,
                )
                .into());
            }
            transaction.execute(
                "DELETE FROM media_type_providers WHERE media_type_slug = ?1 AND provider_slug = ?2",
                [&slug, &provider],
            )?;
            // Senão a busca continuaria indo para quem acabou de sair.
            transaction.execute(
                "UPDATE media_types SET default_provider_slug = NULL
                  WHERE slug = ?1 AND default_provider_slug = ?2",
                [&slug, &provider],
            )?;
            let unlinked = find(&transaction, &slug)?;
            transaction.commit()?;
            Ok(unlinked)
        })
        .await?;
    Ok(Json(unlinked))
}
