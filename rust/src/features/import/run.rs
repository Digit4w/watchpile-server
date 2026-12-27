//! Quem roda os trabalhos: um lote por vez, deixando o servidor atender entre eles.

use std::{collections::HashSet, time::Duration};

use anyhow::Result;
use reqwest::{Method, StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use url::Url;

use super::{
    anilist,
    apply::{self, Item, Problem},
    csv,
    jobs::{self, End, Job, Kind, Mode, Tally},
    mal,
};
use crate::{
    App,
    features::{
        art,
        providers::outbound::{body_text, chain},
        titles::{Title, snapshot},
    },
    log::Level,
};

/// Cada lote é uma transação.
const BATCH: usize = 200;

/// Entre um lote e outro, para quem está na tela alcançar o banco.
const PAUSE: Duration = Duration::from_millis(10);

/// Uma lista inteira demora mais que uma busca.
const TIMEOUT: Duration = Duration::from_secs(60);

pub enum Source {
    Csv(String),
    Anilist { username: String },
    Mal { username: String, client_id: String },
}

impl Source {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Csv(_) => "csv",
            Self::Anilist { .. } => "anilist",
            Self::Mal { .. } => mal::PROVIDER,
        }
    }

    async fn read(self, app: &App) -> Result<Reading> {
        match self {
            Self::Csv(text) => csv::read(&text),
            Self::Anilist { username } => anilist::read(app, &username).await,
            Self::Mal {
                username,
                client_id,
            } => mal::read(app, &username, &client_id).await,
        }
    }
}

/// O que uma fonte trouxe.
#[derive(Default)]
pub struct Reading {
    pub items: Vec<Item>,
    /// O que já não serviu na leitura.
    pub problems: Vec<Problem>,
}

/// O import inteiro não deu, por um motivo que a tela sabe explicar.
#[derive(Debug)]
pub struct Failure {
    pub kind: &'static str,
    pub params: Value,
}

impl Failure {
    pub fn new(kind: &'static str, params: Value) -> Self {
        Self { kind, params }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.kind)
    }
}

impl std::error::Error for Failure {}

/// Um pedido a uma fonte. Não responder é um motivo que a tela explica.
pub async fn ask(
    app: &App,
    source: &str,
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<String>,
) -> Result<(StatusCode, String)> {
    let answer = async {
        let response = app
            .outbound
            .send(method, url, headers, body, TIMEOUT)
            .await?;
        Ok::<_, reqwest::Error>((response.status(), body_text(response).await?))
    };
    answer.await.map_err(|error| {
        app.log.write(
            Level::Warn,
            "import source unreachable",
            json!({ "source": source, "err": { "message": chain(&error) } }),
        );
        Failure::new("source-down", json!({})).into()
    })
}

/// Roda um trabalho e fecha a linha dele, dê no que der: uma esquecida em `running`
/// não deixaria nenhum outro começar. Devolve o que ele trouxe, se foi até o fim.
async fn supervise<T: Send + 'static>(
    app: &App,
    job_id: i64,
    what: &str,
    work: impl Future<Output = Result<(End, T)>> + Send + 'static,
) -> Option<T> {
    // Numa tarefa própria, para um pânico também chegar aqui como erro.
    let outcome = match tokio::spawn(work).await {
        Ok(outcome) => outcome,
        Err(error) => Err(error.into()),
    };
    let log = |level, message: &str, detail: Value| {
        let mut fields = json!({ "jobId": job_id });
        fields[if level == Level::Error { "err" } else { "kind" }] = detail;
        app.log.write(level, &format!("{what} {message}"), fields);
    };
    let (end, brought) = match outcome {
        Ok((end, brought)) => (end, Some(brought)),
        Err(error) => {
            let Failure { kind, params } = error.downcast().unwrap_or_else(|error| {
                let detail = json!({ "message": format!("{error:#}") });
                log(Level::Error, "failed unexpectedly", detail);
                Failure::new("unexpected", json!({}))
            });
            log(Level::Warn, "failed", json!(kind));
            (End::Failed { kind, params }, None)
        }
    };
    let done = matches!(end, End::Done { .. });
    let closed = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            jobs::finish(&transaction, job_id, &end)?;
            Ok(transaction.commit()?)
        })
        .await;
    if let Err(error) = closed {
        let detail = json!({ "message": format!("{error:#}") });
        log(Level::Error, "could not be closed", detail);
        return None;
    }
    brought.filter(|_| done)
}

