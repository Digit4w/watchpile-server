//! As respostas guardadas dos provedores.

use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
pub struct Usage {
    responses: i64,
    bytes: i64,
}

pub fn usage(connection: &Connection) -> rusqlite::Result<Usage> {
    // `length` de texto conta letras, e não bytes.
    connection.query_row(
        "SELECT count(*), coalesce(sum(length(CAST(body AS BLOB))), 0) FROM provider_cache",
        [],
        |row| {
            Ok(Usage {
                responses: row.get(0)?,
                bytes: row.get(1)?,
            })
        },
    )
}

/// Esquece tudo, e devolve o que havia.
pub fn clear(connection: &Connection) -> rusqlite::Result<Usage> {
    let usage = usage(connection)?;
    connection.execute("DELETE FROM provider_cache", [])?;
    Ok(usage)
}
