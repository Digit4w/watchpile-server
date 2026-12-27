//! Quem está em qual pilha, e em que ordem. A posição é um índice fracionário:
//! mover uma obra escreve numa linha só.

use anyhow::Result;
use rusqlite::Connection;
use serde_json::json;

const STEP: f64 = 1.0;

/// Um lugar entre dois vizinhos, ou `None` quando o `f64` não tem mais espaço
/// entre eles e é preciso renumerar.
pub fn position_between(before: Option<f64>, after: Option<f64>) -> Option<f64> {
    match (before, after) {
        (None, None) => Some(0.0),
        (None, Some(after)) => Some(after - STEP),
        (Some(before), None) => Some(before + STEP),
        (Some(before), Some(after)) => {
            let middle = before + (after - before) / 2.0;
            (middle > before && middle < after).then_some(middle)
        }
    }
}

/// Obra entrou ou saiu, então a pilha mudou.
fn touch(connection: &Connection, pile_id: i64) -> rusqlite::Result<usize> {
    connection.execute(
        "UPDATE piles SET updated_at = unixepoch() WHERE id = ?1",
        [pile_id],
    )
}

/// Põe a obra no fim da pilha. Devolve `false` se ela já estava lá.
pub fn append(connection: &Connection, pile_id: i64, entry_id: i64) -> Result<bool> {
    let already: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM pile_entries WHERE pile_id = ?1 AND entry_id = ?2)",
        [pile_id, entry_id],
        |row| row.get(0),
    )?;
    if already {
        return Ok(false);
    }
    let last: Option<f64> = connection.query_row(
        "SELECT max(position) FROM pile_entries WHERE pile_id = ?1",
        [pile_id],
        |row| row.get(0),
    )?;
    connection.execute(
        "INSERT INTO pile_entries (pile_id, entry_id, position) VALUES (?1, ?2, ?3)",
        (pile_id, entry_id, position_between(last, None)),
    )?;
    touch(connection, pile_id)?;
    Ok(true)
}

/// Tira a obra da pilha. Devolve `false` se ela não estava lá.
pub fn take_out(connection: &Connection, pile_id: i64, entry_id: i64) -> Result<bool> {
    let removed = connection.execute(
        "DELETE FROM pile_entries WHERE pile_id = ?1 AND entry_id = ?2",
        [pile_id, entry_id],
    )?;
    if removed > 0 {
        touch(connection, pile_id)?;
    }
    Ok(removed > 0)
}

/// A obra foi concluída: sai das pilhas que pediram isso.
pub fn drop_from_auto_clearing(connection: &Connection, entry_id: i64) -> Result<()> {
    let piles: Vec<i64> = connection
        .prepare_cached(
            "SELECT piles.id FROM pile_entries JOIN piles ON piles.id = pile_entries.pile_id
              WHERE pile_entries.entry_id = ?1 AND piles.remove_when_completed",
        )?
        .query_map([entry_id], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    for pile_id in piles {
        take_out(connection, pile_id, entry_id)?;
    }
    Ok(())
}

/// Todas estas pilhas existem e são desta pessoa?
pub fn owns_all(connection: &Connection, pile_ids: &[i64], user_id: i64) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT NOT EXISTS (
           SELECT 1 FROM json_each(?1)
            WHERE value NOT IN (SELECT id FROM piles WHERE user_id = ?2))",
        (json!(pile_ids), user_id),
        |row| row.get(0),
    )
}

/// Leva a obra para trás de `after`, ou para o topo. As duas já estão na pilha.
pub fn reorder(
    connection: &Connection,
    pile_id: i64,
    entry_id: i64,
    after: Option<i64>,
) -> Result<()> {
    let mut others: Vec<(i64, f64)> = connection
        .prepare_cached(
            "SELECT entry_id, position FROM pile_entries
              WHERE pile_id = ?1 AND entry_id <> ?2 ORDER BY position, entry_id",
        )?
        .query_map([pile_id, entry_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    // Quantas ficam antes dela.
    let at = after.map_or(0, |after| {
        others
            .iter()
            .position(|(id, _)| *id == after)
            .map_or(0, |index| index + 1)
    });
    let place = |others: &[(i64, f64)]| {
        position_between(
            at.checked_sub(1).map(|index| others[index].1),
            others.get(at).map(|(_, position)| *position),
        )
    };
    let write = "UPDATE pile_entries SET position = ?1 WHERE pile_id = ?2 AND entry_id = ?3";

    let position = match place(&others) {
        Some(position) => position,
        None => {
            for (index, (id, position)) in others.iter_mut().enumerate() {
                *position = index as f64 * STEP;
                connection.execute(write, (*position, pile_id, *id))?;
            }
            place(&others).expect("neighbours are one step apart")
        }
    };
    connection.execute(write, (position, pile_id, entry_id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::position_between;

    #[test]
    fn finds_a_place_at_the_ends_and_in_the_middle() {
        assert_eq!(position_between(None, None), Some(0.0));
        assert_eq!(position_between(Some(4.0), None), Some(5.0));
        assert_eq!(position_between(None, Some(0.0)), Some(-1.0));
        assert_eq!(position_between(Some(-2.0), Some(-1.0)), Some(-1.5));
    }

    #[test]
    fn says_when_there_is_no_room_left() {
        let (mut before, after) = (0.0, 1.0);
        let mut steps = 0;
        while let Some(next) = position_between(Some(before), Some(after)) {
            assert!(next > before && next < after);
            before = next;
            steps += 1;
            assert!(steps < 200, "never ran out");
        }
        assert!(steps > 0);
    }
}
