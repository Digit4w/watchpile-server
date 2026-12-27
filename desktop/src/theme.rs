//! As cores vêm do `tokens.css`, lido na compilação. Ele é cópia do client web,
//! como o de lá é cópia do `design/`: mudou num, copia nos outros.
use gpui_kit::base::animation::cubic_bezier;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use std::time::Duration;

const TOKENS: &str = include_str!("../tokens.css");

#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: Hsla,
    pub card: Hsla,
    pub raised: Hsla,
    pub line: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub danger: Hsla,
    /// O texto sobre `danger`.
    pub danger_ink: Hsla,
    pub warning: Hsla,
    pub success: Hsla,
    pub accent: Hsla,
    pub glass: Hsla,
}

impl Global for Palette {}

pub trait ActivePalette {
    fn palette(&self) -> Palette;
}

impl ActivePalette for App {
    fn palette(&self) -> Palette {
        *self.global::<Palette>()
    }
}

/// `--radius-*`.
pub const RADIUS_SM: Pixels = px(10.);
pub const RADIUS_MD: Pixels = px(12.);
pub const RADIUS_LG: Pixels = px(16.);

/// `--motion-chrome`.
pub const CHROME: Duration = Duration::from_millis(220);

/// `--ease-chrome`.
pub fn chrome_ease() -> impl Fn(f32) -> f32 {
    cubic_bezier(0.2, 0., 0., 1.)
}

pub fn chrome_motion() -> Animation {
    Animation::new(CHROME).with_easing(chrome_ease())
}

/// `--opacity-disabled`.
pub const DISABLED: f32 = 0.7;

fn token(name: &str) -> Hsla {
    let start = format!("--color-{name}: oklch(");
    let value = TOKENS
        .split_once(&start)
        .and_then(|(_, rest)| rest.split_once(')'))
        .unwrap_or_else(|| panic!("Token --color-{name} is missing from tokens.css"))
        .0;
    let (color, alpha) = value.split_once('/').unwrap_or((value, "100%"));
    let [lightness, chroma, hue] = color
        .split_whitespace()
        .map(|part| part.parse::<f32>().expect("numeric oklch"))
        .collect::<Vec<_>>()[..]
    else {
        panic!("Token --color-{name} is not oklch(L C H)")
    };
    let alpha = alpha.trim().trim_end_matches('%').parse::<f32>().unwrap() / 100.;
    oklch(lightness, chroma, hue, alpha)
}

/// OKLCH → sRGB, pelas matrizes publicadas do Oklab.
fn oklch(lightness: f32, chroma: f32, hue: f32, alpha: f32) -> Hsla {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let encode = |linear: f32| {
        let linear = linear.clamp(0., 1.);
        if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1. / 2.4) - 0.055
        }
    };
    Rgba {
        r: encode(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        g: encode(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
        b: encode(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
        a: alpha,
    }
    .into()
}

pub fn init(cx: &mut App) {
    let palette = Palette {
        surface: token("surface"),
        card: token("card"),
        raised: token("raised"),
        line: token("line"),
        ink: token("ink"),
        muted: token("muted"),
        faint: token("faint"),
        danger: token("danger"),
        danger_ink: token("danger-ink"),
        warning: token("warning"),
        success: token("success"),
        accent: token("accent"),
        glass: token("glass"),
    };
    cx.set_global(palette);

    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    let mut tokens = theme.semantic_tokens();
    let colors = &mut tokens.colors;
    colors.background = palette.surface;
    colors.foreground = palette.ink;
    colors.surface = palette.card;
    colors.surface_foreground = palette.ink;
    colors.primary = palette.ink;
    colors.primary_foreground = palette.surface;
    colors.secondary = palette.raised;
    colors.secondary_foreground = palette.ink;
    colors.muted = palette.raised;
    colors.muted_foreground = palette.faint;
    colors.accent = palette.raised;
    colors.accent_foreground = palette.ink;
    colors.border = palette.line;
    colors.input = palette.line;
    colors.ring = palette.ink;
    tokens.radius.md = RADIUS_MD;
    // A barra de título é a do sistema, fora da janela.
    theme.sheet.margin_top = px(0.);
    theme.apply_semantic_tokens(&tokens);
}

#[cfg(test)]
mod tests {
    use super::{oklch, token};
    use gpui_kit::Rgba;

    #[test]
    fn converts_known_oklch_values() {
        let white: Rgba = oklch(1., 0., 0., 1.).into();
        assert!((white.r - 1.).abs() < 0.002 && (white.b - 1.).abs() < 0.002);
        // oklch(62.8% 0.2577 29.23) é o vermelho puro do sRGB.
        let red: Rgba = oklch(0.628, 0.2577, 29.23, 1.).into();
        assert!((red.r - 1.).abs() < 0.01 && red.g < 0.03 && red.b < 0.03);
    }

    #[test]
    fn reads_every_token_with_its_alpha() {
        for name in [
            "surface", "card", "raised", "line", "ink", "muted", "faint", "danger", "accent",
        ] {
            assert_eq!(token(name).a, 1., "{name}");
        }
        assert!((token("glass").a - 0.7).abs() < 0.001);
    }
}
