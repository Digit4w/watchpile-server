//! Buscar num provedor. Um resultado não é uma obra: ele não tem dono, status nem
//! progresso até alguém o adicionar.

use anyhow::Result;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    definition::{Binding, FieldMap, FieldPath, Provider},
    fields,
    outbound::{self, Failure, Manner},
    request::{Request, Vars},
    text,
};
use crate::{App, log::Level};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub provider: String,
    pub external_id: String,
    pub title: String,
    pub year: Option<i64>,
    pub art: Option<String>,
    pub synopsis: Option<String>,
    pub subtype: Option<String>,
}

pub struct Results {
    pub found: Vec<Found>,
    pub cached: bool,
}

pub async fn search(
    app: &App,
    provider: &Provider,
    binding: &Binding,
    term: &str,
) -> Result<Result<Results, Failure>> {
    let declared = &provider.endpoints.search;
    let endpoint = &declared.endpoint;
    let body = binding.search_body.as_ref().or(endpoint.body.as_ref());

    let options: Vars = provider
        .effective_options()
        .into_iter()
        .map(|(key, value)| {
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            (format!("option:{key}"), text)
        })
        .collect();
    let mut query = IndexMap::new();
    if body.is_none() {
        query.insert(declared.query_param.clone(), term.to_owned());
    }
    for (key, template) in &endpoint.query {
        query.insert(key.clone(), fill_options(template, &options));
    }
    let mut vars = options;
    vars.insert("term".into(), term.to_owned());

    let path = binding.search_path.as_ref().unwrap_or(&endpoint.path);
    let request = Request::new(provider, path, &query, body, &vars)?;
    let reply = match outbound::call(app, provider, request, Manner::default(), "search").await? {
        Ok(reply) => reply,
        Err(failure) => return Ok(Err(failure)),
    };
    let map = binding.field_map.as_ref().unwrap_or(&provider.field_map);
    let found = match serde_json::from_str(&reply.body) {
        Ok(body) => items(&body, declared.results_path.as_ref())
            .iter()
            .filter_map(|item| read(item, map, provider))
            .collect(),
        Err(_) => {
            app.log.write(
                Level::Warn,
                "provider search body is not JSON",
                json!({ "provider": provider.slug }),
            );
            Vec::new()
        }
    };
    Ok(Ok(Results {
        found,
        cached: reply.cached,
    }))
}

/// `{option:language}` no meio de um texto. Opção desconhecida some.
fn fill_options(template: &str, options: &Vars) -> String {
    let mut parts = template.split("{option:");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part.split_once('}') {
            Some((key, rest)) => {
                text += options
                    .get(&format!("option:{key}"))
                    .map_or("", |value| value);
                text += rest;
            }
            None => text += part,
        }
    }
    text
}

/// A lista: o corpo inteiro, onde a definição diz, ou em `results`.
fn items<'a>(body: &'a Value, declared: Option<&FieldPath>) -> &'a [Value] {
    let list = match (body, declared) {
        (Value::Array(_), _) => Some(body),
        (_, Some(path)) => fields::read(body, path),
        (_, None) => body.get("results"),
    };
    list.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Item sem id ou sem título não tem como virar obra.
fn read(item: &Value, map: &FieldMap, provider: &Provider) -> Option<Found> {
    let of = |path: &Option<FieldPath>| fields::text(item, path.as_ref()?);
    Some(Found {
        provider: provider.slug.clone(),
        external_id: fields::text(item, &map.external_id)?,
        title: fields::text(item, &map.title)?,
        year: map
            .year
            .as_ref()
            .and_then(|path| fields::year(item, path, map.year_format)),
        art: map
            .art
            .as_ref()
            .and_then(|path| fields::art(item, path, provider)),
        synopsis: map
            .synopsis
            .as_ref()
            .and_then(|path| fields::prose(item, path, provider)),
        subtype: of(&map.subtype).and_then(|raw| text::subtype_label(&raw, &map.subtype_acronyms)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_options_of_a_parameter() {
        let options = Vars::from([
            ("option:language".into(), "pt-BR".into()),
            ("option:nsfw".into(), "false".into()),
        ]);
        let fill = |template| fill_options(template, &options);
        assert_eq!(fill("{option:language}"), "pt-BR");
        assert_eq!(fill("a={option:nsfw};b={option:nope}."), "a=false;b=.");
        assert_eq!(fill("{option:open"), "open");
    }

    #[test]
    fn finds_the_list_wherever_it_is() {
        let path = FieldPath::One("data.items".into());
        assert_eq!(items(&json!([1]), Some(&path)).len(), 1);
        assert_eq!(
            items(&json!({ "data": { "items": [1, 2] } }), Some(&path)).len(),
            2
        );
        assert_eq!(items(&json!({ "results": [1] }), None).len(), 1);
        // Com o lugar declarado, `results` não é palpite.
        assert_eq!(items(&json!({ "results": [1] }), Some(&path)).len(), 0);
    }
}
