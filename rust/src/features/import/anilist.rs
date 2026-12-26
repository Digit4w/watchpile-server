//! A lista pública de alguém no AniList, inteira numa resposta só.

use anyhow::Result;
use reqwest::{
    Method,
    header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderValue},
};
use serde_json::{Value, json};
use url::Url;

use super::{
    apply::{Item, Link},
    mal,
    run::{Failure, Reading, ask},
};
use crate::{App, db::Instant};

const PROVIDER: &str = "anilist";
const ENDPOINT: &str = "https://graphql.anilist.co";

const QUERY: &str = "query ($userName: String) {
  anime: MediaListCollection(userName: $userName, type: ANIME) {
    lists { isCustomList entries {
      status progress updatedAt
      media { id idMal title { userPreferred } episodes }
    } }
  }
  manga: MediaListCollection(userName: $userName, type: MANGA) {
    lists { isCustomList entries {
      status progress updatedAt
      media { id idMal title { userPreferred } chapters }
    } }
  }
}";

pub async fn read(app: &App, username: &str) -> Result<Reading> {
    let json_type = HeaderValue::from_static("application/json");
    let headers = HeaderMap::from_iter([(CONTENT_TYPE, json_type.clone()), (ACCEPT, json_type)]);
    let body = json!({ "query": QUERY, "variables": { "userName": username } });
    let url = Url::parse(ENDPOINT)?;
    let (status, body) = ask(
        app,
        PROVIDER,
        Method::POST,
        url,
        headers,
        Some(body.to_string()),
    )
    .await?;

    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    // Em GraphQL a recusa vem no corpo, às vezes com status 200.
    match body["errors"][0]["message"].as_str() {
        Some("User not found") => return Err(Failure::new("user-not-found", json!({})).into()),
        Some("Private User") => return Err(Failure::new("private-profile", json!({})).into()),
        Some(message) if !message.is_empty() => {
            return Err(Failure::new("source-down", json!({})).into());
        }
        _ if !status.is_success() => return Err(Failure::new("source-down", json!({})).into()),
        _ => {}
    }

    let mut items = Vec::new();
    for (kind, total) in [("anime", "episodes"), ("manga", "chapters")] {
        let lists = body["data"][kind]["lists"].as_array();
        items.extend(
            lists
                .into_iter()
                .flatten()
                // A obra de uma lista criada pela pessoa está também na do status.
                .filter(|list| list["isCustomList"] != true)
                .filter_map(|list| list["entries"].as_array())
                .flatten()
                .filter_map(|entry| item(entry, kind, total)),
        );
    }
    Ok(Reading {
        items,
        problems: Vec::new(),
    })
}

fn item(entry: &Value, kind: &str, total: &str) -> Option<Item> {
    let media = &entry["media"];
    let id = media["id"].as_i64()?;
    let title = media["title"]["userPreferred"].as_str()?;
    if title.is_empty() {
        return None;
    }
    let status = match entry["status"].as_str()? {
        "CURRENT" | "REPEATING" => "watching",
        "COMPLETED" => "completed",
        "PAUSED" => "on-hold",
        "DROPPED" => "dropped",
        "PLANNING" => "planned",
        _ => return None,
    };
    // Os dois catálogos têm a obra, e quando o AniList sabe o id do outro ela entra
    // com os dois.
    let links: Vec<_> = [
        Some((PROVIDER, id)),
        media["idMal"]
            .as_i64()
            .filter(|id| *id > 0)
            .map(|id| (mal::PROVIDER, id)),
    ]
    .into_iter()
    .flatten()
    .map(|(provider, id)| Link {
        provider: provider.to_owned(),
        external_id: id.to_string(),
    })
    .collect();
    Some(Item {
        media_type: kind.to_owned(),
        title: title.to_owned(),
        status,
        progress: entry["progress"].as_i64().unwrap_or(0),
        total: media[total].as_i64().filter(|total| *total > 0),
        partial_identity: links.len() < 2,
        links,
        occurred_at: entry["updatedAt"]
            .as_i64()
            .filter(|seconds| *seconds > 0)
            .and_then(|seconds| seconds.checked_mul(1000))
            .map(Instant::Millis),
        row: None,
    })
}
