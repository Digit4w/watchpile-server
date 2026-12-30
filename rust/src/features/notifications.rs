//! O sino. A notificação guarda o que aconteceu, e quem escreve a frase é a tela.
//! As regras e os porquês estão em `src/features/notifications/` do servidor Node.

use std::collections::HashMap;

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    providers::credentials::{self, Source},
    updates::{self, Updates},
};
use crate::{
    App,
    db::{self, iso},
    error::Error,
    extract::{Body, Path, Query, Validate},
    log::{Level, Log},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list))
        .route("/unread-count", get(unread_count))
        .route("/read", post(mark_read))
        .route("/{id}/dismiss", post(dismiss))
}

/// O que esta pessoa vê: o que é dela, e o que é da instância se for admin. Os
/// parâmetros são `?1` (id) e `?2` (é admin).
const VISIBLE: &str = "(user_id = ?1 OR (?2 AND audience = 'instance'))";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: i64,
    pub audience: String,
    pub severity: String,
    pub kind: String,
    pub params: Map<String, Value>,
    pub created_at: String,
    pub read: bool,
    pub dismissed: bool,
}

/// Só texto e número, que é o que a tela sabe pôr numa frase.
fn params_of(log: &Log, text: &str) -> Map<String, Value> {
    match serde_json::from_str(text) {
        Ok(Value::Object(mut params)) => {
            params.retain(|_, value| value.is_string() || value.is_number());
            params
        }
        Ok(_) => Map::new(),
        Err(error) => {
            log.write(
                Level::Error,
                "notification params are not valid JSON",
                json!({ "err": { "type": "Error", "message": error.to_string() } }),
            );
            Map::new()
        }
    }
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Include {
    #[default]
    Open,
    All,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    Instance,
    User,
}

fn default_limit() -> i64 {
    50
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    include: Include,
    audience: Option<Audience>,
    #[serde(default = "default_limit")]
    limit: i64,
    cursor: Option<i64>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub notifications: Vec<Notification>,
    pub next_cursor: Option<i64>,
}

async fn list(
    user: User,
    State(app): State<App>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Page>, Error> {
    if !(1..=200).contains(&query.limit) {
        return Err(Error::bad_request("limit must be between 1 and 200"));
    }
    if user.is_admin {
        updates::check_if_stale(&app).await?;
    }
    let state = app.clone();
    let page = app
        .db
        .run(move |connection| {
            reconcile(connection, &state.log, &user)?;
            let audience = query.audience.map(|audience| match audience {
                Audience::Instance => "instance",
                Audience::User => "user",
            });
            // Uma a mais do que a página, para saber se existe a próxima.
            let mut notifications = connection
                .prepare_cached(&format!(
                    "SELECT id, audience, severity, kind, params, {},
                            read_at IS NOT NULL, dismissed_at IS NOT NULL
                       FROM notifications
                      WHERE {VISIBLE}
                        AND (?3 OR dismissed_at IS NULL)
                        AND (?4 IS NULL OR audience = ?4)
                        AND (?5 IS NULL OR id < ?5)
                      ORDER BY id DESC LIMIT ?6",
                    iso!("created_at")
                ))?
                .query_map(
                    (
                        user.id,
                        user.is_admin,
                        query.include == Include::All,
                        audience,
                        query.cursor,
                        query.limit + 1,
                    ),
                    |row| {
                        Ok(Notification {
                            id: row.get(0)?,
                            audience: row.get(1)?,
                            severity: row.get(2)?,
                            kind: row.get(3)?,
                            params: params_of(&state.log, &row.get::<_, String>(4)?),
                            created_at: row.get(5)?,
                            read: row.get(6)?,
                            dismissed: row.get(7)?,
                        })
                    },
                )?
                .collect::<Result<Vec<_>, _>>()?;
            let has_more = notifications.len() as i64 > query.limit;
            notifications.truncate(query.limit as usize);
            Ok(Page {
                next_cursor: notifications
                    .last()
                    .filter(|_| has_more)
                    .map(|last| last.id),
                notifications,
            })
        })
        .await?;
    Ok(Json(page))
}

#[derive(Default, Serialize, Deserialize)]
pub struct Unread {
    pub count: i64,
    /// A pior entre as não lidas.
    pub severity: Option<String>,
}

fn unread(connection: &Connection, user: &User) -> rusqlite::Result<Unread> {
    connection.query_row(
        &format!(
            "SELECT count(*), CASE max(CASE severity
                                         WHEN 'danger' THEN 3 WHEN 'warning' THEN 2 ELSE 1 END)
                              WHEN 3 THEN 'danger' WHEN 2 THEN 'warning' WHEN 1 THEN 'info' END
               FROM notifications
              WHERE {VISIBLE} AND read_at IS NULL AND dismissed_at IS NULL"
        ),
        (user.id, user.is_admin),
        |row| {
            Ok(Unread {
                count: row.get(0)?,
                severity: row.get(1)?,
            })
        },
    )
}

async fn unread_count(user: User, State(app): State<App>) -> Result<Json<Unread>, Error> {
    if user.is_admin {
        updates::check_if_stale(&app).await?;
    }
    let state = app.clone();
    let unread = app
        .db
        .run(move |connection| {
            reconcile(connection, &state.log, &user)?;
            Ok(unread(connection, &user)?)
        })
        .await?;
    Ok(Json(unread))
}

#[derive(Deserialize)]
struct Seen {
    ids: Vec<i64>,
}

impl Validate for Seen {
    fn validate(&self) -> Result<(), String> {
        if self.ids.len() > 200 {
            return Err("ids must have at most 200 items".into());
        }
        Ok(())
    }
}

async fn mark_read(
    user: User,
    State(app): State<App>,
    Body(Seen { ids }): Body<Seen>,
) -> Result<Json<Unread>, Error> {
    let unread = app
        .db
        .run(move |connection| {
            connection.execute(
                &format!(
                    "UPDATE notifications SET read_at = unixepoch()
                      WHERE {VISIBLE} AND read_at IS NULL
                        AND id IN (SELECT value FROM json_each(?3))"
                ),
                (user.id, user.is_admin, json!(ids)),
            )?;
            Ok(unread(connection, &user)?)
        })
        .await?;
    Ok(Json(unread))
}

async fn dismiss(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, Error> {
    app.db
        .run(move |connection| {
            connection
                .query_row(
                    &format!(
                        "UPDATE notifications SET dismissed_at = unixepoch()
                          WHERE {VISIBLE} AND id = ?3 AND dismissed_at IS NULL RETURNING id"
                    ),
                    (user.id, user.is_admin, id),
                    |_| Ok(()),
                )
                .optional()?
                .ok_or_else(|| Error::not_found("No such notification").into())
        })
        .await?;
    Ok(Json(json!({ "message": "Dismissed" })))
}

/// Põe o sino de acordo com o que é verdade agora: avisa uma vez por condição, e
/// dispensa sozinho a que deixou de valer. Só quem veria o resultado dispara.
fn reconcile(connection: &mut Connection, log: &Log, user: &User) -> Result<()> {
    if !user.is_admin {
        return Ok(());
    }
    let transaction = connection.transaction()?;
    let mut conditions = provider_conditions(&transaction, log)?;
    if let Some((version, url)) = Updates::read(&transaction)?.news() {
        conditions.push(Condition {
            kind: "update-available",
            // Nada está quebrado.
            severity: "info",
            params: json!({ "version": version, "url": url }),
            // Cada versão avisa uma vez.
            subject: version,
        });
    }
    let mut still_true = Vec::new();
    for condition in conditions {
        let key = format!("instance:{}:{}", condition.kind, condition.subject);
        // Sem o `NOT EXISTS` cada leitura do sino gastaria um id; olhar também as
        // dispensadas impede que um aviso dispensado volte como não lido enquanto a
        // condição continua valendo.
        transaction.execute(
            "INSERT INTO notifications (audience, severity, kind, params, dedupe_key)
             SELECT 'instance', ?1, ?2, ?3, ?4
              WHERE NOT EXISTS (SELECT 1 FROM notifications WHERE dedupe_key = ?4)",
            (condition.severity, condition.kind, condition.params, &key),
        )?;
        still_true.push(key);
    }
    transaction.execute(
        "UPDATE notifications SET dismissed_at = unixepoch()
          WHERE dismissed_at IS NULL
            AND (dedupe_key LIKE 'instance:provider-%' OR dedupe_key LIKE 'instance:update-%')
            AND dedupe_key NOT IN (SELECT value FROM json_each(?1))",
        [json!(still_true)],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Um aviso para o admin que aparece uma vez na vida da instalação, mesmo depois
/// de dispensado.
pub fn emit_once(
    connection: &Connection,
    kind: &'static str,
    params: Value,
    key: &str,
) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO notifications (audience, severity, kind, params, dedupe_key)
         SELECT 'instance', 'warning', ?1, ?2, ?3
          WHERE NOT EXISTS (SELECT 1 FROM notifications WHERE dedupe_key = ?3)",
        (kind, params, key),
    )?;
    Ok(())
}

struct Condition {
    kind: &'static str,
    severity: &'static str,
    /// O que distingue esta condição das outras do mesmo tipo.
    subject: String,
    params: Value,
}

/// Provedor que serve algum tipo e está sem chave, ou com a que o produto
/// embarca. O que não serve tipo nenhum está ocioso, e não quebrado.
fn provider_conditions(connection: &Connection, log: &Log) -> Result<Vec<Condition>> {
    #[derive(Deserialize)]
    struct Spec {
        key: String,
    }

    let mut conditions = Vec::new();
    let mut statement = connection.prepare_cached(
        "SELECT slug, name, credentials, credential_values FROM providers
          WHERE slug IN (SELECT provider_slug FROM media_type_providers) ORDER BY id",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let slug: String = row.get(0)?;
        let specs: Vec<Spec> = db::json(row, 2)?;
        let stored: HashMap<String, String> = db::json(row, 3)?;
        let sources: Vec<Source> = specs
            .iter()
            .map(|spec| credentials::resolve(log, &slug, &spec.key, &stored).source)
            .collect();
        let kind = if sources.contains(&Source::None) {
            "provider-missing-key"
        } else if sources.contains(&Source::Embedded) {
            "provider-embedded-key"
        } else {
            continue;
        };
        conditions.push(Condition {
            kind,
            severity: "warning",
            params: json!({ "provider": row.get::<_, String>(1)?, "providerSlug": slug }),
            subject: slug,
        });
    }
    Ok(conditions)
}
