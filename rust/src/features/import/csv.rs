//! O CSV do Watchpile, que é o mesmo que o export escreve.

use std::collections::HashMap;

use anyhow::Result;
use serde_json::json;

use super::{
    apply::{Item, Link, Problem, problem},
    run::{Failure, Reading},
};
use crate::db::Instant;

const REQUIRED: [&str; 3] = ["media_type", "title", "status"];
const STATUSES: [&str; 5] = ["watching", "completed", "dropped", "planned", "on-hold"];

pub fn read(text: &str) -> Result<Reading> {
    let mut reader = ::csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for row in reader.records() {
        let row = row?;
        if row.iter().any(|cell| !cell.trim().is_empty()) {
            rows.push(row);
        }
    }
    let mut rows = rows.into_iter();
    let header = rows.next().ok_or(Failure::new("invalid-file", json!({})))?;
    let mut columns = HashMap::new();
    for (index, name) in header.iter().enumerate() {
        columns.entry(name.trim().to_lowercase()).or_insert(index);
    }
    let missing: Vec<_> = REQUIRED
        .into_iter()
        .filter(|name| !columns.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        let params = json!({ "missing": missing.join(", ") });
        return Err(Failure::new("invalid-file", params).into());
    }

    let mut reading = Reading::default();
    for (index, row) in rows.enumerate() {
        let cell = |name: &str| {
            columns
                .get(name)
                .and_then(|column| row.get(*column))
                .unwrap_or_default()
                .trim()
        };
        // A primeira é o cabeçalho, e quem abre o arquivo conta a partir de um.
        match read_row(cell, index + 2) {
            Ok(item) => reading.items.push(item),
            Err(problem) => reading.problems.push(problem),
        }
    }
    Ok(reading)
}

fn read_row<'a>(cell: impl Fn(&str) -> &'a str, row: usize) -> Result<Item, Problem> {
    let (media_type, title) = (cell("media_type"), cell("title"));
    if media_type.is_empty() || title.is_empty() {
        return Err(problem("missing-identity", Some(row), None));
    }
    let slug = cell("status")
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    let status = STATUSES
        .into_iter()
        .find(|status| *status == slug)
        .ok_or_else(|| {
            let params = json!({ "value": cell("status") });
            problem("invalid-status", Some(row), Some(params))
        })?;
    let number = |field: &str| match cell(field) {
        "" => Ok(None),
        value => value
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| value.parse::<i64>().ok())
            .flatten()
            .map(Some)
            .ok_or_else(|| {
                let params = json!({ "field": field, "value": value });
                problem("invalid-number", Some(row), Some(params))
            }),
    };
    let progress = number("progress")?.unwrap_or(0);
    let total = number("total")?;
    let (provider, external_id) = (cell("source"), cell("external_id"));
    let links: Vec<_> = (!provider.is_empty() && !external_id.is_empty())
        .then(|| Link {
            provider: provider.to_owned(),
            external_id: external_id.to_owned(),
        })
        .into_iter()
        .collect();
    Ok(Item {
        media_type: media_type.to_owned(),
        title: title.to_owned(),
        status,
        progress,
        total,
        partial_identity: links.is_empty(),
        links,
        occurred_at: Some(Instant::Text(cell("updated_at").to_owned())),
        row: Some(row),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const HEADER: &str = "media_type,title,status,progress,total,source,external_id,updated_at\n";

    fn rows(text: &str) -> Reading {
        read(&format!("{HEADER}{text}")).unwrap()
    }

    fn failure(text: &str) -> Value {
        let error = read(text).err().unwrap().downcast::<Failure>().unwrap();
        assert_eq!(error.kind, "invalid-file");
        error.params
    }

    #[test]
    fn reads_what_spreadsheets_write() {
        let text = format!(
            "\u{feff}{HEADER}book,\"Duna, \"\"o\"\" livro\nparte 2\",On Hold,3,9,openlibrary,OL1W,\r\n\
             \r\n, ,\r\
             anime,葬送のフリーレン,WATCHING,,,,,"
        );
        let Reading { items, problems } = read(&text).unwrap();
        assert!(problems.is_empty());
        let seen: Vec<_> = items
            .iter()
            .map(|item| {
                (
                    item.title.as_str(),
                    item.status,
                    item.progress,
                    item.total,
                    item.links.len(),
                    item.partial_identity,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (
                    "Duna, \"o\" livro\nparte 2",
                    "on-hold",
                    3,
                    Some(9),
                    1,
                    false
                ),
                ("葬送のフリーレン", "watching", 0, None, 0, true),
            ]
        );
    }

    #[test]
    fn takes_columns_in_any_order_and_ignores_the_ones_it_does_not_know() {
        let Reading { items, .. } =
            read("mood, Status ,TITLE,media_type\nok,planned,A,movie").unwrap();
        assert_eq!((items[0].title.as_str(), items[0].status), ("A", "planned"));
    }

    #[test]
    fn refuses_a_file_that_is_not_ours() {
        assert_eq!(failure(""), json!({}));
        assert_eq!(
            failure("title\nA"),
            json!({ "missing": "media_type, status" })
        );
    }

    #[test]
    fn names_the_line_and_the_value_that_is_wrong() {
        let Reading { items, problems } = rows(
            "anime,A,watching,,,,,\nanime,,watching,,,,,\nanime,B,Rewatching,,,,,\n\
             anime,C,watching,1.5,,,,\nanime,D,watching,1,-2,,,\n",
        );
        assert_eq!(items.len(), 1);
        assert_eq!(
            json!(problems),
            json!([
                { "kind": "missing-identity", "row": 3 },
                { "kind": "invalid-status", "row": 4, "params": { "value": "Rewatching" } },
                { "kind": "invalid-number", "row": 5,
                  "params": { "field": "progress", "value": "1.5" } },
                { "kind": "invalid-number", "row": 6,
                  "params": { "field": "total", "value": "-2" } },
            ])
        );
    }

    #[test]
    fn takes_half_a_link_as_no_link() {
        let Reading { items, .. } = rows("anime,A,watching,,,anilist,,\nanime,B,watching,,,,5,");
        assert!(
            items
                .iter()
                .all(|item| item.links.is_empty() && item.partial_identity)
        );
    }
}
