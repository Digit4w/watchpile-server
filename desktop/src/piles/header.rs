//! O cabeçalho: quantas pilhas há, a busca, a ordem e o modo, e criar uma. Não há
//! filtro, porque pilha não tem tipo nem status.
use super::{PADDING, Piles};
use crate::copy::{library, nav, pile_list as copy, piles};
use crate::prefs::ViewMode;
use crate::theme::ActivePalette as _;
use crate::widgets::{
    LABELS_MAIN, alert, menu_row, menu_section, menu_separator, sort_and_view, top, view_modes,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::component::{Disableable as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use watchpile_server::api::PileSort;

const SORTS: [PileSort; 4] = [
    PileSort::Updated,
    PileSort::Added,
    PileSort::Name,
    PileSort::Size,
];

/// O nome da pilha nova, no painel que o pede.
pub struct Naming {
    pub name: Entity<InputState>,
    /// O botão de onde o painel saiu: há um no cabeçalho, e outro na tela vazia.
    from: Option<&'static str>,
    busy: bool,
    failed: bool,
}

impl Naming {
    pub fn new(window: &mut Window, cx: &mut Context<Piles>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(copy::NAME_PLACEHOLDER));
        Self {
            name,
            from: None,
            busy: false,
            failed: false,
        }
    }

    fn typed(&self, cx: &App) -> Option<String> {
        let name = self.name.read(cx).value().trim().to_owned();
        (!self.busy && !name.is_empty()).then_some(name)
    }
}

/// Escolher fecha o menu.
fn choose(
    (screen, popover): (&Entity<Piles>, &Entity<PopoverState>),
    apply: impl Fn(&mut Piles, &mut Context<Piles>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (screen, popover) = (screen.clone(), popover.clone());
    move |_, window, cx| {
        popover.update(cx, |popover, cx| popover.dismiss(window, cx));
        screen.update(cx, |this, cx| apply(this, cx));
    }
}

impl Piles {
    pub fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.naming.typed(cx) else {
            return;
        };
        self.naming.busy = true;
        self.naming.failed = false;
        let client = self.client.clone();
        let creating = cx.background_spawn(async move { client.create_pile(&name) });
        cx.spawn_in(window, async move |this, cx| {
            let created = creating.await;
            this.update_in(cx, |this, window, cx| {
                this.naming.busy = false;
                if created.is_ok() {
                    this.ask_name(None, window, cx);
                    this.reload(Duration::ZERO, cx);
                } else {
                    this.naming.failed = true;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Abre o painel do nome sob este botão, ou o fecha.
    fn ask_name(
        &mut self,
        from: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.naming.from = from;
        self.naming.failed = false;
        let name = self.naming.name.clone();
        if from.is_some() {
            // O painel pega o foco ao abrir.
            window.defer(cx, move |window, cx| {
                name.update(cx, |name, cx| name.focus(window, cx));
            });
        } else {
            name.update(cx, |name, cx| name.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn new_pile(
        &self,
        id: &'static str,
        labeled: bool,
        anchor: Anchor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (screen, content) = (cx.entity(), cx.entity());
        Popover::new((id, 0usize))
            .anchor(anchor)
            .trigger(
                Button::new(id)
                    .primary()
                    .flex_none()
                    .accessibility_label(piles::NEW)
                    .icon(Icon::empty().path("icons/plus.svg"))
                    .when(labeled, |this| this.label(piles::NEW)),
            )
            .open(self.naming.from == Some(id))
            .on_open_change(move |open, window, cx| {
                screen.update(cx, |this, cx| this.ask_name(open.then_some(id), window, cx));
            })
            .w(px(288.))
            .p_4()
            .content(move |_, _, cx| content.update(cx, |this, cx| this.name_panel(cx)))
    }

    fn name_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let line =
            |text: &'static str, color| div().text_size(px(12.)).text_color(color).child(text);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(line(copy::NAME, palette.muted))
                    .child(
                        Input::new(&self.naming.name)
                            .id("pile-name")
                            .aria_label(copy::NAME),
                    ),
            )
            .child(line(copy::NAME_HINT, palette.faint))
            .when(self.naming.failed, |this| {
                this.child(alert("pile-error", piles::CREATE_FAILED, cx))
            })
            .child(
                Button::new("create-pile")
                    .primary()
                    .w_full()
                    .label(copy::CREATE)
                    .disabled(self.naming.typed(cx).is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
            )
    }

    pub fn header(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let count = self.total.map(|total| {
            if self.term(cx).is_empty() {
                copy::count(total)
            } else {
                copy::count_filtered(self.len(), total)
            }
        });
        div()
            .flex_none()
            .px(px(PADDING))
            .border_b_1()
            .border_color(palette.line)
            .child(
                top(nav::PILES, count, &self.search, copy::SEARCH, cx)
                    .child(self.menu(cx))
                    .child(self.new_pile("new-pile", width >= LABELS_MAIN, Anchor::TopRight, cx)),
            )
    }

    fn menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let screen = cx.entity();
        Popover::new("piles-menu-content")
            .anchor(Anchor::TopRight)
            .trigger(sort_and_view(
                "piles-menu",
                copy::sort(self.sort),
                self.view,
                cx,
            ))
            .w(px(256.))
            .p_2()
            .content(move |_, _, cx| {
                let popover = cx.entity();
                let (sort, view) = {
                    let this = screen.read(cx);
                    (this.sort, this.view)
                };
                let menu = (&screen, &popover);
                div()
                    .child(menu_section(library::SORT_BY, cx))
                    .children(SORTS.map(|value| {
                        let label = copy::sort(value);
                        menu_row(label, label, value == sort, cx)
                            .on_click(choose(menu, move |this, cx| this.set_sort(value, cx)))
                    }))
                    .child(menu_separator(cx))
                    .child(menu_section(library::VIEW_AS, cx))
                    .child(view_modes(
                        &ViewMode::PILES,
                        view,
                        |value| choose(menu, move |this, cx| this.set_view(value, cx)),
                        cx,
                    ))
            })
    }
}
