//! As duas faixas do cabeçalho: o conjunto em cima, o recorte embaixo. E o menu
//! que guarda tudo o que não cabe à vista.
use super::entry::{STATUSES, type_icon};
use super::fit::chips_fit;
use super::{Library, PADDING};
use crate::assets::icon;
use crate::copy::{entry, library as copy, nav};
use crate::prefs::ViewMode;
use crate::theme::ActivePalette as _;
use crate::widgets::{
    Pressable, chip, chip_tint, hint, menu_row, menu_section, menu_separator, pressable,
};
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{MediaType, Sort};

const GAP: f32 = 8.;
const CHIP_TEXT: Pixels = px(14.);
/// Respiro e borda de um chip, e o que um ícone acrescenta a ele.
const CHIP_FRAME: f32 = 26.;
const CHIP_ICON: f32 = 14. + 6.;
/// A largura do conteúdo a partir da qual o botão de acrescentar diz o que faz.
const LABELS_ADD: f32 = 600.;

const SORTS: [Sort; 4] = [Sort::Updated, Sort::Added, Sort::Title, Sort::Rating];

/// A lista que o menu mostra no lugar da raiz.
#[derive(Clone, Copy, PartialEq)]
pub enum Axis {
    Status,
    MediaType,
}

impl Library {
    pub fn header(
        &self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = cx.palette();
        let count = self.total.map(|total| match &self.entries {
            Some(entries) if self.filters.any() => copy::count_filtered(entries.len(), total),
            _ => copy::count(total),
        });
        div()
            .flex_none()
            .px(px(PADDING))
            .border_b_1()
            .border_color(palette.line)
            .child(
                div()
                    .h(px(72.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(nav::LIBRARY),
                    )
                    .child(
                        div()
                            .id("count")
                            .flex_none()
                            .text_size(px(14.))
                            .text_color(palette.faint)
                            .when_some(count, |this, count| {
                                this.role(Role::Label)
                                    .aria_label(count.clone())
                                    .child(count)
                            })
                            .test_support(),
                    )
                    .child(div().flex_1())
                    .child(
                        // Na janela estreita quem cede espaço é a busca.
                        div().w(px(224.)).min_w(px(120.)).child(
                            Input::new(&self.search)
                                .id("search")
                                .aria_label(copy::SEARCH)
                                .cleanable(true)
                                .prefix(icon("icons/search.svg", 15., palette.faint)),
                        ),
                    )
                    .child(self.menu(cx))
                    .child(
                        // Sem o rótulo, ele cabe na menor janela.
                        Button::new("add-entry")
                            .primary()
                            .flex_none()
                            .accessibility_label(copy::ADD)
                            .icon(Icon::empty().path("icons/plus.svg"))
                            .when(width >= LABELS_ADD, |this| this.label(copy::ADD))
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
            .child(self.chips(width, window, cx))
    }

    /// Filtro ligado nunca some da fileira, caiba o resto ou não.
    fn chips(&self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let offered: Vec<MediaType> = self.offered(None).cloned().collect();
        let measure = |text: &str| {
            let run = window.text_style().to_run(text.len());
            let line =
                window
                    .text_system()
                    .shape_line(text.to_owned().into(), CHIP_TEXT, &[run], None);
            f32::from(line.width()) + CHIP_FRAME
        };
        let status = self.filters.status.map(entry::status);
        let taken = measure(copy::ALL)
            + GAP
            + status.map_or(0., |label| measure(label) + CHIP_ICON + 1. + GAP * 2.);
        let widths = offered
            .iter()
            .map(|info| measure(&info.resolved.plural) + CHIP_ICON);
        let fit = chips_fit(widths, GAP, width - taken);

        let all = self.filters.media_type.is_none();
        let types = offered
            .into_iter()
            .filter(|info| fit || self.filters.media_type.as_ref() == Some(&info.slug))
            .map(|info| {
                let on = self.filters.media_type.as_ref() == Some(&info.slug);
                let id = SharedString::from(format!("chip-{}", info.slug));
                let glyph = icon(type_icon(Some(&info)), 14., chip_tint(on, cx));
                filter_chip(id, info.resolved.plural, on, cx)
                    .flex_row_reverse()
                    .child(glyph)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter(cx, |filters| filters.media_type = Some(info.slug.clone()));
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .h(px(56.))
            .flex()
            .items_center()
            .gap(px(GAP))
            .when_some(status, |this, label| {
                this.child(
                    filter_chip("chip-status", label, true, cx)
                        .aria_label(copy::CLEAR_STATUS)
                        .child(icon("icons/x.svg", 14., palette.surface))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filter(cx, |filters| filters.status = None);
                        })),
                )
                .child(div().h_6().w(px(1.)).flex_none().bg(palette.line))
            })
            .child(
                filter_chip("chip-all", copy::ALL, all, cx).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.filter(cx, |filters| filters.media_type = None);
                    },
                )),
            )
            .children(types)
    }

    fn menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (library, content) = (cx.entity(), cx.entity());
        let trigger = Button::new("library-menu")
            .ghost()
            .flex_none()
            .accessibility_label(copy::MENU)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(copy::sort(self.sort))
                    .child(icon(self.view.icon(), 16., palette.muted)),
            );
        Popover::new("library-menu-content")
            .anchor(Anchor::TopRight)
            .trigger(trigger)
            .w(px(256.))
            .p_2()
            .on_open_change(move |_, _, cx| {
                library.update(cx, |this, cx| {
                    this.axis = None;
                    cx.notify();
                });
            })
            .content(move |_, _, cx| {
                let menu = Menu {
                    library: content.clone(),
                    popover: cx.entity(),
                };
                match content.read(cx).axis {
                    None => menu.root(cx).into_any_element(),
                    Some(Axis::Status) => menu.statuses(cx).into_any_element(),
                    Some(Axis::MediaType) => menu.media_types(cx).into_any_element(),
                }
            })
    }
}

