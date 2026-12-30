//! O ícone de um tipo: o que ele tem agora, e o acervo num painel com busca.
use crate::assets::icon;
use crate::copy::settings::media_types as copy;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::{chip_tint, fine_print, hint, pressable};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::ICONS;

pub struct IconPicker {
    /// Um banco de uma versão mais nova pode trazer um ícone que não está no acervo.
    pub chosen: Option<String>,
    search: Entity<InputState>,
    open: bool,
    _typing: Subscription,
}

impl IconPicker {
    pub fn new(chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(copy::FIND_ICON));
        let typing = cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            chosen,
            search,
            open: false,
            _typing: typing,
        }
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        // Reabrir já recortado não diria por quê.
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            if open {
                search.focus(window, cx);
            }
        });
        cx.notify();
    }

    fn collection(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let term = self.search.read(cx).value().trim().to_lowercase();
        let found: Vec<_> = ICONS
            .into_iter()
            .filter(|name| name.contains(&term))
            .map(|name| {
                let on = self.chosen.as_deref() == Some(name);
                pressable(name, name, true, cx)
                    .aria_toggled(on.into())
                    .size_10()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .tooltip(hint(name))
                    .when(on, |this| this.bg(palette.ink))
                    .when(!on, |this| this.hover(|style| style.bg(palette.raised)))
                    .child(icon(format!("icons/{name}.svg"), 18., chip_tint(on, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.chosen = Some(name.to_owned());
                        this.set_open(false, window, cx);
                    }))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Input::new(&self.search)
                    .id("find-icon")
                    .aria_label(copy::FIND_ICON)
                    .small()
                    .prefix(icon("icons/search.svg", 14., palette.faint)),
            )
            .child(if found.is_empty() {
                fine_print(copy::NO_ICON, cx)
                    .px_1()
                    .py_6()
                    .text_center()
                    .into_any_element()
            } else {
                div()
                    .id("icons")
                    // Corta a sexta fileira ao meio, para se ver que há mais.
                    .max_h(px(230.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .gap_0p5()
                    .children(found)
                    .into_any_element()
            })
            .child(fine_print(copy::ICONS_HINT, cx).px_1())
    }
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (toggle, content) = (cx.entity(), cx.entity());
        let label = if self.chosen.is_some() {
            copy::CHANGE_ICON
        } else {
            copy::PICK_ICON
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .size(px(44.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS_MD)
                    .border_1()
                    .border_color(palette.line)
                    .children(
                        self.chosen
                            .as_ref()
                            .map(|name| icon(format!("icons/{name}.svg"), 20., palette.ink)),
                    ),
            )
            .child(
                Popover::new("icon-menu")
                    .trigger(
                        Button::new("pick-icon")
                            .ghost()
                            .label(label)
                            .selected(self.open),
                    )
                    .open(self.open)
                    .on_open_change(move |open, window, cx| {
                        toggle.update(cx, |this, cx| this.set_open(*open, window, cx));
                    })
                    // Seis colunas.
                    .w(px(268.))
                    .p_2()
                    .content(move |_, _, cx| content.update(cx, |this, cx| this.collection(cx))),
            )
    }
}
