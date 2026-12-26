//! O cache de arte das obras. Por enquanto só o tamanho dele e como esvaziar. As
//! regras e os porquês estão em `src/features/art/` do servidor Node.

use std::{fs, io, path::Path};

use anyhow::{Context, Result};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    files: i64,
    bytes: i64,
    limit_bytes: u64,
}

pub fn usage(connection: &Connection, limit_bytes: u64) -> rusqlite::Result<Usage> {
    connection.query_row(
        "SELECT count(*), coalesce(sum(bytes), 0) FROM art_cache",
        [],
        |row| {
            Ok(Usage {
                files: row.get(0)?,
                bytes: row.get(1)?,
                limit_bytes,
            })
        },
    )
}

/// Apaga os arquivos e o índice, e devolve o que havia. Só os arquivos que o
/// índice conhece: a pasta pode ser de quem hospeda.
pub fn clear(connection: &Connection, dir: &Path, limit_bytes: u64) -> Result<Usage> {
    let usage = usage(connection, limit_bytes)?;
    let mut files = connection.prepare("SELECT file_name FROM art_cache")?;
    for name in files.query_map([], |row| row.get::<_, String>(0))? {
        let path = dir.join(name?);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(error).with_context(|| format!("cannot delete {}", path.display()));
            }
            _ => {}
        }
    }
    connection.execute("DELETE FROM art_cache", [])?;
    Ok(usage)
}
