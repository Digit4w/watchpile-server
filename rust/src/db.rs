//! O mesmo arquivo SQLite do servidor Node, com as mesmas migrations.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use anyhow::{Context, Result, anyhow};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params_from_iter, types::Type};
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

struct Migration {
    /// O `when` do journal do Drizzle, que é por onde ele sabe o que já rodou.
    created_at: i64,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

/// Uma conexão só, como no servidor Node: quem escreve no banco é um por vez.
/// `None` é o banco já fechado.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Option<Connection>>>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let mut connection =
            Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;",
        )?;
        migrate(&mut connection).context("cannot migrate the database")?;
        // O `.db` tem que valer sozinho como backup, e isto recolhe o `-wal` de
        // um processo que foi morto. A outra metade é o `close`.
        connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
        Ok(Self(Arc::new(Mutex::new(Some(connection)))))
    }

    /// Roda `work` numa thread que pode bloquear, com a conexão só para ele.
    pub async fn run<T, F>(&self, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        let db = self.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = db.0.lock().unwrap_or_else(PoisonError::into_inner);
            work(
                guard
                    .as_mut()
                    .ok_or_else(|| anyhow!("the database is closed"))?,
            )
        })
        .await?
    }

    /// Fecha a conexão, que é o que passa o `-wal` para dentro do `.db`.
    pub fn close(&self) -> Result<()> {
        let connection = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        match connection {
            Some(connection) => connection.close().map_err(|(_, error)| error.into()),
            None => Ok(()),
        }
    }
}

/// Uma coluna de data como ela sai na API. No banco são segundos em UTC.
macro_rules! iso {
    ($column:literal) => {
        concat!(
            "strftime('%Y-%m-%dT%H:%M:%S.000Z', ",
            $column,
            ", 'unixepoch')"
        )
    };
}
pub(crate) use iso;

/// Um instante como o JavaScript manda: ISO 8601, ou milissegundos.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Instant {
    Millis(i64),
    Text(String),
}

impl Instant {
    /// `None` quando o texto não é uma data.
    pub fn to_seconds(&self, connection: &Connection) -> rusqlite::Result<Option<i64>> {
        match self {
            Self::Millis(millis) => Ok(Some(millis.div_euclid(1000))),
            // O SQLite também lê `now` e número solto, e aqui eles seriam engano.
            Self::Text(text) if text.as_bytes().get(4) == Some(&b'-') => connection
                .prepare_cached("SELECT unixepoch(?1)")?
                .query_row([text], |row| row.get(0)),
            Self::Text(_) => Ok(None),
        }
    }
}

/// Uma coluna que guarda JSON. A vazia é `null`, e só um `Option` a aceita.
pub fn json<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text: Option<String> = row.get(column)?;
    serde_json::from_str(text.as_deref().unwrap_or("null")).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, error.into())
    })
}

/// O argumento de `LIKE … ESCAPE '\\'` que acha `term` em qualquer lugar.
pub fn contains(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// Esta linha existe e é desta pessoa?
pub fn owns(
    connection: &Connection,
    table: &'static str,
    id: i64,
    user_id: i64,
) -> rusqlite::Result<bool> {
    connection.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1 AND user_id = ?2)"),
        [id, user_id],
        |row| row.get(0),
    )
}

/// As colunas de um PATCH: só o que veio no pedido.
#[derive(Default)]
pub struct Changes(Vec<(&'static str, Box<dyn ToSql>)>);

impl Changes {
    pub fn set(&mut self, column: &'static str, value: Option<impl ToSql + 'static>) {
        if let Some(value) = value {
            self.0.push((column, Box::new(value)));
        }
    }

    /// Sem mudança nenhuma não toca em `updated_at`: a lista de quem ordena por
    /// ele andaria sem ninguém ter pedido nada.
    pub fn apply(
        self,
        connection: &Connection,
        table: &'static str,
        id: i64,
    ) -> rusqlite::Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let (columns, mut values): (Vec<_>, Vec<_>) = self.0.into_iter().unzip();
        values.push(Box::new(id));
        connection.execute(
            &format!(
                "UPDATE {table} SET {} = ?, updated_at = unixepoch() WHERE id = ?",
                columns.join(" = ?, ")
            ),
            params_from_iter(values),
        )?;
        Ok(())
    }
}

/// O que o `migrate()` do Drizzle faz, na tabela de controle dele: o mesmo banco
/// abre nos dois servidores, em qualquer ordem.
fn migrate(connection: &mut Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS \"__drizzle_migrations\" (
				id SERIAL PRIMARY KEY,
				hash text NOT NULL,
				created_at numeric
			)",
    )?;
    let last: Option<i64> = connection
        .query_row(
            "SELECT created_at FROM __drizzle_migrations ORDER BY created_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;

    let transaction = connection.transaction()?;
    for migration in MIGRATIONS {
        if last.is_some_and(|last| last >= migration.created_at) {
            continue;
        }
        transaction.execute_batch(migration.sql)?;
        transaction.execute(
            "INSERT INTO __drizzle_migrations (hash, created_at) VALUES (?1, ?2)",
            (
                hex::encode(Sha256::digest(migration.sql)),
                migration.created_at,
            ),
        )?;
    }
    transaction.commit()?;
    Ok(())
}
