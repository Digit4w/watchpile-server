//! As duas listas públicas de alguém no MyAnimeList, em páginas.

use anyhow::Result;
use reqwest::{
    Method, StatusCode,
    header::{ACCEPT, HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use url::Url;

use super::{
    apply::{Item, Link},
    run::{Failure, Reading, ask},
};
use crate::{App, db::Instant, features::providers::fields::encode};

pub const PROVIDER: &str = "mal";
const PAGE_SIZE: usize = 1000;
/// Para o caso de uma página apontar para ela mesma.
const MAX_PAGES: usize = 40;

/// Onde cada lista guarda o que é só dela.
struct List {
    kind: &'static str,
    total: &'static str,
    progress: &'static str,
}

const LISTS: [List; 2] = [
    List {
        kind: "anime",
        total: "num_episodes",
        progress: "num_episodes_watched",
    },
    List {
        kind: "manga",
        total: "num_chapters",
        progress: "num_chapters_read",
    },
];

pub async fn read(app: &App, username: &str, client_id: &str) -> Result<Reading> {
    let headers = HeaderMap::from_iter([
        (ACCEPT, HeaderValue::from_static("application/json")),
        (
            "x-mal-client-id".parse()?,
            HeaderValue::from_str(client_id)?,
        ),
    ]);
    let mut items = Vec::new();
    for list in LISTS {
        let List { kind, total, .. } = list;
        let mut url = Url::parse(&format!(
            "https://api.myanimelist.net/v2/users/{}/{kind}list?limit={PAGE_SIZE}&fields=list_status,{total}",
            encode(username)
        ))?;
        for _ in 0..MAX_PAGES {
            let page = page(app, url, headers.clone(), kind).await?;
            let rows = page["data"].as_array();
            items.extend(
                rows.into_iter()
                    .flatten()
                    .filter_map(|row| item(row, &list)),
            );
            match page["paging"]["next"].as_str() {
                Some(next) if !next.is_empty() => url = Url::parse(next)?,
                _ => break,
            }
        }
    }
    Ok(Reading {
        items,
        problems: Vec::new(),
    })
}

async fn page(app: &App, url: Url, headers: HeaderMap, kind: &str) -> Result<Value> {
    let (status, body) = ask(app, PROVIDER, Method::GET, url, headers, None).await?;
    if status.is_success() {
        return Ok(serde_json::from_str(&body)?);
    }
    // O mesmo 403 é lista privada ou chave recusada, e quem separa é o corpo.
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    let error = body["error"].as_str().unwrap_or_default();
    let (kind, params) = if status == StatusCode::NOT_FOUND || error == "not_found" {
        ("user-not-found", json!({}))
    } else if error == "not_permitted" {
        ("private-profile", json!({ "list": kind }))
    } else if status.is_server_error() {
        ("source-down", json!({}))
    } else {
        ("source-refused", json!({}))
    };
    Err(Failure::new(kind, params).into())
}

fn item(row: &Value, list: &List) -> Option<Item> {
    let (node, state) = (&row["node"], &row["list_status"]);
    let id = node["id"].as_i64()?;
    let title = node["title"].as_str().filter(|title| !title.is_empty())?;
    let status = match state["status"].as_str()? {
        "watching" | "reading" => "watching",
        "completed" => "completed",
        "on_hold" => "on-hold",
        "dropped" => "dropped",
        "plan_to_watch" | "plan_to_read" => "planned",
        _ => return None,
    };
    Some(Item {
        media_type: list.kind.to_owned(),
        title: title.to_owned(),
        status,
        progress: state[list.progress].as_i64().unwrap_or(0),
        // Zero é como ele escreve "ainda não acabou".
        total: node[list.total].as_i64().filter(|total| *total > 0),
        links: vec![Link {
            provider: PROVIDER.to_owned(),
            external_id: id.to_string(),
        }],
        // Ele não diz o id da obra em outro catálogo.
        partial_identity: true,
        occurred_at: state["updated_at"]
            .as_str()
            .map(|text| Instant::Text(text.to_owned())),
        row: None,
    })
}
