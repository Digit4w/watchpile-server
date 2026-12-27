//! Os ícones: os nossos, e o acervo do kit para o resto.
use gpui_kit::*;
use std::borrow::Cow;

const OURS: [(&str, &[u8]); 3] = [
    ("brand.svg", include_bytes!("../icons/brand.svg")),
    ("library.svg", include_bytes!("../icons/library.svg")),
    ("log-out.svg", include_bytes!("../icons/log-out.svg")),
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

pub fn icon(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}