/// Lê a fonte, põe as obras na biblioteca e depois busca a arte delas, que é outro
/// trabalho com outro contador.
pub fn import(app: &App, job: &Job, source: Source, mode: Mode) {
    let (app, job_id, user_id) = (app.clone(), job.id, job.user_id);
    tokio::spawn(async move {
        let slug = source.slug();
        let work = {
            let app = app.clone();
            async move {
                let reading = source.read(&app).await?;
                let titles = titles_of(&reading.items);
                let end = add_all(&app, job_id, user_id, reading, mode).await?;
                Ok((end, titles))
            }
        };
        let titles = supervise(&app, job_id, "import", work).await;
        let Some(titles) = titles.filter(|titles| !titles.is_empty()) else {
            return;
        };
        // Já havendo uma busca em andamento, a arte vem quando a carta aparecer.
        if let Err(error) = sweep(&app, user_id, Kind::Enrich, Some(slug), mode, titles).await {
            app.log.write(
                Level::Error,
                "art fill could not start",
                json!({ "jobId": job_id, "err": { "message": format!("{error:#}") } }),
            );
        }
    });
}

/// De qual catálogo sai a arte de cada obra: o primeiro que a fonte disse.
fn titles_of(items: &[Item]) -> Vec<Title> {
    items
        .iter()
        .filter_map(|item| {
            let link = item.links.first()?;
            Some(Title {
                provider: link.provider.clone(),
                external_id: link.external_id.clone(),
                media_type: item.media_type.clone(),
            })
        })
        .collect()
}

async fn add_all(
    app: &App,
    job_id: i64,
    user_id: i64,
    reading: Reading,
    mode: Mode,
) -> Result<End> {
    let Reading { items, problems } = reading;
    let total = items.len();
    let mut stop = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            jobs::set_total(&transaction, job_id, total)?;
            let tally = Tally {
                problems,
                ..Tally::default()
            };
            let stop = jobs::add(&transaction, job_id, tally)?;
            transaction.commit()?;
            Ok(stop)
        })
        .await?;
    let mut items = items.into_iter();
    loop {
        let batch: Vec<_> = items.by_ref().take(BATCH).collect();
        if batch.is_empty() {
            return Ok(End::Done { updated: 0 });
        }
        if stop {
            return Ok(End::Cancelled { updated: 0 });
        }
        stop = app
            .db
            .run(move |connection| {
                let transaction = connection.transaction()?;
                let mut tally = Tally::default();
                for item in &batch {
                    apply::apply(&transaction, user_id, item, mode, &mut tally)?;
                }
                let stop = jobs::add(&transaction, job_id, tally)?;
                transaction.commit()?;
                Ok(stop)
            })
            .await?;
        tokio::time::sleep(PAUSE).await;
    }
}

/// Busca a arte e o detalhe de cada obra. Em `Refresh` busca de novo o que já tem,
/// e leva o total que mudou às obras. `None` quando já há um destes rodando.
pub async fn sweep(
    app: &App,
    user_id: i64,
    kind: Kind,
    source: Option<&'static str>,
    mode: Mode,
    mut titles: Vec<Title>,
) -> Result<Option<i64>> {
    let mut seen = HashSet::new();
    titles.retain(|title| seen.insert(title.clone()));
    let job = app
        .db
        .run(move |connection| Ok(jobs::start(connection, user_id, kind, source, mode)?))
        .await?;
    let Some(Job { id, .. }) = job else {
        return Ok(None);
    };
    let app = app.clone();
    tokio::spawn(async move {
        let work = visit(app.clone(), id, titles, kind == Kind::Refresh);
        supervise(&app, id, "art fill", work).await;
    });
    Ok(Some(id))
}

async fn visit(app: App, job_id: i64, titles: Vec<Title>, again: bool) -> Result<(End, ())> {
    let total = titles.len();
    let mut updated = 0;
    let mut stop = app
        .db
        .run(move |connection| Ok(jobs::set_total(connection, job_id, total)?))
        .await?;
    for (index, title) in titles.into_iter().enumerate() {
        if stop {
            return Ok((End::Cancelled { updated }, ()));
        }
        art::fill_quietly(&app, &title, again).await;
        let changed;
        (stop, changed) = app
            .db
            .run(move |connection| {
                let changed = match again {
                    true => snapshot::spread_total(connection, &title)?,
                    false => 0,
                };
                Ok((jobs::set_processed(connection, job_id, index + 1)?, changed))
            })
            .await?;
        updated += changed;
    }
    Ok((
        match stop {
            true => End::Cancelled { updated },
            false => End::Done { updated },
        },
        (),
    ))
}
