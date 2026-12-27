//! A grade da Home: doze colunas, e linhas em que a fileira de cartas cabe exata.
use gpui_kit::{Bounds, Pixels, bounds, point, px, size};
use watchpile_server::api::{Kind, Widget};

const COLUMNS: i64 = 12;
const ROW: f32 = 56.;
pub const GAP: f32 = 16.;
const PITCH: f32 = ROW + GAP;
/// O respiro e o cabeçalho de um widget somam uma linha da grade.
pub const INSET: f32 = 16.;
pub const HEADER: f32 = PITCH - INSET * 2. - HEADER_GAP;
pub const HEADER_GAP: f32 = 16.;

/// Onde um widget fica, em colunas e linhas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Place {
    pub fn of(widget: &Widget) -> Self {
        let w = widget.w.clamp(1, COLUMNS);
        Self {
            x: widget.x.clamp(0, COLUMNS - w),
            y: widget.y.max(0),
            w,
            h: snap(widget.h.max(1), widget.r#type),
        }
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// Onde ele fica numa grade desta largura.
    pub fn bounds(&self, width: f32) -> Bounds<Pixels> {
        let column = (width + GAP) / COLUMNS as f32;
        bounds(
            point(px(self.x as f32 * column), px(self.y as f32 * PITCH)),
            size(
                px(self.w as f32 * column - GAP),
                px(self.h as f32 * PITCH - GAP),
            ),
        )
    }
}

/// A altura em que não sobra carta nem linha pela metade.
fn snap(h: i64, kind: Kind) -> i64 {
    // Quantas linhas da grade uma fileira ocupa, e o menor widget.
    let (step, min) = match kind {
        Kind::List | Kind::Stats => (1, 3),
        Kind::Grid | Kind::Scroll => (3, 4),
    };
    if h < min {
        return h;
    }
    if kind == Kind::Scroll {
        return min;
    }
    1 + (h - 1) / step * step
}

/// Cada widget sobe até encostar no de cima, e dois nunca ocupam o mesmo lugar.
pub fn compact(places: &mut [Place]) {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|index| (places[*index].y, places[*index].x));
    let mut settled: Vec<Place> = Vec::with_capacity(places.len());
    for index in order {
        let mut place = places[index];
        place.y = 0;
        while let Some(above) = settled.iter().find(|other| place.overlaps(other)) {
            place.y = above.y + above.h;
        }
        settled.push(place);
        places[index] = place;
    }
}

pub fn height(places: &[Place]) -> Pixels {
    let bottom = places.iter().map(|place| place.y + place.h).max();
    px(bottom.map_or(0., |rows| rows as f32 * PITCH - GAP))
}

#[cfg(test)]
mod tests {
    use super::{HEADER, INSET, PITCH, Place, compact, snap};
    use core::prelude::v1::test;
    use gpui_kit::px;
    use watchpile_server::api::Kind;

    const fn at(x: i64, y: i64, w: i64, h: i64) -> Place {
        Place { x, y, w, h }
    }

    #[test]
    fn a_widget_never_ends_in_half_a_card() {
        let heights = |kind| (1..=8).map(|h| snap(h, kind)).collect::<Vec<_>>();
        assert_eq!(heights(Kind::List), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(heights(Kind::Grid), [1, 2, 3, 4, 4, 4, 7, 7]);
        assert_eq!(heights(Kind::Scroll), [1, 2, 3, 4, 4, 4, 4, 4]);
        // Uma fileira de cartas de 200px cabe no menor widget que a mostra.
        let inside = 4. * PITCH - super::GAP - INSET * 2. - HEADER - super::HEADER_GAP;
        assert_eq!(inside, 200.);
    }

    #[test]
    fn widgets_fall_up_and_never_overlap() {
        // Todos no mesmo lugar, que é onde a API os cria sem posição.
        let mut places = [at(0, 0, 4, 4); 3];
        compact(&mut places);
        assert_eq!(places.map(|place| place.y), [0, 4, 8]);

        // O que já estava certo não se mexe, e o buraco no meio se fecha.
        let mut places = [
            at(0, 0, 6, 4),
            at(6, 0, 6, 7),
            at(0, 9, 6, 3),
            at(0, 20, 12, 4),
        ];
        compact(&mut places);
        assert_eq!(places.map(|place| place.y), [0, 0, 4, 7]);
    }

    #[test]
    fn the_columns_fill_the_width() {
        let left = at(0, 0, 6, 4).bounds(976.);
        let right = at(6, 0, 6, 4).bounds(976.);
        assert_eq!(left.origin.x, px(0.));
        assert_eq!(right.origin.x - left.right(), px(16.));
        assert_eq!(right.right(), px(976.));
        assert_eq!(left.size.height, px(272.));
    }
}
