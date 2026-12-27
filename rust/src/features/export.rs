//! A biblioteca em CSV, no formato que o import lê. As regras e os porquês estão
//! em `src/features/export/` do servidor Node.

use std::borrow::Cow;

use anyhow::Result;
use axum::{Router, extract::State, response::Response, routing::get};
use rusqlite::Connection;

use crate::{App, db::iso, error::Error, http::attachment, session::User};

pub fn router() -> Router<App> {
    Router::new().route("/entries.csv", get(entries))
}

async fn entries(user: User, State(app): State<App>) -> Result<Response, Error> {
    let (csv, today) = app
        .db
        .run(move |connection| {
            let today: String = connection.query_row("SELECT date('now')", [], |row| row.get(0))?;
            Ok((library_csv(connection, user.id)?, today))
        })
        .await?;
    Ok(attachment(
        "text/csv; charset=utf-8",
        &format!("watchpile-library-{today}.csv"),
        csv,
    ))
}

fn library_csv(connection: &Connection, user_id: i64) -> Result<String> {
    // O vínculo que vale é o escolhido na obra, e na falta dele o mais antigo.
    let mut statement = connection.prepare_cached(concat!(
        "SELECT entries.media_type, entries.title, entries.status,
                CAST(entries.progress AS TEXT), CAST(entries.total AS TEXT),
                link.provider, link.external_id, ",
        iso!("entries.updated_at"),
        " FROM entries
          LEFT JOIN external_ids AS link ON link.id = (
            SELECT id FROM external_ids WHERE entry_id = entries.id
             ORDER BY provider IS entries.primary_provider DESC, created_at, id LIMIT 1)
         WHERE entries.user_id = ?1 ORDER BY entries.id"
    ))?;
    let mut csv =
        String::from("media_type,title,status,progress,total,source,external_id,updated_at\r\n");
    let mut rows = statement.query([user_id])?;
    while let Some(row) = rows.next()? {
        for column in 0..8 {
            if column > 0 {
                csv.push(',');
            }
            csv.push_str(&field(
                &row.get::<_, Option<String>>(column)?.unwrap_or_default(),
            ));
        }
        csv.push_str("\r\n");
    }
    Ok(csv)
}

/// Aspas só onde fazem falta: vírgula, aspas, quebra de linha, e espaço na ponta,
/// que muito leitor de CSV corta.
fn field(value: &str) -> Cow<'_, str> {
    if value.contains([',', '"', '\r', '\n']) || value != value.trim() {
        format!("\"{}\"", value.replace('"', "\"\"")).into()
    } else {
        value.into()
    }
}
