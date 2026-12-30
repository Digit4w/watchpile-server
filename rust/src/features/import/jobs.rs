//! A linha de cada trabalho em segundo plano, em `import_jobs`. Ela guarda o que
//! aconteceu, e quem escreve a frase é a tela.

use rusqlite::{Connection, OptionalExtension, Row, ToSql, types::Assign};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::apply::Problem;
use crate::db::{self, iso};

/// Quantos problemas ficam guardados. A contagem não tem teto.
const MAX_STORED_PROBLEMS: usize = 100;

/// Um de cada roda por vez, e quem garante é um índice do banco.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Import,
    Enrich,
    Refresh,
}

impl ToSql for Kind {
    fn to_sql(&self, to: Assign) -> rusqlite::Result<()> {
        match self {
            Self::Import => "import",
            Self::Enrich => "enrich",
            Self::Refresh => "refresh",
        }
        .to_sql(to)
    }
}

/// O que fazer com a obra que a pessoa já tem.
#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Skip,
    Overwrite,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Overwrite => "overwrite",
        }
    }
}

impl ToSql for Mode {
    fn to_sql(&self, to: Assign) -> rusqlite::Result<()> {
        self.as_str().to_sql(to)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: i64,
    #[serde(skip)]
    pub user_id: i64,
    pub kind: String,
    pub source: Option<String>,
    pub mode: String,
    pub status: String,
    /// Nulo enquanto a fonte não respondeu.
    pub total: Option<i64>,
    pub processed: i64,
    pub added: i64,
    pub skipped: i64,
    pub updated: i64,
    /// Parte de `added`: entraram sem um dos vínculos que poderiam ter.
    pub unmatched: i64,
    pub problem_count: i64,
    pub problems: Vec<Problem>,
    pub error_kind: Option<String>,
    pub error_params: Option<Value>,
    pub cancel_requested_at: Option<String>,
    pub dismissed_at: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

impl Job {
    const COLUMNS: &str = concat!(
        "id, user_id, kind, source, mode, status, total, processed, added, skipped, updated, ",
        "unmatched, problem_count, problems, error_kind, error_params, ",
        iso!("cancel_requested_at"),
        ", ",
        iso!("dismissed_at"),
        ", ",
        iso!("started_at"),
        ", ",
        iso!("finished_at"),
    );

    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        let error_kind: Option<String> = row.get(14)?;
        Ok(Self {
            id: row.get(0)?,
            user_id: row.get(1)?,
            kind: row.get(2)?,
            source: row.get(3)?,
            mode: row.get(4)?,
            status: row.get(5)?,
            total: row.get(6)?,
            processed: row.get(7)?,
            added: row.get(8)?,
            skipped: row.get(9)?,
            updated: row.get(10)?,
            unmatched: row.get(11)?,
            problem_count: row.get(12)?,
            problems: db::json(row, 13)?,
            error_params: match error_kind {
                Some(_) => db::json(row, 15)?,
                None => None,
            },
            error_kind,
            cancel_requested_at: row.get(16)?,
            dismissed_at: row.get(17)?,
            started_at: row.get(18)?,
            finished_at: row.get(19)?,
        })
    }

    pub fn is_running(&self) -> bool {
        self.status == "running"
    }

    /// Está rodando, ou caiu e a pessoa ainda não dispensou o aviso.
    pub fn needs_attention(&self) -> bool {
        self.is_running() || (self.status == "failed" && self.dismissed_at.is_none())
    }
}

/// `None` quando já há um deste tipo rodando.
pub fn start(
    connection: &Connection,
    user_id: i64,
    kind: Kind,
    source: Option<&str>,
    mode: Mode,
) -> rusqlite::Result<Option<Job>> {
    connection
        .query_row(
            &format!(
                "INSERT INTO import_jobs (user_id, kind, source, mode, status)
                 VALUES (?1, ?2, ?3, ?4, 'running')
                 ON CONFLICT (status, kind) WHERE status = 'running' DO NOTHING
                 RETURNING {}",
                Job::COLUMNS
            ),
            (user_id, kind, source, mode),
            Job::from_row,
        )
        .optional()
}

pub fn running(connection: &Connection, kind: Kind) -> rusqlite::Result<Option<Job>> {
    connection
        .query_row(
            &format!(
                "SELECT {} FROM import_jobs WHERE status = 'running' AND kind = ?1",
                Job::COLUMNS
            ),
            [kind],
            Job::from_row,
        )
        .optional()
}

pub fn latest(connection: &Connection, user_id: i64, kind: Kind) -> rusqlite::Result<Option<Job>> {
    connection
        .query_row(
            &format!(
                "SELECT {} FROM import_jobs WHERE user_id = ?1 AND kind = ?2
                  ORDER BY import_jobs.started_at DESC, id DESC LIMIT 1",
                Job::COLUMNS
            ),
            (user_id, kind),
            Job::from_row,
        )
        .optional()
}

/// Quem parou no meio porque o servidor parou. Sem isto o índice que deixa rodar um
/// por vez trancaria a instalação.
pub fn close_interrupted(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute(
        "UPDATE import_jobs SET status = 'failed', error_kind = 'interrupted',
                                finished_at = unixepoch()
          WHERE status = 'running'",
        [],
    )?;
    Ok(())
}

/// Diz o tamanho do trabalho, e devolve se já pediram para parar.
pub fn set_total(connection: &Connection, id: i64, total: usize) -> rusqlite::Result<bool> {
    connection.query_row(
        "UPDATE import_jobs SET total = ?2 WHERE id = ?1
         RETURNING cancel_requested_at IS NOT NULL",
        (id, total as i64),
        |row| row.get(0),
    )
}

/// Diz quantas já foram, e devolve se já pediram para parar.
pub fn set_processed(connection: &Connection, id: i64, processed: usize) -> rusqlite::Result<bool> {
    connection.query_row(
        "UPDATE import_jobs SET processed = ?2 WHERE id = ?1
         RETURNING cancel_requested_at IS NOT NULL",
        (id, processed as i64),
        |row| row.get(0),
    )
}

/// O que um lote do import fez.
#[derive(Default)]
pub struct Tally {
    pub processed: i64,
    pub added: i64,
    pub skipped: i64,
    pub updated: i64,
    pub unmatched: i64,
    pub problems: Vec<Problem>,
}

/// Soma o lote, e devolve se já pediram para parar.
pub fn add(connection: &Connection, id: i64, mut tally: Tally) -> rusqlite::Result<bool> {
    let mut problems: Vec<Problem> = connection.query_row(
        "SELECT problems FROM import_jobs WHERE id = ?1",
        [id],
        |row| db::json(row, 0),
    )?;
    let count = tally.problems.len() as i64;
    problems.append(&mut tally.problems);
    problems.truncate(MAX_STORED_PROBLEMS);
    connection.query_row(
        "UPDATE import_jobs SET processed = processed + ?2, added = added + ?3,
                skipped = skipped + ?4, updated = updated + ?5, unmatched = unmatched + ?6,
                problem_count = problem_count + ?7, problems = ?8
          WHERE id = ?1 RETURNING cancel_requested_at IS NOT NULL",
        (
            id,
            tally.processed,
            tally.added,
            tally.skipped,
            tally.updated,
            tally.unmatched,
            count,
            json!(problems).to_string(),
        ),
        |row| row.get(0),
    )
}

/// Como um trabalho terminou.
pub enum End {
    /// `updated` é de quem relê a biblioteca: o import já somou o dele.
    Done {
        updated: usize,
    },
    /// Quem pediu para parar está olhando a tela, e por isso não há aviso.
    Cancelled {
        updated: usize,
    },
    Failed {
        kind: &'static str,
        params: Value,
    },
}

/// Fecha a linha. Import que terminou ou caiu avisa no sino de quem o pediu.
pub fn finish(connection: &Connection, id: i64, end: &End) -> rusqlite::Result<()> {
    let (status, updated, error) = match end {
        End::Done { updated } => ("done", *updated, None),
        End::Cancelled { updated } => ("cancelled", *updated, None),
        End::Failed { kind, params } => ("failed", 0, Some((kind, params.to_string()))),
    };
    let (error_kind, error_params) = error.unzip();
    connection.execute(
        "UPDATE import_jobs SET status = ?2, updated = updated + ?3, error_kind = ?4,
                error_params = coalesce(?5, error_params), finished_at = unixepoch()
          WHERE id = ?1",
        (id, status, updated as i64, error_kind, error_params),
    )?;
    let notice = match end {
        End::Done { .. } => {
            "INSERT INTO notifications (audience, user_id, severity, kind, params)
             SELECT 'user', user_id, 'info', 'import-finished',
                    json_object('source', source, 'added', added, 'problemCount', problem_count)
               FROM import_jobs WHERE id = ?1 AND kind = 'import'"
        }
        End::Failed { .. } => {
            "INSERT INTO notifications (audience, user_id, severity, kind, params)
             SELECT 'user', user_id, 'warning', 'import-failed',
                    json_object('source', source, 'reason', error_kind)
               FROM import_jobs WHERE id = ?1 AND kind = 'import'"
        }
        End::Cancelled { .. } => return Ok(()),
    };
    connection.execute(notice, [id])?;
    Ok(())
}

/// `None` quando não há o que parar, ou quando é de outra pessoa.
pub fn request_cancel(
    connection: &Connection,
    id: i64,
    user_id: i64,
) -> rusqlite::Result<Option<Job>> {
    connection
        .query_row(
            &format!(
                "UPDATE import_jobs SET cancel_requested_at = unixepoch()
                  WHERE id = ?1 AND user_id = ?2 AND status = 'running'
                    AND cancel_requested_at IS NULL RETURNING {}",
                Job::COLUMNS
            ),
            [id, user_id],
            Job::from_row,
        )
        .optional()
}

pub fn dismiss(connection: &Connection, id: i64, user_id: i64) -> rusqlite::Result<Option<Job>> {
    connection
        .query_row(
            &format!(
                "UPDATE import_jobs SET dismissed_at = unixepoch()
                  WHERE id = ?1 AND user_id = ?2 AND status = 'failed'
                    AND dismissed_at IS NULL RETURNING {}",
                Job::COLUMNS
            ),
            [id, user_id],
            Job::from_row,
        )
        .optional()
}

/// Apaga o que terminou, e quantos foram. O que está rodando fica.
pub fn clear_history(connection: &Connection, user_id: i64) -> rusqlite::Result<usize> {
    connection.execute(
        "DELETE FROM import_jobs WHERE user_id = ?1 AND status <> 'running'",
        [user_id],
    )
}
