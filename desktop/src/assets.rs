//! Os ícones: os nossos, e o acervo do kit para o resto.
use gpui_kit::*;
use std::borrow::Cow;

macro_rules! ours {
    ($($name:literal),* $(,)?) => {
        &[$((concat!($name, ".svg"), include_bytes!(concat!("../icons/", $name, ".svg")))),*]
    };
}

const OURS: &[(&str, &[u8])] = ours![
    "anilist",
    "brand",
    "home",
    "library",
    "log-out",
    "pile",
    "pile-add",
    "pile-remove",
    "rating",
    "reorder",
    "resize-left",
    "resize-right",
    "settings",
    "view-compact-grid",
    "view-compact-list",
    "view-grid",
    "view-list",
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match OURS.iter().find(|(name, _)| *name == path) {
            Some((_, bytes)) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit::assets::AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
}

pub fn icon(path: impl Into<SharedString>, size: f32, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}
