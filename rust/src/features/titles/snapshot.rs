//! A última resposta de cada obra, para a tela sobreviver ao provedor fora do ar.
//! É da instalação e não de uma pessoa, como a arte.

use rusqlite::{Connection, OptionalExtension};

use super::Title;
use crate::{db::iso, features::providers::detail::Work};

pub struct Snapshot {
    pub title: String,
    pub year: Option<i64>,
    pub synopsis: Option<String>,
    pub art: Option<String>,
    pub total: Option<i64>,
    pub subtype: Option<String>,
    pub score: Option<f64>,
    pub votes: Option<i64>,
    pub fetched_at: String,
}

pub fn read(connection: &Connection, title: &Title) -> rusqlite::Result<Option<Snapshot>> {
    connection
        .prepare_cached(concat!(
            "SELECT title, year, synopsis, art, total, subtype, score, votes, ",
            iso!("fetched_at"),
            " FROM title_snapshots
              WHERE provider = ?1 AND external_id = ?2 AND media_type = ?3"
        ))?
        .query_row(
            [&title.provider, &title.external_id, &title.media_type],
            |row| {
                Ok(Snapshot {
                    title: row.get(0)?,
                    year: row.get(1)?,
                    synopsis: row.get(2)?,
                    art: row.get(3)?,
                    total: row.get(4)?,
                    subtype: row.get(5)?,
                    score: row.get(6)?,
                    votes: row.get(7)?,
                    fetched_at: row.get(8)?,
                })
            },
        )
        .optional()
}

/// Sem título a resposta não era de uma obra, e não apaga a cópia boa.
pub fn write(connection: &Connection, title: &Title, work: &Work) -> rusqlite::Result<()> {
    if work.title.is_empty() {
        return Ok(());
    }
    connection
        .prepare_cached(
            "INSERT INTO title_snapshots (provider, external_id, media_type, title, year,
                                          synopsis, art, total, subtype, score, votes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (provider, external_id, media_type) DO UPDATE SET
                title = excluded.title, year = excluded.year, synopsis = excluded.synopsis,
                art = excluded.art, total = excluded.total, subtype = excluded.subtype,
                score = excluded.score, votes = excluded.votes, fetched_at = unixepoch()",
        )?
        .execute((
            &title.provider,
            &title.external_id,
            &title.media_type,
            &work.title,
            work.year,
            &work.synopsis,
            &work.art,
            work.total,
            &work.subtype,
            work.score,
            work.votes,
        ))?;
    Ok(())
}

/// Leva o total do provedor às obras que não têm um, ou têm um menor. Nunca
/// diminui: o provedor pode saber menos do que a pessoa escreveu.
pub fn spread_total(connection: &Connection, title: &Title) -> rusqlite::Result<usize> {
    connection.execute(
        "UPDATE entries SET total = known.total, updated_at = unixepoch()
           FROM (SELECT total FROM title_snapshots
                  WHERE provider = ?1 AND external_id = ?2 AND media_type = ?3) AS known
          WHERE known.total > 0
            AND entries.media_type = ?3
            AND (entries.total IS NULL OR entries.total < known.total)
            AND entries.id IN (SELECT entry_id FROM external_ids
                                WHERE provider = ?1 AND external_id = ?2 AND media_type = ?3)",
        [&title.provider, &title.external_id, &title.media_type],
    )
}
