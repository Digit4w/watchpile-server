//! Os widgets da Home. O filtro mora no widget, e widget sem pilha mostra a
//! biblioteca inteira. Os porquês estão em `src/features/home-widgets/` do
//! servidor Node.

use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, patch},
};
use rusqlite::{
    Connection, Row, ToSql,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    entries::{Entry, Status},
    piles::membership,
};
use crate::{
    App,
    db::{Changes, iso, owns},
    error::Error,
    extract::{Body, Move, Path, Validate, filled, present},
    session::User,
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/layout", patch(update_layout))
        .route("/{id}", patch(update).delete(remove))
        .route("/{id}/entries", get(list_entries))
        .route("/{id}/entries/{entry_id}", patch(move_entry))
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub id: i64,
    pub r#type: Kind,
    pub title: Option<String>,
    pub item_count: Option<i64>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub created_at: String,
    pub updated_at: String,
    pub filter: Value,
    /// Sem nenhuma, o widget mostra a biblioteca inteira.
    pub pile_ids: Vec<i64>,
}

fn select(tail: &str) -> String {
    format!(
        "SELECT id, type, title, item_count, x, y, w, h, {}, {}, filter,
                (SELECT json_group_array(pile_id) FROM widget_piles WHERE widget_id = home_widgets.id)
           FROM home_widgets WHERE {tail}",
        iso!("created_at"),
        iso!("updated_at"),
    )
}

fn from_row(row: &Row) -> rusqlite::Result<Widget> {
    Ok(Widget {
        id: row.get(0)?,
        r#type: row.get(1)?,
        title: row.get(2)?,
        item_count: row.get(3)?,
        x: row.get(4)?,
        y: row.get(5)?,
        w: row.get(6)?,
        h: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        filter: row.get(10)?,
        pile_ids: crate::db::json(row, 11)?,
    })
}

fn widgets_of(connection: &Connection, user_id: i64) -> Result<Vec<Widget>> {
    Ok(connection
        .prepare_cached(&select("user_id = ?1 ORDER BY id"))?
        .query_map([user_id], from_row)?
        .collect::<Result<_, _>>()?)
}

fn find(connection: &Connection, id: i64) -> rusqlite::Result<Widget> {
    connection.query_row(&select("id = ?1"), [id], from_row)
}

fn require(connection: &Connection, id: i64, user_id: i64) -> Result<()> {
    if owns(connection, "home_widgets", id, user_id)? {
        Ok(())
    } else {
        Err(Error::not_found("Widget not found").into())
    }
}

fn replace_piles(
    connection: &Connection,
    widget_id: i64,
    pile_ids: &[i64],
    user_id: i64,
) -> Result<()> {
    if !membership::owns_all(connection, pile_ids, user_id)? {
        return Err(Error::unprocessable("Pile not found").into());
    }
    connection.execute("DELETE FROM widget_piles WHERE widget_id = ?1", [widget_id])?;
    connection.execute(
        "INSERT INTO widget_piles (widget_id, pile_id)
         SELECT DISTINCT ?1, value FROM json_each(?2)",
        (widget_id, json!(pile_ids)),
    )?;
    Ok(())
}

async fn list(user: User, State(app): State<App>) -> Result<Json<Vec<Widget>>, Error> {
    let widgets = app
        .db
        .run(move |connection| widgets_of(connection, user.id))
        .await?;
    Ok(Json(widgets))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    List,
    Grid,
    Scroll,
    Stats,
}

impl ToSql for Kind {
    fn to_sql(&self, to: Assign) -> rusqlite::Result<()> {
        match self {
            Self::List => "list",
            Self::Grid => "grid",
            Self::Scroll => "scroll",
            Self::Stats => "stats",
        }
        .to_sql(to)
    }
}

impl FromSql for Kind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match value.as_str()? {
            "list" => Self::List,
            "grid" => Self::Grid,
            "scroll" => Self::Scroll,
            "stats" => Self::Stats,
            _ => return Err(FromSqlError::InvalidType),
        })
    }
}

/// Campo desconhecido é recusado: um filtro que ninguém aplica pareceria aplicado.
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Filter {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub media_type: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub status: Option<Vec<Status>>,
}

impl Filter {
    fn check(&self) -> Result<(), String> {
        if self.media_type.as_ref().is_some_and(Vec::is_empty)
            || self.status.as_ref().is_some_and(Vec::is_empty)
        {
            return Err("a filter must have at least one value".into());
        }
        Ok(())
    }
}

