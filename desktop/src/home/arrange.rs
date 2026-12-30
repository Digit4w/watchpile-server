//! O que um arrasto faz com a grade. Uma linha são os widgets de mesmo `y`, e ela se
//! divide entre quem está nela.
use super::layout::{COLUMNS, Place, compact, shortest, snap};
use std::ops::Range;
use watchpile_server::api::Kind;

pub const NARROWEST: i64 = 2;

/// A borda que o ponteiro puxa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
}

/// A grade com o widget levado até ali, ou como estava, se ele não cabe na linha.
pub fn dragged(places: &[Place], moving: usize, x: i64, y: i64) -> Vec<Place> {
    let held = Place {
        x,
        y,
        ..places[moving]
    };
    let mut next = put_in_row(places, moving, &held).unwrap_or_else(|| places.to_vec());
    compact(&mut next);
    next
}

/// A grade com o widget neste tamanho, contado a partir da borda que ficou parada.
pub fn resized(
    places: &[Place],
    moving: usize,
    kind: Kind,
    side: Side,
    w: i64,
    h: i64,
) -> Vec<Place> {
    let from = places[moving];
    let h = snap(h.max(shortest(kind)), kind);
    let w = w.clamp(NARROWEST, widest(places, moving, side, h));
    let x = match side {
        Side::Right => from.x,
        Side::Left => from.right() - w,
    };
    let mut next = places.to_vec();
    next[moving] = Place { x, w, h, ..from };
    push_mates(&mut next, moving, &from);
    compact(&mut next);
    next
}

/// Até que largura ele cresce: quem está na linha se empurra, e quem vem de cima é parede.
pub fn widest(places: &[Place], moving: usize, side: Side, h: i64) -> i64 {
    let from = places[moving];
    let grown = Place { h, ..from };
    let beside = others(places, moving).filter(|other| other.beside(&grown));
    let mut wall = match side {
        Side::Right => COLUMNS,
        Side::Left => 0,
    };
    let mut pushed = 0;
    for other in beside {
        let ahead = match side {
            Side::Right => other.x >= from.x,
            Side::Left => other.right() <= from.right(),
        };
        if !ahead {
            continue;
        }
        if other.y == from.y {
            pushed += other.w;
        } else if other.y < from.y {
            wall = match side {
                Side::Right => wall.min(other.x),
                Side::Left => wall.max(other.right()),
            };
        }
    }
    let room = match side {
        Side::Right => wall - from.x,
        Side::Left => from.right() - wall,
    };
    (room - pushed).max(NARROWEST)
}

fn others(places: &[Place], moving: usize) -> impl Iterator<Item = &Place> {
    places
        .iter()
        .enumerate()
        .filter_map(move |(index, place)| (index != moving).then_some(place))
}

/// Anda os vizinhos que ele alcançou, na ordem e sem mudar o tamanho de nenhum.
fn push_mates(places: &mut [Place], moving: usize, from: &Place) {
    let resized = places[moving];
    let mut mates: Vec<usize> = (0..places.len())
        .filter(|index| *index != moving && places[*index].y == from.y)
        .collect();
    mates.sort_by_key(|index| places[*index].x);
    let mut edge = resized.right();
    for &index in &mates {
        let mate = &mut places[index];
        if mate.x >= from.right() {
            mate.x = mate.x.max(edge);
            edge = mate.right();
        }
    }
    let mut edge = resized.x;
    for &index in mates.iter().rev() {
        let mate = &mut places[index];
        if mate.right() <= from.x {
            mate.x = mate.x.min(edge - mate.w);
            edge = mate.x;
        }
    }
}

