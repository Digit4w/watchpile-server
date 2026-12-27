//! O log deste servidor na tela, e inteiro para baixar. As regras e os porquês
//! estão em `src/features/logs/` do servidor Node.

use std::{fs, io, path::Path};

use anyhow::{Context, Result};
use axum::{Json, Router, extract::State, response::Response, routing::get};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    App,
    error::Error,
    extract::Query,
    http::attachment,
    log::{Level, Log, log_file_name},
    session::Admin,
};

const PAGE_SIZE: usize = 1000;

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(read))
        .route("/download", get(download))
}

/// Cada recorte traz o próprio nível e os mais graves.
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    All,
    Warn,
    Error,
}

impl Filter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    fn min_level(self) -> i64 {
        match self {
            Self::All => 0,
            Self::Warn => Level::Warn as i64,
            Self::Error => Level::Error as i64,
        }
    }
}

#[derive(Deserialize)]
struct PageQuery {
    #[serde(default)]
    level: Filter,
    before: Option<f64>,
    after: Option<f64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Line {
    pub time: Value,
    pub level: i64,
    pub msg: String,
    pub fields: Map<String, Value>,
    pub err: Option<LineError>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LineError {
    pub r#type: Option<String>,
    pub message: Option<String>,
    pub stack: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub lines: Vec<Line>,
    pub has_older: bool,
    pub usage: Usage,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub files: usize,
    pub bytes: u64,
    pub limit_bytes: u64,
}

impl Line {
    /// O instante, em milissegundos. É ele que diz de onde continuar a leitura.
    pub fn at(&self) -> f64 {
        self.time.as_f64().unwrap_or_default()
    }
}

/// Linha que não é do nosso log não aparece. `log` raspa de novo na leitura: um
/// segredo pode ter sido gravado antes de o servidor saber que era um.
fn parse(log: &Log, text: &str) -> Option<Line> {
    let mut fields: Map<String, Value> = serde_json::from_str(&log.redact(text)).ok()?;
    let time = fields.shift_remove("time").filter(Value::is_number)?;
    let level = fields.shift_remove("level")?.as_i64()?;
    let text_of = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    let msg = text_of(fields.shift_remove("msg").as_ref()).unwrap_or_default();
    let err = fields.shift_remove("err").and_then(|err| {
        err.is_object().then(|| LineError {
            r#type: text_of(err.get("type")),
            message: text_of(err.get("message")),
            stack: text_of(err.get("stack")),
        })
    });
    for name in ["pid", "hostname"] {
        fields.shift_remove(name);
    }
    Some(Line {
        time,
        level,
        msg,
        fields,
        err,
    })
}

/// Um arquivo do log, ou nada quando ele ainda não existe.
fn read_file(dir: &Path, index: usize) -> Result<Option<String>> {
    let path = dir.join(log_file_name(index));
    match fs::read(&path) {
        // Uma linha cortada no meio não pode esconder o arquivo inteiro.
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// As linhas mais novas que passam no recorte, da mais velha para a mais nova, e
/// se ficou alguma mais velha de fora.
fn page(app: &App, query: &PageQuery) -> Result<(Vec<Line>, bool)> {
    let mut lines = Vec::new();
    let mut has_older = false;
    'files: for index in 0..app.config.log_files {
        let Some(text) = read_file(&app.config.log_dir, index)? else {
            continue;
        };
        for line in text.lines().rev().filter_map(|text| parse(&app.log, text)) {
            let time = line.at();
            if query.after.is_some_and(|after| time <= after) {
                break 'files;
            }
            if query.before.is_some_and(|before| time >= before)
                || line.level < query.level.min_level()
            {
                continue;
            }
            if lines.len() == PAGE_SIZE {
                has_older = true;
                break 'files;
            }
            lines.push(line);
        }
    }
    lines.reverse();
    Ok((lines, has_older))
}

fn usage(app: &App) -> Usage {
    let sizes: Vec<u64> = (0..app.config.log_files)
        .filter_map(|index| fs::metadata(app.config.log_dir.join(log_file_name(index))).ok())
        .map(|file| file.len())
        .collect();
    Usage {
        files: sizes.len(),
        bytes: sizes.iter().sum(),
        limit_bytes: app.config.log_max_bytes * app.config.log_files as u64,
    }
}

async fn read(
    _: Admin,
    State(app): State<App>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page>, Error> {
    let page = blocking(move || {
        let (lines, has_older) = page(&app, &query)?;
        Ok(Page {
            lines,
            has_older,
            usage: usage(&app),
        })
    })
    .await?;
    Ok(Json(page))
}

/// Todo arquivo que existe, do mais velho para o mais novo.
async fn download(_: Admin, State(app): State<App>) -> Result<Response, Error> {
    let today: String = app
        .db
        .run(|connection| Ok(connection.query_row("SELECT date('now')", [], |row| row.get(0))?))
        .await?;
    let text = blocking(move || {
        let mut all = String::new();
        for index in (0..app.config.log_files).rev() {
            for line in read_file(&app.config.log_dir, index)?
                .unwrap_or_default()
                .lines()
                .filter(|line| !line.is_empty())
            {
                all.push_str(&app.log.redact(line));
                all.push('\n');
            }
        }
        Ok(all)
    })
    .await?;
    Ok(attachment(
        "application/x-ndjson; charset=utf-8",
        &format!("watchpile-log-{today}.jsonl"),
        text,
    ))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}