fn check_title(title: Option<&str>) -> Result<(), String> {
    if title.is_some_and(|title| title.encode_utf16().count() > 60) {
        return Err("title must have at most 60 characters".into());
    }
    Ok(())
}

fn check_item_count(count: Option<i64>) -> Result<(), String> {
    if count.is_some_and(|count| count < 1) {
        return Err("itemCount must be greater than zero".into());
    }
    Ok(())
}

fn check_layout(
    x: Option<i64>,
    y: Option<i64>,
    w: Option<i64>,
    h: Option<i64>,
) -> Result<(), String> {
    if x.is_some_and(|x| x < 0) || y.is_some_and(|y| y < 0) {
        return Err("x and y must not be negative".into());
    }
    if w.is_some_and(|w| w < 1) || h.is_some_and(|h| h < 1) {
        return Err("w and h must be at least 1".into());
    }
    Ok(())
}

fn default_size() -> i64 {
    4
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewWidget {
    r#type: Kind,
    title: Option<String>,
    #[serde(default)]
    filter: Filter,
    #[serde(default)]
    pile_ids: Vec<i64>,
    item_count: Option<i64>,
    #[serde(default)]
    x: i64,
    #[serde(default)]
    y: i64,
    #[serde(default = "default_size")]
    w: i64,
    #[serde(default = "default_size")]
    h: i64,
}

impl Validate for NewWidget {
    fn validate(&self) -> Result<(), String> {
        check_title(self.title.as_deref())?;
        self.filter.check()?;
        check_item_count(self.item_count)?;
        check_layout(Some(self.x), Some(self.y), Some(self.w), Some(self.h))
    }
}

async fn create(
    user: User,
    State(app): State<App>,
    Body(widget): Body<NewWidget>,
) -> Result<(StatusCode, Json<Widget>), Error> {
    let created = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "INSERT INTO home_widgets (user_id, type, title, filter, item_count, x, y, w, h)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                (
                    user.id,
                    widget.r#type,
                    filled(widget.title),
                    json!(widget.filter),
                    widget.item_count,
                    widget.x,
                    widget.y,
                    widget.w,
                    widget.h,
                ),
            )?;
            let id = transaction.last_insert_rowid();
            replace_piles(&transaction, id, &widget.pile_ids, user.id)?;
            let created = find(&transaction, id)?;
            transaction.commit()?;
            Ok(created)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
struct Placement {
    id: i64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

#[derive(Deserialize)]
struct Layout {
    widgets: Vec<Placement>,
}

impl Validate for Layout {
    fn validate(&self) -> Result<(), String> {
        if self.widgets.is_empty() {
            return Err("widgets must not be empty".into());
        }
        self.widgets
            .iter()
            .try_for_each(|at| check_layout(Some(at.x), Some(at.y), Some(at.w), Some(at.h)))
    }
}

/// A Home inteira de uma vez: arrastar um widget empurra os outros, e meia
/// arrumação salva seria uma tela que ninguém montou.
async fn update_layout(
    user: User,
    State(app): State<App>,
    Body(layout): Body<Layout>,
) -> Result<Json<Vec<Widget>>, Error> {
    let widgets = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            for at in layout.widgets {
                require(&transaction, at.id, user.id)?;
                transaction.execute(
                    "UPDATE home_widgets
                        SET x = ?1, y = ?2, w = ?3, h = ?4, updated_at = unixepoch()
                      WHERE id = ?5",
                    [at.x, at.y, at.w, at.h, at.id],
                )?;
            }
            transaction.commit()?;
            widgets_of(connection, user.id)
        })
        .await?;
    Ok(Json(widgets))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WidgetPatch {
    #[serde(default, deserialize_with = "present")]
    r#type: Option<Kind>,
    #[serde(default, deserialize_with = "present")]
    title: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    filter: Option<Filter>,
    #[serde(default, deserialize_with = "present")]
    pile_ids: Option<Vec<i64>>,
    #[serde(default, deserialize_with = "present")]
    item_count: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    x: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    y: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    w: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    h: Option<i64>,
}

impl Validate for WidgetPatch {
    fn validate(&self) -> Result<(), String> {
        check_title(self.title.as_ref().and_then(Option::as_deref))?;
        self.filter.as_ref().map_or(Ok(()), Filter::check)?;
        check_item_count(self.item_count.flatten())?;
        check_layout(self.x, self.y, self.w, self.h)
    }
}