/// A linha que alcança o widget na mão, medida pelo mais baixo dela. Duas podem alcançar
/// a mesma altura em colunas diferentes, e vale a que está debaixo dele.
fn row_at(held: &Place, places: &[Place], moving: usize) -> i64 {
    let center = held.x * 2 + held.w;
    let rows = others(places, moving).filter(|row| {
        let mates = others(places, moving).filter(|other| other.y == row.y);
        let shortest = mates.map(|mate| mate.h).min().unwrap_or(0);
        (row.y..row.y + shortest).contains(&held.y)
    });
    let under = |row: &Place| (row.x * 2..row.right() * 2).contains(&center);
    let row = rows.min_by_key(|row| (!under(row), row.y));
    row.map_or(held.y, |row| row.y)
}

/// As colunas que ninguém ocupa.
fn gaps<'a>(taken: impl Iterator<Item = &'a Place>) -> Vec<Range<i64>> {
    let mut taken: Vec<_> = taken.collect();
    taken.sort_by_key(|place| place.x);
    let mut gaps = Vec::new();
    let mut free = 0;
    for place in taken {
        if place.x > free {
            gaps.push(free..place.x);
        }
        free = free.max(place.right());
    }
    if free < COLUMNS {
        gaps.push(free..COLUMNS);
    }
    gaps
}

/// O espaço que mais cobre as colunas do widget.
fn under(gaps: Vec<Range<i64>>, held: &Place) -> Option<Range<i64>> {
    let covered = |gap: &Range<i64>| gap.end.min(held.right()) - gap.start.max(held.x);
    let mut best: Option<Range<i64>> = None;
    for gap in gaps {
        if covered(&gap) > best.as_ref().map_or(0, covered) {
            best = Some(gap);
        }
    }
    best
}

const fn length(gap: &Range<i64>) -> i64 {
    gap.end - gap.start
}