fn filter_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Pressable {
    chip(id, label, on, true, cx)
        .h_9()
        .px_3()
        .text_size(CHIP_TEXT)
}

/// O conteúdo do menu, que é desenhado fora da tela a que pertence.
struct Menu {
    library: Entity<Library>,
    popover: Entity<PopoverState>,
}

impl Menu {
    /// Escolher fecha o menu.
    fn choose(
        &self,
        apply: impl Fn(&mut Library, &mut Context<Library>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let (library, popover) = (self.library.clone(), self.popover.clone());
        move |_, window, cx| {
            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
            library.update(cx, |this, cx| apply(this, cx));
        }
    }

    fn show(&self, axis: Option<Axis>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let library = self.library.clone();
        move |_, _, cx| {
            library.update(cx, |this, cx| {
                this.axis = axis;
                cx.notify();
            });
        }
    }

    /// Um recorte e o valor que ele tem, que abre a sua lista no lugar.
    fn axis(
        &self,
        id: &'static str,
        label: &'static str,
        value: String,
        axis: Axis,
        cx: &App,
    ) -> impl IntoElement {
        let palette = cx.palette();
        pressable(id, format!("{label}: {value}"), true, cx)
            .w_full()
            .h_9()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .text_size(px(14.))
            .hover(|style| style.bg(palette.raised))
            .child(div().flex_none().child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .child(value),
            )
            .child(icon("icons/chevron-right.svg", 12., palette.muted))
            .on_click(self.show(Some(axis)))
    }

    fn root(&self, cx: &App) -> impl IntoElement {
        let palette = cx.palette();
        let library = self.library.read(cx);
        let (sort, view) = (library.sort, library.view);
        let status = library
            .filters
            .status
            .map_or(copy::ANY_STATUS, entry::status);
        let media_type = match &library.filters.media_type {
            None => copy::ANY_TYPE.to_owned(),
            Some(slug) => library
                .info(slug)
                .map_or_else(|| slug.clone(), |info| info.resolved.plural.clone()),
        };
        div()
            .child(self.axis("axis-status", copy::STATUS, status.into(), Axis::Status, cx))
            .child(self.axis(
                "axis-type",
                copy::MEDIA_TYPE,
                media_type,
                Axis::MediaType,
                cx,
            ))
            .child(menu_separator(cx))
            .child(menu_section(copy::SORT_BY, cx))
            .children(SORTS.map(|value| {
                let label = copy::sort(value);
                menu_row(label, label, value == sort, cx)
                    .on_click(self.choose(move |this, cx| this.set_sort(value, cx)))
            }))
            .child(menu_separator(cx))
            .child(menu_section(copy::VIEW_AS, cx))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .px_1()
                    .children(ViewMode::ALL.map(|value| {
                        let (label, on) = (copy::view(value), value == view);
                        pressable(label, label, true, cx)
                            .role(Role::MenuItemRadio)
                            .aria_toggled(on.into())
                            .size_9()
                            .flex()
                            .items_center()
                            .justify_center()
                            .tooltip(hint(label))
                            .when(on, |this| this.bg(palette.ink))
                            .when(!on, |this| this.hover(|style| style.bg(palette.raised)))
                            .child(icon(value.icon(), 16., chip_tint(on, cx)))
                            .on_click(self.choose(move |this, cx| this.set_view(value, cx)))
                    })),
            )
    }

    fn list(&self, title: &'static str, cx: &App) -> Div {
        let palette = cx.palette();
        div()
            .child(
                pressable("menu-back", copy::BACK, true, cx)
                    .h_9()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                    .child(icon("icons/chevron-left.svg", 14., palette.muted))
                    .child(copy::BACK)
                    .on_click(self.show(None)),
            )
            .child(menu_section(title, cx))
    }

    fn statuses(&self, cx: &App) -> impl IntoElement {
        let current = self.library.read(cx).filters.status;
        let options = [None].into_iter().chain(STATUSES.map(Some));
        self.list(copy::STATUS, cx).children(options.map(|value| {
            let label = value.map_or(copy::ANY_STATUS, entry::status);
            menu_row(label, label, value == current, cx).on_click(self.choose(move |this, cx| {
                this.filter(cx, |filters| filters.status = value);
            }))
        }))
    }

    fn media_types(&self, cx: &App) -> impl IntoElement {
        let library = self.library.read(cx);
        let current = library.filters.media_type.as_ref();
        let options = [(None, copy::ANY_TYPE.to_owned())].into_iter().chain(
            library
                .offered(None)
                .map(|info| (Some(info.slug.clone()), info.resolved.plural.clone())),
        );
        // Tipos não têm teto, e o menu tem.
        div()
            .id("media-types")
            .max_h(px(400.))
            .overflow_y_scroll()
            .child(
                self.list(copy::MEDIA_TYPE, cx)
                    .children(options.map(|(value, label)| {
                        let id = SharedString::from(format!(
                            "type-{}",
                            value.as_deref().unwrap_or("any")
                        ));
                        menu_row(id, label, value.as_ref() == current, cx).on_click(self.choose(
                            move |this, cx| {
                                this.filter(cx, |filters| filters.media_type = value.clone());
                            },
                        ))
                    })),
            )
    }
}