async fn update(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Body(patch): Body<WidgetPatch>,
) -> Result<Json<Widget>, Error> {
    let updated = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            require(&transaction, id, user.id)?;
            let mut changes = Changes::default();
            changes.set("type", patch.r#type);
            changes.set("title", patch.title.map(filled));
            changes.set("filter", patch.filter.map(|filter| json!(filter)));
            changes.set("item_count", patch.item_count);
            changes.set("x", patch.x);
            changes.set("y", patch.y);
            changes.set("w", patch.w);
            changes.set("h", patch.h);
            changes.apply(&transaction, "home_widgets", id)?;
            if let Some(pile_ids) = patch.pile_ids {
                replace_piles(&transaction, id, &pile_ids, user.id)?;
            }
            let updated = find(&transaction, id)?;
            transaction.commit()?;
            Ok(updated)
        })
        .await?;
    Ok(Json(updated))
}

async fn remove(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Error> {
    app.db
        .run(move |connection| {
            require(connection, id, user.id)?;
            connection.execute("DELETE FROM home_widgets WHERE id = ?1", [id])?;
            Ok(StatusCode::NO_CONTENT)
        })
        .await
        .map_err(Error::from)
}

/// O que o widget mostra: as obras que passam no filtro e estão nas pilhas dele,
/// primeiro as que alguém ordenou à mão e depois as mais novas.
const RESOLVED: &str = "
    FROM home_widgets
    JOIN entries ON entries.user_id = home_widgets.user_id
    LEFT JOIN widget_entry_order AS manual
           ON manual.widget_id = home_widgets.id AND manual.entry_id = entries.id
   WHERE home_widgets.id = ?1
     AND (home_widgets.filter -> 'mediaType' IS NULL
          OR entries.media_type IN (SELECT value FROM json_each(home_widgets.filter, '$.mediaType')))
     AND (home_widgets.filter -> 'status' IS NULL
          OR entries.status IN (SELECT value FROM json_each(home_widgets.filter, '$.status')))
     AND (NOT EXISTS (SELECT 1 FROM widget_piles WHERE widget_id = home_widgets.id)
          OR entries.id IN (
            SELECT pile_entries.entry_id
              FROM widget_piles JOIN pile_entries ON pile_entries.pile_id = widget_piles.pile_id
             WHERE widget_piles.widget_id = home_widgets.id))
   ORDER BY manual.position NULLS LAST, entries.created_at DESC, entries.id DESC";

fn entries_of(connection: &Connection, widget_id: i64) -> Result<Vec<Entry>> {
    Ok(connection
        .prepare_cached(&format!(
            "SELECT {} {RESOLVED}
              LIMIT coalesce((SELECT item_count FROM home_widgets WHERE id = ?1), -1)",
            Entry::COLUMNS
        ))?
        .query_map([widget_id], Entry::from_row)?
        .collect::<Result<_, _>>()?)
}

async fn list_entries(
    user: User,
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Entry>>, Error> {
    let entries = app
        .db
        .run(move |connection| {
            require(connection, id, user.id)?;
            entries_of(connection, id)
        })
        .await?;
    Ok(Json(entries))
}

/// Grava a ordem de TUDO que o widget resolve, e não só da obra movida: as
/// outras deixariam de estar onde estavam quando uma obra nova entrasse.
async fn move_entry(
    user: User,
    State(app): State<App>,
    Path((id, entry_id)): Path<(i64, i64)>,
    Body(Move { after }): Body<Move>,
) -> Result<Json<Vec<Entry>>, Error> {
    let entries =
        app.db
            .run(move |connection| {
                require(connection, id, user.id)?;
                let mut order: Vec<i64> = connection
                    .prepare_cached(&format!("SELECT entries.id {RESOLVED}"))?
                    .query_map([id], |row| row.get(0))?
                    .collect::<Result<_, _>>()?;
                let from = order
                    .iter()
                    .position(|id| *id == entry_id)
                    .ok_or_else(|| Error::not_found("Entry not found in this widget"))?;
                if after == Some(entry_id) {
                    return Err(Error::unprocessable("An entry cannot sit behind itself").into());
                }
                order.remove(from);
                let to = match after {
                    None => 0,
                    Some(after) => {
                        1 + order.iter().position(|id| *id == after).ok_or_else(|| {
                            Error::unprocessable("Anchor entry is not in this widget")
                        })?
                    }
                };
                order.insert(to, entry_id);
                connection.execute(
                    "INSERT INTO widget_entry_order (widget_id, entry_id, position)
                 SELECT ?1, value, key FROM json_each(?2) WHERE true
                 ON CONFLICT (widget_id, entry_id) DO UPDATE SET position = excluded.position",
                    (id, json!(order)),
                )?;
                entries_of(connection, id)
            })
            .await?;
    Ok(Json(entries))
}
