//! As contas de largura: quantas cartas por fileira, e se os chips cabem.
use gpui_kit::{Pixels, Size, px, size};

/// Como as cartas se dividem na largura que há.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub slot: f32,
    pub card: Size<Pixels>,
    pub gap: f32,
}

impl Grid {
    pub fn new(width: f32, small: bool) -> Self {
        // `--spacing-card-poster*`: altura fixa, largura elástica.
        if small {
            Self::fill(width, (100., 112.5), 12., |_| 150.)
        } else {
            Self::fill(width, (133.33, 150.), 16., |_| 200.)
        }
    }

    /// Os quadrados das pilhas, da largura das cartas.
    pub fn squares(width: f32) -> Self {
        Self::fill(width, (133.33, 150.), 20., |side| side)
    }

    fn fill(width: f32, (min, max): (f32, f32), gap: f32, height: fn(f32) -> f32) -> Self {
        let columns = ((width + gap) / (min + gap)).floor().max(1.);
        let slot = (width - gap * (columns - 1.)) / columns;
        let side = slot.min(max);
        Self {
            columns: columns as usize,
            slot,
            card: size(px(side), px(height(side))),
            gap,
        }
    }
}

/// Os chips ou cabem todos, ou recolhem para o ativo e o resto fica no menu. Que
/// não dependa de qual está ativo é de propósito: ligar um filtro nunca recolhe a
/// fileira.
pub fn chips_fit(widths: impl IntoIterator<Item = f32>, gap: f32, available: f32) -> bool {
    widths.into_iter().map(|width| width + gap).sum::<f32>() - gap <= available
}

#[cfg(test)]
mod tests {
    use super::{Grid, chips_fit};

    #[test]
    fn grid_fills_the_width_and_keeps_the_card_within_its_limits() {
        for width in [300., 700., 976., 1500., 2256.] {
            for small in [false, true] {
                let grid = Grid::new(width, small);
                let columns = grid.columns as f32;
                let used = grid.slot * columns + grid.gap * (columns - 1.);
                assert!((used - width).abs() < 0.01, "{width}");
                let limit = if small { 112.5 } else { 150. };
                assert!(f32::from(grid.card.width) <= limit);
            }
        }
        assert_eq!(Grid::new(976., false).columns, 6);
    }

    #[test]
    fn chips_fit_only_all_together() {
        assert!(chips_fit([50., 50.], 8., 108.));
        assert!(!chips_fit([50., 50.], 8., 107.));
        assert!(chips_fit([], 8., 0.));
    }
}
