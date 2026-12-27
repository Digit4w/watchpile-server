//! A grade da Home: doze colunas, e linhas em que a fileira de cartas cabe exata.
use gpui_kit::base::motion::Interpolate;
use gpui_kit::{Bounds, Pixels, bounds, point, px, size};
use watchpile_server::api::{Kind, Widget};

pub const COLUMNS: i64 = 12;
const ROW: f32 = 56.;
pub const GAP: f32 = 16.;
pub const PITCH: f32 = ROW + GAP;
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

    pub const fn right(&self) -> i64 {
        self.x + self.w
    }

    pub const fn bottom(&self) -> i64 {
        self.y + self.h
    }

    /// Se os dois dividem alguma altura da grade.
    pub const fn beside(&self, other: &Self) -> bool {
        self.y < other.bottom() && other.y < self.bottom()
    }

    const fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right() && other.x < self.right() && self.beside(other)
    }

    pub const fn frame(&self) -> Frame {
        Frame {
            x: self.x as f32,
            y: self.y as f32,
            w: self.w as f32,
            h: self.h as f32,
        }
    }
}

/// Um lugar a caminho de outro, ou preso ao ponteiro: colunas e linhas quebradas. Em
/// pixels, mudar o tamanho da janela viraria movimento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Interpolate for Frame {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        let between = |from: f32, to: f32| from + (to - from) * progress;
        Self {
            x: between(self.x, target.x),
            y: between(self.y, target.y),
            w: between(self.w, target.w),
            h: between(self.h, target.h),
        }
    }
}

/// A coluna com o vão que a separa da próxima.
pub fn column(width: f32) -> f32 {
    (width + GAP) / COLUMNS as f32
}

impl Frame {
    /// Onde ele fica numa grade desta largura.
    pub fn bounds(&self, width: f32) -> Bounds<Pixels> {
        let column = column(width);
        bounds(
            point(px(self.x * column), px(self.y * PITCH)),
            size(px(self.w * column - GAP), px(self.h * PITCH - GAP)),
        )
    }
}

/// Quantas linhas da grade uma fileira ocupa, e o menor widget que mostra uma.
const fn metrics(kind: Kind) -> (i64, i64) {
    match kind {
        Kind::List | Kind::Stats => (1, 3),
        Kind::Grid | Kind::Scroll => (3, 4),
    }
}

pub const fn shortest(kind: Kind) -> i64 {
    metrics(kind).1
}

/// A altura em que não sobra carta nem linha pela metade.
pub fn snap(h: i64, kind: Kind) -> i64 {
    let (step, min) = metrics(kind);
    if h < min {
        return h;
    }
    if kind == Kind::Scroll {
        return min;
    }
    1 + (h - 1) / step * step
}

/// Cada widget sobe até encostar no de cima, sem pular por cima dele para um buraco, e
/// dois nunca ocupam o mesmo lugar.
pub fn compact(places: &mut [Place]) {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|index| (places[*index].y, places[*index].x));
    let mut settled: Vec<Place> = Vec::with_capacity(places.len());
    for index in order {
        let mut place = places[index];
        let bottom = settled.iter().map(Place::bottom).max();
        place.y = place.y.min(bottom.unwrap_or(0));
        while place.y > 0 && !settled.iter().any(|other| place.overlaps(other)) {
            place.y -= 1;
        }
        while let Some(above) = settled.iter().find(|other| place.overlaps(other)) {
            place.y = above.bottom();
        }
        settled.push(place);
        places[index] = place;
    }
}

pub fn height(places: &[Place]) -> Pixels {
    let bottom = places.iter().map(Place::bottom).max();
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

        // O buraco ao lado do primeiro fica: o último está abaixo do segundo.
        let mut places = [at(0, 0, 6, 4), at(0, 4, 12, 4), at(6, 8, 6, 4)];
        compact(&mut places);
        assert_eq!(places.map(|place| place.y), [0, 4, 8]);
    }

    #[test]
    fn the_columns_fill_the_width() {
        let left = at(0, 0, 6, 4).frame().bounds(976.);
        let right = at(6, 0, 6, 4).frame().bounds(976.);
        assert_eq!(left.origin.x, px(0.));
        assert_eq!(right.origin.x - left.right(), px(16.));
        assert_eq!(right.right(), px(976.));
        assert_eq!(left.size.height, px(272.));
    }
}