fn put_in_row(places: &[Place], moving: usize, held: &Place) -> Option<Vec<Place>> {
    let origin = places[moving];
    let y = row_at(held, places, moving);
    let mut mates: Vec<usize> = (0..places.len())
        .filter(|index| *index != moving && places[*index].y == y)
        .collect();
    mates.sort_by_key(|index| places[*index].x);
    let tallest = mates.iter().map(|index| places[*index].h).max();
    let band = Place {
        y,
        h: tallest.unwrap_or(0).max(origin.h),
        ..*held
    };
    let beside = || others(places, moving).filter(|other| other.beside(&band));
    // Quem atravessa a linha sem ser dela reparte as colunas.
    let spans = gaps(beside().filter(|other| other.y != y));
    let span = match (mates.first(), mates.last()) {
        (Some(first), Some(last)) => {
            let (left, right) = (places[*first].x, places[*last].right());
            let holds = |span: &&Range<i64>| span.start <= left && right <= span.end;
            spans.iter().find(holds).or(spans.first()).cloned()
        }
        _ => under(spans, held),
    }?;
    if length(&span) < NARROWEST {
        return None;
    }

    let mut next = places.to_vec();
    let alone = |gap: Range<i64>| Place {
        x: gap.start,
        y,
        w: length(&gap),
        h: origin.h,
    };
    if mates.is_empty() {
        next[moving] = alone(span);
        return Some(next);
    }
    if origin.y != y {
        let mut free = gaps(beside());
        free.retain(|gap| length(gap) >= NARROWEST);
        if let Some(gap) = under(free, held) {
            next[moving] = alone(gap);
            return Some(next);
        }
    }
    // O centro do widget decide entre quais ele entra.
    let before = |index: &usize| {
        let mate = places[*index];
        held.x * 2 + held.w < mate.x * 2 + mate.w
    };
    let at = mates.iter().position(before).unwrap_or(mates.len());
    mates.insert(at, moving);
    let count = mates.len() as i64;
    let (share, rest) = (length(&span) / count, length(&span) % count);
    if origin.y != y && share < NARROWEST {
        return None;
    }
    let mut x = span.start;
    for (order, index) in mates.into_iter().enumerate() {
        // Trocar de ordem não muda o tamanho de ninguém; entrar na linha a divide.
        let w = if origin.y == y {
            places[index].w
        } else {
            share + i64::from((order as i64) < rest)
        };
        next[index] = Place {
            x,
            y,
            w,
            ..places[index]
        };
        x += w;
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::{Side, dragged, put_in_row, resized, row_at, widest};
    use crate::home::layout::Place;
    use core::prelude::v1::test;
    use watchpile_server::api::Kind;

    const fn at(x: i64, y: i64, w: i64, h: i64) -> Place {
        Place { x, y, w, h }
    }

    /// Leva o primeiro da lista até ali.
    fn put(places: &[Place], x: i64, y: i64) -> Option<Vec<Place>> {
        put_in_row(places, 0, &Place { x, y, ..places[0] })
    }

    fn columns(places: Option<Vec<Place>>) -> Vec<(i64, i64)> {
        let places = places.unwrap();
        places.iter().map(|place| (place.x, place.w)).collect()
    }

    #[test]
    fn a_row_reaches_as_far_as_its_shortest_widget() {
        let places = [at(0, 9, 4, 3), at(0, 0, 2, 5), at(6, 0, 4, 3)];
        let rows = [0, 1, 2, 3, 4, 20].map(|y| row_at(&at(0, y, 4, 3), &places, 0));
        assert_eq!(rows, [0, 0, 0, 3, 4, 20]);
        assert_eq!(row_at(&at(0, 7, 4, 3), &places[..1], 0), 7);
    }

    #[test]
    fn the_row_under_the_widget_wins() {
        let places = [at(0, 20, 6, 4), at(8, 4, 4, 7), at(0, 5, 8, 7)];
        assert_eq!(row_at(&at(1, 6, 6, 4), &places, 0), 5);
        assert_eq!(row_at(&at(6, 6, 6, 4), &places, 0), 4);
        // E ele divide só as colunas de quem está ali.
        assert_eq!(columns(put(&places, 0, 6)), [(0, 4), (8, 4), (4, 4)]);
    }

    #[test]
    fn an_empty_row_is_filled() {
        let places = [at(3, 9, 5, 3), at(0, 0, 6, 3)];
        assert_eq!(put(&places, 3, 9).unwrap()[0], at(0, 9, 12, 3));
    }

    #[test]
    fn a_gap_is_filled_without_touching_the_others() {
        let row = [at(0, 9, 6, 3), at(6, 0, 4, 3), at(10, 0, 2, 5)];
        for y in 0..3 {
            let next = put(&row, 0, y).unwrap();
            assert_eq!(next, [at(0, 0, 6, 3), row[1], row[2]]);
        }
        // Ao lado do vizinho alto sobra menos, e depois dele sobra a linha.
        assert_eq!(put(&row, 0, 3).unwrap()[0], at(0, 3, 10, 3));
        assert_eq!(put(&row, 0, 4).unwrap()[0], at(0, 4, 10, 3));
        assert_eq!(put(&row, 0, 5).unwrap()[0], at(0, 5, 12, 3));
    }

    #[test]
    fn a_full_row_is_shared() {
        let full = [at(0, 9, 5, 3), at(0, 0, 12, 4)];
        assert_eq!(columns(put(&full, 8, 1)), [(6, 6), (0, 6)]);
        assert_eq!(columns(put(&full, 0, 1)), [(0, 6), (6, 6)]);
        // O vão existe, mas não debaixo do ponteiro.
        let away = [at(0, 9, 4, 3), at(4, 0, 8, 3)];
        assert_eq!(columns(put(&away, 8, 1)), [(6, 6), (0, 6)]);
        // Cinco dividem doze colunas.
        let four = [0, 3, 6, 9].map(|x| at(x, 0, 3, 3));
        let five = [&[at(0, 9, 4, 3)][..], &four[..]].concat();
        let shared = columns(put(&five, 0, 0));
        assert_eq!(shared, [(3, 3), (0, 3), (6, 2), (8, 2), (10, 2)]);
        // E sete não.
        let six: Vec<_> = (0..6).map(|index| at(index * 2, 0, 2, 3)).collect();
        let seven = [&[at(0, 9, 4, 3)][..], &six[..]].concat();
        assert_eq!(put(&seven, 4, 1), None);
        assert_eq!(dragged(&seven, 0, 4, 1)[1..], six);
    }

    #[test]
    fn a_row_is_reordered_by_the_center_and_keeps_its_widths() {
        let row = [at(0, 0, 6, 3), at(6, 0, 4, 3), at(10, 0, 2, 3)];
        assert_eq!(columns(put(&row, 11, 0)), [(6, 6), (0, 4), (4, 2)]);
        assert_eq!(columns(put(&row, 5, 0)), [(4, 6), (0, 4), (10, 2)]);
        assert_eq!(put(&row, 0, 0).unwrap(), row);
    }

    #[test]
    fn a_widget_dragged_down_lets_the_others_up() {
        let places = [at(0, 0, 12, 4), at(0, 4, 12, 3)];
        let next = dragged(&places, 0, 0, 20);
        assert_eq!(next, [at(0, 3, 12, 4), at(0, 0, 12, 3)]);
    }

    fn grow(places: &[Place], side: Side, w: i64, h: i64) -> Vec<Place> {
        resized(places, 0, Kind::List, side, w, h)
    }

    #[test]
    fn growing_pushes_the_row_until_it_is_full() {
        let row = [at(0, 0, 6, 3), at(6, 0, 4, 3)];
        assert_eq!(
            grow(&row, Side::Right, 12, 3),
            [at(0, 0, 8, 3), at(8, 0, 4, 3)]
        );
        // Encolher devolve o vizinho ao lugar.
        assert_eq!(
            grow(&row, Side::Right, 4, 3),
            [at(0, 0, 4, 3), at(6, 0, 4, 3)]
        );
        let full = [at(0, 0, 6, 3), at(6, 0, 4, 3), at(10, 0, 2, 3)];
        assert_eq!(grow(&full, Side::Right, 12, 8)[0], at(0, 0, 6, 8));

        let left = [at(6, 0, 6, 3), at(2, 0, 4, 3)];
        assert_eq!(
            grow(&left, Side::Left, 99, 3),
            [at(4, 0, 8, 3), at(0, 0, 4, 3)]
        );
        // Quem está do outro lado não se mexe.
        let middle = [at(3, 0, 4, 3), at(0, 0, 3, 3), at(9, 0, 3, 3)];
        assert_eq!(grow(&middle, Side::Right, 6, 3)[1..], middle[1..]);
    }

    #[test]
    fn a_widget_from_above_is_a_wall_and_one_below_gives_way() {
        let above = [at(0, 2, 6, 3), at(8, 0, 4, 5)];
        assert_eq!(widest(&above, 0, Side::Right, 3), 8);
        let above = [at(6, 2, 6, 3), at(0, 0, 3, 5)];
        assert_eq!(widest(&above, 0, Side::Left, 3), 9);
        let below = [at(0, 0, 6, 3), at(0, 3, 12, 3)];
        assert_eq!(
            grow(&below, Side::Right, 12, 9),
            [at(0, 0, 12, 9), at(0, 9, 12, 3)]
        );
    }

    #[test]
    fn a_widget_has_a_smallest_size_and_whole_rows() {
        let alone = [at(0, 0, 6, 4)];
        let size = |kind, w, h| {
            let next = resized(&alone, 0, kind, Side::Right, w, h)[0];
            (next.w, next.h)
        };
        assert_eq!(size(Kind::List, 0, -3), (2, 3));
        assert_eq!(size(Kind::Grid, 1, 1), (2, 4));
        assert_eq!(size(Kind::Grid, 20, 8), (12, 7));
        assert_eq!(size(Kind::Scroll, 6, 9), (6, 4));
    }
}
