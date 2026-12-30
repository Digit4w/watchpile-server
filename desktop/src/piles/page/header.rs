//! O que a pilha é, em cima, e embaixo o recorte das obras dela, que não sai da tela.
use super::super::tile::art;
use super::{ART, EntrySort, PADDING, Panel, PilePage};
use crate::assets::icon;
use crate::copy::{library, pile as copy, pile_list, since};
use crate::library::entry::type_icon;
use crate::library::header::filter_chip;
use crate::prefs::ViewMode;
use crate::shell::room;
use crate::theme::ActivePalette as _;
use crate::widgets::{
    Action, LABELS_MAIN, choose, confirm, menu_axis, menu_back, menu_item, menu_row, menu_section,
    menu_separator, pressable, sort_and_view, view_modes,
};
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// O vão entre a capa da pilha e o que se escreve dela.
const BESIDE: f32 = 24.;
const DESCRIPTION: Pixels = px(14.);
/// Quanto cabe numa linha de leitura confortável.
const READABLE: f32 = 672.;
/// Quantas linhas a descrição fechada mostra.
const FOLDED: usize = 3;

impl PilePage {
    pub fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let pile = &self.pile.pile;
        let width = room(window, cx);
        let beside = width - f32::from(ART) - BESIDE;
        let count = if self.pile.entry_count == 0 {
            copy::NO_TITLES.to_owned()
        } else {
            pile_list::titles(self.pile.entry_count)
        };
        let mark = |text: &'static str| {
            div()
                .px_1p5()
                .py_0p5()
                .rounded(px(6.))
                .border_1()
                .border_color(palette.line)
                .text_size(px(11.))
                .line_height(px(16.))
                .child(text)
        };
        let naming = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .id("pile-title")
                    .role(Role::Heading)
                    .aria_label(pile.name.clone())
                    .text_size(px(30.))
                    .line_height(px(37.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(pile.name.clone())
                    .test_support(),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x_2()
                    .gap_y_1()
                    .text_size(px(14.))
                    .text_color(palette.faint)
                    .child(
                        div()
                            .id("count")
                            .role(Role::Label)
                            .aria_label(count.clone())
                            .child(count)
                            .test_support(),
                    )
                    .child("·")
                    .child(copy::updated(&since(&pile.updated_at)))
                    .when(pile.remove_when_completed, |this| {
                        this.child(mark(copy::REMOVES_COMPLETED))
                    })
                    .when(pile.pinned_at.is_some(), |this| {
                        this.child(mark(copy::PINNED))
                    }),
            );
        div()
            .flex_none()
            .flex()
            .gap(px(BESIDE))
            .pb_6()
            .child(art(
                &self.pile,
                self.covers.read(cx).image(pile.id),
                ART,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_4()
                            .child(naming)
                            .child(self.actions(width >= LABELS_MAIN, cx)),
                    )
                    .children(
                        pile.description
                            .clone()
                            .map(|text| self.description(text, beside, window, cx)),
                    ),
            )
    }

    fn description(
        &self,
        text: String,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let palette = cx.palette();
        let text = SharedString::from(text);
        let width = px(width.min(READABLE));
        // Contado na largura em que ela vai aparecer: "More" sobre um texto que já está
        // inteiro não faria nada.
        let run = window.text_style().to_run(text.len());
        let lines = window
            .text_system()
            .shape_text(text.clone(), DESCRIPTION, &[run], Some(width), None)
            .map_or(0, |lines| {
                lines
                    .iter()
                    .map(|line| line.wrap_boundaries().len() + 1)
                    .sum()
            });
        let (label, unfolded) = if self.unfolded {
            (copy::LESS, true)
        } else {
            (copy::MORE, false)
        };
        div()
            .w(width)
            .flex()
            .flex_col()
            .items_start()
            .gap_0p5()
            .child(
                div()
                    .id("pile-description")
                    .w_full()
                    .text_size(DESCRIPTION)
                    .line_height(px(23.))
                    .text_color(palette.muted)
                    .when(!unfolded, |this| this.line_clamp(FOLDED).text_ellipsis())
                    .child(text)
                    .test_support(),
            )
            .when(lines > FOLDED, |this| {
                this.child(
                    pressable("unfold", label, true, cx)
                        .aria_expanded(unfolded)
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .hover(|style| style.text_color(palette.ink))
                        .child(label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.unfolded = !this.unfolded;
                            cx.notify();
                        })),
                )
            })
    }

    fn actions(&self, labeled: bool, cx: &mut Context<Self>) -> Div {
        let (screen, content) = (cx.entity(), cx.entity());
        let trigger = Button::new("pile-actions")
            .ghost()
            .size(px(36.))
            .p_0()
            .accessibility_label(pile_list::ACTIONS)
            .child(icon("icons/ellipsis.svg", 16., cx.palette().muted));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("add-titles")
                    .primary()
                    .h(px(36.))
                    .accessibility_label(copy::ADD)
                    .icon(Icon::empty().path("icons/plus.svg"))
                    .when(labeled, |this| this.label(copy::ADD))
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            )
            .child(
                Button::new("edit")
                    .outline()
                    .h(px(36.))
                    .accessibility_label(pile_list::EDIT)
                    .icon(Icon::empty().path("icons/pencil.svg"))
                    .when(labeled, |this| this.label(copy::EDIT))
                    .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx))),
            )
            .child(
                Popover::new("pile-actions-panel")
                    .anchor(Anchor::TopRight)
                    .trigger(trigger)
                    .open(self.panel.is_some())
                    .on_open_change(move |open, _, cx| {
                        screen.update(cx, |this, cx| this.show(open.then_some(Panel::Menu), cx));
                    })
                    .w(px(256.))
                    .p_1()
                    .content(move |_, _, cx| content.update(cx, |this, cx| this.panel(cx))),
            )
    }

    fn show(&mut self, panel: Option<Panel>, cx: &mut Context<Self>) {
        self.panel = panel;
        cx.notify();
    }

    fn panel(&self, cx: &mut Context<Self>) -> Div {
        if self.panel == Some(Panel::Confirm) {
            return confirm(
                &pile_list::DELETING,
                self.deleting,
                cx.listener(|this, _, _, cx| this.show(Some(Panel::Menu), cx)),
                cx.listener(|this, _, _, cx| this.delete(cx)),
                cx,
            );
        }
        let (glyph, label) = if self.pile.pile.pinned_at.is_some() {
            ("icons/pin-off.svg", copy::UNPIN)
        } else {
            ("icons/pin.svg", copy::PIN)
        };
        div()
            .child(
                menu_item("pin", glyph, label, Action::Ready, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.pin(cx))),
            )
            .child(menu_separator(cx))
            .child(
                menu_item(
                    "delete-pile",
                    "icons/trash.svg",
                    pile_list::DELETE,
                    Action::Destructive,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show(Some(Panel::Confirm), cx))),
            )
    }

    /// A segunda faixa só existe com um filtro ligado.
    pub fn controls_height(&self) -> Pixels {
        px(if self.media_type.is_some() { 128. } else { 72. })
    }

    pub fn controls(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        div()
            .h(self.controls_height())
            .px(px(PADDING))
            .border_b_1()
            .border_color(palette.line)
            .bg(palette.surface)
            .child(
                div()
                    .h(px(72.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div().flex_1().min_w_0().child(
                            div().max_w(px(448.)).child(
                                Input::new(&self.search)
                                    .id("search")
                                    .aria_label(copy::SEARCH)
                                    .cleanable(true)
                                    .prefix(icon("icons/search.svg", 15., palette.faint)),
                            ),
                        ),
                    )
                    .children(self.reordered(cx))
                    .child(self.menu(cx)),
            )
            .children(self.media_type.as_ref().map(|slug| {
                let shelf = self.shelf.read(cx);
                let info = shelf.vocabulary.info(slug);
                let name = info.map_or(slug.clone(), |info| info.resolved.plural.clone());
                let glyph = icon(type_icon(info), 14., palette.surface);
                let clear = copy::clear_type(&name);
                // O ícone vem antes do nome, e o `×` depois.
                div().h(px(48.)).flex().items_center().child(
                    filter_chip("chip-type", "", true, cx)
                        .aria_label(clear)
                        .child(glyph)
                        .child(name)
                        .child(icon("icons/x.svg", 12., palette.surface))
                        .on_click(cx.listener(|this, _, _, cx| this.set_type(None, cx))),
                )
            }))
    }

    fn menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (screen, content) = (cx.entity(), cx.entity());
        Popover::new("pile-menu-content")
            .anchor(Anchor::TopRight)
            .trigger(sort_and_view(
                "pile-menu",
                copy::sort(self.sort),
                self.view,
                cx,
            ))
            .w(px(256.))
            .p_2()
            .on_open_change(move |_, _, cx| {
                screen.update(cx, |this, cx| this.choose_type(false, cx));
            })
            .content(move |_, _, cx| {
                let popover = cx.entity();
                if content.read(cx).choosing_type {
                    Self::types(&content, &popover, cx).into_any_element()
                } else {
                    Self::root(&content, &popover, cx).into_any_element()
                }
            })
    }

    fn choose_type(&mut self, choosing: bool, cx: &mut Context<Self>) {
        self.choosing_type = choosing;
        cx.notify();
    }

    fn root(screen: &Entity<Self>, popover: &Entity<PopoverState>, cx: &App) -> Div {
        let this = screen.read(cx);
        let media_type = match &this.media_type {
            None => library::ANY_TYPE.to_owned(),
            Some(slug) => {
                let info = this.shelf.read(cx).vocabulary.info(slug);
                info.map_or(slug.clone(), |info| info.resolved.plural.clone())
            }
        };
        let types = screen.clone();
        div()
            .child(
                menu_axis("axis-type", library::MEDIA_TYPE, media_type, cx).on_click(
                    move |_, _, cx| types.update(cx, |this, cx| this.choose_type(true, cx)),
                ),
            )
            .child(menu_separator(cx))
            .child(menu_section(library::SORT_BY, cx))
            .children(EntrySort::ALL.map(|value| {
                let label = copy::sort(value);
                menu_row(label, label, value == this.sort, cx).on_click(choose(
                    screen,
                    popover,
                    move |this, cx| this.set_sort(value, cx),
                ))
            }))
            .child(menu_separator(cx))
            .child(menu_section(library::VIEW_AS, cx))
            .child(view_modes(
                &ViewMode::ALL,
                this.view,
                |value| choose(screen, popover, move |this, cx| this.set_view(value, cx)),
                cx,
            ))
    }

    fn types(
        screen: &Entity<Self>,
        popover: &Entity<PopoverState>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let this = screen.read(cx);
        let current = this.media_type.as_ref();
        let offered = this
            .shelf
            .read(cx)
            .vocabulary
            .offered(this.media_type.as_slice());
        let options = [(None, library::ANY_TYPE.to_owned())].into_iter().chain(
            offered
                .into_iter()
                .map(|info| (Some(info.slug), info.resolved.plural)),
        );
        let root = screen.clone();
        // Tipos não têm teto, e o menu tem.
        div()
            .id("media-types")
            .max_h(px(400.))
            .overflow_y_scroll()
            .child(menu_back(cx).on_click(move |_, _, cx| {
                root.update(cx, |this, cx| this.choose_type(false, cx));
            }))
            .child(menu_section(library::MEDIA_TYPE, cx))
            .children(options.map(|(value, label)| {
                let id = SharedString::from(format!("type-{}", value.as_deref().unwrap_or("any")));
                menu_row(id, label, value.as_ref() == current, cx).on_click(choose(
                    screen,
                    popover,
                    move |this, cx| this.set_type(value.clone(), cx),
                ))
            }))
    }
}
