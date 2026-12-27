//! As respostas guardadas dos provedores.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Usage {
    pub responses: i64,
    pub bytes: i64,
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

/// Quanto tempo uma resposta serve de novo, em segundos.
const LIFETIME: i64 = 6 * 60 * 60;

pub fn read(
    connection: &Connection,
    provider: &str,
    key: &str,
) -> rusqlite::Result<Option<String>> {
    connection
        .prepare_cached(
            "SELECT body FROM provider_cache
              WHERE provider_slug = ?1 AND request_key = ?2 AND expires_at > unixepoch()",
        )?
        .query_row([provider, key], |row| row.get(0))
        .optional()
}

/// Guarda a resposta, e aproveita para jogar fora as que já venceram.
pub fn write(
    connection: &Connection,
    provider: &str,
    key: &str,
    body: &str,
) -> rusqlite::Result<()> {
    connection
        .prepare_cached(
            "INSERT INTO provider_cache (provider_slug, request_key, body, expires_at)
             VALUES (?1, ?2, ?3, unixepoch() + ?4)
             ON CONFLICT (provider_slug, request_key) DO UPDATE SET
                body = excluded.body, fetched_at = unixepoch(), expires_at = excluded.expires_at",
        )?
        .execute((provider, key, body, LIFETIME))?;
    connection
        .prepare_cached("DELETE FROM provider_cache WHERE expires_at < unixepoch()")?
        .execute([])?;
    Ok(())
}

pub fn forget(connection: &Connection, provider: &str) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM provider_cache WHERE provider_slug = ?1",
        [provider],
    )?;
    Ok(())
}
