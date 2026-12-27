//! O detalhe de uma obra no provedor, os vínculos dela com outras, e as que ele
//! recomenda.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    definition::{Binding, FieldMap, FieldPath, Provider, RelationMap},
    fields,
    outbound::{self, Failure, Manner},
    request::{Request, Vars},
    text,
};
use crate::{App, log::Level};

/// O que a tela sabe explicar quando o provedor não respondeu.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    NotConfigured,
    RateLimited,
    ProviderError,
    Unreachable,
    NotFound,
}

impl From<Failure> for Reason {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::MissingCredential(_) | Failure::UnsupportedAuth => Self::NotConfigured,
            Failure::RateLimited => Self::RateLimited,
            Failure::NotFound => Self::NotFound,
            Failure::Unreachable | Failure::TokenUnreachable => Self::Unreachable,
            Failure::TokenRefused(_) | Failure::Refused(..) | Failure::Down(_) => {
                Self::ProviderError
            }
        }
    }
}

/// Busca o corpo do detalhe. `path` troca o endereço, para quem serve os vínculos
/// em outro.
pub async fn fetch(
    app: &App,
    provider: &Provider,
    binding: &Binding,
    external_id: &str,
    path: Option<&str>,
    manner: Manner,
) -> Result<Result<Value, Reason>> {
    let endpoint = &provider.endpoints.detail;
    let template = path
        .or(binding.detail_path.as_deref())
        .unwrap_or(&endpoint.path);
    let Some(path) = fields::path_with_id(template, external_id) else {
        return Ok(Err(Reason::NotFound));
    };
    let request = Request::new(
        provider,
        &path,
        &endpoint.query,
        binding.detail_body.as_ref().or(endpoint.body.as_ref()),
        &Vars::from([("id".into(), external_id.to_owned())]),
    )?;
    let reply = match outbound::call(app, provider, request, manner, "detail").await? {
        Ok(reply) => reply,
        Err(failure) => return Ok(Err(failure.into())),
    };
    Ok(serde_json::from_str(&reply.body).map_err(|_| {
        app.log.write(
            Level::Warn,
            "provider detail is not JSON",
            json!({ "provider": provider.slug, "cached": reply.cached }),
        );
        Reason::ProviderError
    }))
}

#[derive(Serialize, Deserialize)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// O que o provedor diz da obra em si. É também o que fica guardado para quando ele
/// não responder.
pub struct Work {
    pub external_id: String,
    pub title: String,
    pub year: Option<i64>,
    pub synopsis: Option<String>,
    pub art: Option<String>,
    pub subtype: Option<String>,
    pub total: Option<i64>,
    pub score: Option<f64>,
    pub votes: Option<i64>,
    pub links: Vec<Link>,
}

impl Work {
    pub fn read(body: &Value, map: &FieldMap, provider: &Provider, requested_id: &str) -> Self {
        // Zero é como os provedores escrevem "não sei".
        let count = |path: &Option<FieldPath>| {
            fields::integer(body, path.as_ref()?).filter(|count| *count != 0)
        };
        Self {
            external_id: fields::text(body, &map.external_id)
                .unwrap_or_else(|| requested_id.to_owned()),
            title: fields::text(body, &map.title).unwrap_or_default(),
            year: map
                .year
                .as_ref()
                .and_then(|path| fields::year(body, path, map.year_format)),
            synopsis: map
                .synopsis
                .as_ref()
                .and_then(|path| fields::prose(body, path, provider)),
            art: map
                .art
                .as_ref()
                .and_then(|path| fields::art(body, path, provider)),
            subtype: map
                .subtype
                .as_ref()
                .and_then(|path| fields::text(body, path))
                .and_then(|raw| text::subtype_label(&raw, &map.subtype_acronyms)),
            total: count(&map.total),
            votes: count(&map.votes),
            score: map
                .score
                .as_ref()
                .and_then(|path| fields::decimal(body, path))
                .filter(|score| *score != 0.0),
            links: map
                .links
                .iter()
                .filter_map(|link| {
                    let raw = fields::text(body, &link.path)?;
                    Some(Link {
                        label: link.label.clone(),
                        url: match &link.template {
                            Some(template) => template.replacen("{id}", &raw, 1),
                            None => raw,
                        },
                    })
                })
                .collect(),
        }
    }
}

/// Outra obra do MESMO catálogo. O tipo faz parte do endereço dela.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub kind: Option<String>,
    pub provider: String,
    pub external_id: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub title: String,
    pub year: Option<i64>,
    pub art: Option<String>,
}

/// Como este provedor chama cada tipo nosso.
pub type TypeTokens = HashMap<String, String>;

pub fn type_tokens(connection: &Connection, provider: &str) -> rusqlite::Result<TypeTokens> {
    connection
        .prepare_cached(
            "SELECT provider_type_token, media_type_slug FROM media_type_providers
              WHERE provider_slug = ?1 AND provider_type_token <> ''",
        )?
        .query_map([provider], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// Vínculo sem título, ou para um tipo que esta instalação não tem, fica de fora:
/// não haveria para onde ir.
pub fn relations(
    body: &Value,
    map: Option<&RelationMap>,
    provider: &Provider,
    media_type: &str,
    tokens: &TypeTokens,
) -> Vec<Relation> {
    let Some(map) = map else { return Vec::new() };
    let items = match fields::read(body, &map.path) {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(items)) => items.as_slice(),
        Some(single) => std::slice::from_ref(single),
    };
    items
        .iter()
        .filter_map(|item| {
            let work = match &map.include_ref {
                Some(reference) => included(body, fields::read(item, reference)?, map)?,
                None => item,
            };
            let token = map
                .type_token
                .as_ref()
                .and_then(|path| fields::text(work, path));
            let kind = match &map.kind {
                Some(path) => fields::text(item, path),
                None => map.kind_const.clone(),
            };
            Some(Relation {
                kind: kind.and_then(|raw| text::subtype_label(&raw, &[])),
                provider: provider.slug.clone(),
                external_id: fields::text(work, &map.id)?,
                media_type: match token {
                    Some(token) => tokens.get(&token)?.clone(),
                    None => media_type.to_owned(),
                },
                title: fields::text(work, &map.title)?,
                year: map
                    .year
                    .as_ref()
                    .and_then(|path| fields::year(work, path, map.year_format)),
                art: map
                    .art
                    .as_ref()
                    .and_then(|path| fields::art(work, path, provider)),
            })
        })
        .collect()
}

/// A obra para onde o par `{ type, id }` de um vínculo JSON:API aponta. O id só é
/// único dentro do tipo.
fn included<'a>(body: &'a Value, reference: &Value, map: &RelationMap) -> Option<&'a Value> {
    let list = match &map.include_path {
        Some(path) => fields::read(body, path)?,
        None => body.get("included")?,
    };
    let same = |a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(Value::String(a)), Some(Value::String(b))) => a == b,
        (Some(a), Some(b)) => {
            let plain = |value: &Value| value.to_string().trim_matches('"').to_owned();
            plain(a) == plain(b)
        }
        _ => false,
    };
    list.as_array()?.iter().find(|candidate| {
        candidate.get("type") == reference.get("type")
            && same(candidate.get("id"), reference.get("id"))
    })
}
