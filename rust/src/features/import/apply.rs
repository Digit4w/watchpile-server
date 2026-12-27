//! Pôr na biblioteca uma obra que veio de fora.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::jobs::{Mode, Tally};
use crate::{db::Instant, features::media_types};

/// Uma obra lida de uma fonte.
pub struct Item {
    pub media_type: String,
    pub title: String,
    pub status: &'static str,
    pub progress: i64,
    pub total: Option<i64>,
    pub links: Vec<Link>,
    /// A fonte sabia menos ids desta obra do que poderia.
    pub partial_identity: bool,
    pub occurred_at: Option<Instant>,
    /// A linha do arquivo, quando a fonte tem linhas.
    pub row: Option<usize>,
}

pub struct Link {
    pub provider: String,
    pub external_id: String,
}

/// O que a tela precisa para dizer o que houve com uma obra.
#[derive(Serialize, Deserialize)]
pub struct Problem {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

pub fn problem(kind: &str, row: Option<usize>, params: Option<Value>) -> Problem {
    Problem {
        kind: kind.to_owned(),
        row,
        params,
    }
}

/// Uma obra que não serve vira um problema, e não derruba as outras.
pub fn apply(
    connection: &Connection,
    user_id: i64,
    item: &Item,
    mode: Mode,
    tally: &mut Tally,
) -> rusqlite::Result<()> {
    tally.processed += 1;
    if !media_types::exists(connection, &item.media_type)? {
        let params = json!({ "value": item.media_type });
        let problem = problem("unknown-media-type", item.row, Some(params));
        tally.problems.push(problem);
        return Ok(());
    }
    let mut links = Vec::new();
    for link in &item.links {
        if is_provider(connection, &link.provider)? {
            links.push(link);
        }
    }
    if links.is_empty() && !item.links.is_empty() {
        let unknown: Vec<_> = item
            .links
            .iter()
            .map(|link| link.provider.as_str())
            .collect();
        let params = json!({ "value": unknown.join(", ") });
        let problem = problem("unknown-source", item.row, Some(params));
        tally.problems.push(problem);
        return Ok(());
    }

    match owned(connection, user_id, &item.media_type, &links)? {
        Some(_) if mode == Mode::Skip => tally.skipped += 1,
        Some((id, progress)) => {
            // Só o estado. O título é da pessoa, que pode tê-lo corrigido.
            connection
                .prepare_cached(
                    "UPDATE entries SET status = ?2, progress = ?3, total = ?4 WHERE id = ?1",
                )?
                .execute((id, item.status, item.progress, item.total))?;
            log_progress(connection, id, item.progress - progress, item)?;
            link(connection, id, item, &links)?;
            tally.updated += 1;
        }
        None => {
            connection
                .prepare_cached(
                    "INSERT INTO entries (user_id, media_type, title, status, progress, total)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?
                .execute((
                    user_id,
                    &item.media_type,
                    &item.title,
                    item.status,
                    item.progress,
                    item.total,
                ))?;
            let id = connection.last_insert_rowid();
            link(connection, id, item, &links)?;
            log_progress(connection, id, item.progress, item)?;
            tally.added += 1;
            tally.unmatched += i64::from(item.partial_identity);
        }
    }
    Ok(())
}

fn is_provider(connection: &Connection, slug: &str) -> rusqlite::Result<bool> {
    connection
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM providers WHERE slug = ?1)")?
        .query_row([slug], |row| row.get(0))
}

/// A obra que esta pessoa já tem com algum destes ids, e o progresso dela. Título
/// igual não é a mesma obra.
fn owned(
    connection: &Connection,
    user_id: i64,
    media_type: &str,
    links: &[&Link],
) -> rusqlite::Result<Option<(i64, i64)>> {
    for link in links {
        let found = connection
            .prepare_cached(
                "SELECT entries.id, progress FROM external_ids
                   JOIN entries ON entries.id = entry_id
                  WHERE user_id = ?1 AND external_ids.media_type = ?2
                    AND provider = ?3 AND external_id = ?4",
            )?
            .query_row(
                (user_id, media_type, &link.provider, &link.external_id),
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// Acrescenta os vínculos que faltam. O que a obra já tem com o provedor fica.
fn link(connection: &Connection, id: i64, item: &Item, links: &[&Link]) -> rusqlite::Result<()> {
    for link in links {
        connection
            .prepare_cached(
                "INSERT INTO external_ids (entry_id, provider, external_id, media_type)
                 SELECT ?1, ?2, ?3, ?4
                  WHERE NOT EXISTS (SELECT 1 FROM external_ids
                                     WHERE entry_id = ?1 AND provider = ?2)",
            )?
            .execute((id, &link.provider, &link.external_id, &item.media_type))?;
    }
    Ok(())
}

fn log_progress(connection: &Connection, id: i64, delta: i64, item: &Item) -> rusqlite::Result<()> {
    if delta == 0 {
        return Ok(());
    }
    let occurred_at = match &item.occurred_at {
        Some(instant) => instant.to_seconds(connection)?,
        None => None,
    };
    connection
        .prepare_cached(
            "INSERT INTO event_log (entry_id, type, delta, origin, occurred_at)
             VALUES (?1, 'progress_delta', ?2, 'import', coalesce(?3, unixepoch()))",
        )?
        .execute((id, delta, occurred_at))?;
    Ok(())
}
