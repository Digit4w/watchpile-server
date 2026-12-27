//! Uma lista dentro de uma página que rola inteira. Só o que aparece dela se desenha.
use gpui_kit::*;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// O pedaço da página que está na janela.
pub fn on_screen(scroll: &ScrollHandle, window: &Window) -> Range<Pixels> {
    let start = -scroll.offset().y;
    start..start + window.viewport_size().height
}

/// As linhas que aparecem, de uma lista que começa a esta altura da página.
pub fn visible(top: Pixels, view: Range<Pixels>, row: Pixels, count: usize) -> Range<usize> {
    let row = f32::from(row);
    let above = (f32::from(view.start - top) / row).floor().max(0.) as usize;
    let below = (f32::from(view.end - top) / row).ceil().max(0.) as usize;
    above.min(count)..below.min(count)
}

/// Guarda a que altura da página uma peça começa. Vai dentro dela, e `view` é quem se
/// redesenha quando a altura muda.
pub fn measure(
    top: &Rc<Cell<Pixels>>,
    scroll: &ScrollHandle,
    view: EntityId,
) -> impl IntoElement + use<> {
    let (top, scroll) = (top.clone(), scroll.clone());
    canvas(
        move |bounds, window, _| {
            let now = bounds.top() - scroll.bounds().top() - scroll.offset().y;
            if (top.replace(now) - now).abs() > px(1.) {
                window.on_next_frame(move |_, cx| cx.notify(view));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::visible;
    use core::prelude::v1::test;
    use gpui_kit::px;

    #[test]
    fn draws_only_the_rows_on_screen() {
        let shown = |top, start| visible(px(top), px(start)..px(start + 800.), px(100.), 1000);
        assert_eq!(shown(600., 0.), 0..2);
        assert_eq!(shown(600., 1050.), 4..13);
        // A lista ainda não chegou à tela, ou já passou.
        assert_eq!(shown(2000., 0.), 0..0);
        assert_eq!(shown(0., 200_000.), 1000..1000);
    }
}
