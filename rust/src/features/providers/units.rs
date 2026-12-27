//! As partes numeradas de uma obra, às vezes agrupadas: episódio por temporada,
//! capítulo. Não são guardadas, porque marcar uma é só mover o contador.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    definition::{Binding, FieldMap, FieldPath, Provider, UnitMap},
    detail::Reason,
    fields,
    outbound::{self, Manner},
    request::{Request, Vars},
};
use crate::{App, log::Level};

#[derive(Serialize, Deserialize)]
pub struct Unit {
    pub number: i64,
    pub title: Option<String>,
    pub synopsis: Option<String>,
    pub art: Option<String>,
    pub date: Option<String>,
    pub runtime: Option<i64>,
}

fn read(item: &Value, map: &UnitMap, provider: &Provider) -> Option<Unit> {
    let text = |path: &Option<FieldPath>| fields::text(item, path.as_ref()?);
    Some(Unit {
        number: fields::integer(item, &map.number)?,
        title: text(&map.title),
        synopsis: text(&map.synopsis),
        art: map
            .art
            .as_ref()
            .and_then(|path| fields::art(item, path, provider)),
        date: text(&map.date),
        runtime: map
            .runtime
            .as_ref()
            .and_then(|path| fields::integer(item, path)),
    })
}

/// A lista é o corpo, ou a primeira que houver dentro dele.
fn items(body: &Value) -> &[Value] {
    let list = match body {
        Value::Object(fields) => fields.values().find_map(Value::as_array),
        _ => body.as_array(),
    };
    list.map_or(&[], Vec::as_slice)
}

/// `None` é um par que não tem unidades: filme não tem episódio.
pub async fn fetch(
    app: &App,
    provider: &Provider,
    binding: &Binding,
    external_id: &str,
    group: Option<i64>,
) -> Result<Option<Result<Vec<Unit>, Reason>>> {
    let (Some(template), Some(map)) = (&binding.units_path, &binding.unit_map) else {
        return Ok(None);
    };
    let Some(path) = fields::path_with_id(template, external_id) else {
        return Ok(Some(Err(Reason::NotFound)));
    };
    let group = group.map(|group| group.to_string()).unwrap_or_default();
    let path = path.replacen("{group}", &group, 1);
    let request = Request::new(provider, &path, &Default::default(), None, &Vars::new())?;
    let reply = match outbound::call(app, provider, request, Manner::default(), "units").await? {
        Ok(reply) => reply,
        Err(failure) => return Ok(Some(Err(failure.into()))),
    };
    let units = match serde_json::from_str(&reply.body) {
        Ok(body) => Ok(items(&body)
            .iter()
            .filter_map(|item| read(item, map, provider))
            .collect()),
        Err(_) => {
            app.log.write(
                Level::Warn,
                "provider units are not JSON",
                json!({ "provider": provider.slug }),
            );
            Err(Reason::ProviderError)
        }
    };
    Ok(Some(units))
}

#[derive(Serialize, Deserialize)]
pub struct Group {
    pub number: i64,
    /// Escrito pelo provedor: "Season 1".
    pub name: String,
    pub count: Option<i64>,
    pub art: Option<String>,
}

/// Os grupos vêm na mesma resposta do detalhe.
pub fn groups(detail: &Value, map: &FieldMap, provider: &Provider) -> Vec<Group> {
    let Some(map) = &map.unit_groups else {
        return Vec::new();
    };
    let list = fields::read(detail, &map.path).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|item| {
            Some(Group {
                number: fields::integer(item, &map.number)?,
                name: fields::text(item, &map.name)?,
                count: map
                    .count
                    .as_ref()
                    .and_then(|path| fields::integer(item, path)),
                art: map
                    .art
                    .as_ref()
                    .and_then(|path| fields::art(item, path, provider)),
            })
        })
        .collect()
}
