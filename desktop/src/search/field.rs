//! O campo da busca. O tipo e a fonte moram dentro dele porque são parte da pergunta, e
//! não um recorte do que ela traz.
use super::Search;
use crate::assets::icon;
use crate::copy::{nav, search as copy};
use crate::library::entry::type_icon;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::{menu_row, menu_section, menu_separator, pressable};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{MediaType, ProviderName};

const WIDTH: Pixels = px(576.);

impl Search {
    pub(super) fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let source = self.info().and_then(|info| self.sources.current(info));
        let searchable = source.is_some();
        let prompt = self.info().map_or_else(String::new, |info| {
            copy::prompt(&info.resolved.plural, source.map(|source| &*source.name))
        });
        if self.prompt != prompt {
            self.prompt.clone_from(&prompt);
            self.term.update(cx, |term, cx| {
                term.set_placeholder(prompt.clone(), window, cx);
            });
        }
        let focused = self.term.focus_handle(cx).is_focused(window);
        div()
            .h(px(72.))
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex_none()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(nav::SEARCH),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(WIDTH)
                    .h_9()
                    .flex()
                    .items_center()
                    .rounded(RADIUS_MD)
                    .border_1()
                    .border_color(if focused { palette.ink } else { palette.line })
                    .bg(palette.raised)
                    .children(self.info().map(|info| self.scope_menu(info, cx)))
                    .child(div().h_full().w(px(1.)).flex_none().bg(palette.line))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.term)
                                .id("search")
                                .aria_label(prompt)
                                .appearance(false)
                                // Num tipo sem fonte não há o que procurar, e a saída é o
                                // menu ao lado.
                                .disabled(!searchable)
                                .cleanable(true)
                                .prefix(icon("icons/search.svg", 15., palette.faint)),
                        ),
                    ),
            )
    }

    fn scope_menu(&self, info: &MediaType, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let (screen, content) = (cx.entity(), cx.entity());
        let trigger = Button::new("search-scope")
            .ghost()
            .flex_none()
            // A altura do campo sem a borda. O popover põe um embrulho sem altura em volta
            // do botão, e nele `h_full` não vale nada.
            .h(px(34.))
            .accessibility_label(copy::SCOPE)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_size(px(14.))
                    .child(icon(type_icon(Some(info)), 14., palette.ink))
                    .child(
                        div()
                            .max_w(px(128.))
                            .truncate()
                            .child(info.resolved.plural.clone()),
                    )
                    .child(icon("icons/chevron-down.svg", 12., palette.muted)),
            );
        div().flex_none().child(
            Popover::new("search-scope-menu")
                .anchor(Anchor::TopLeft)
                .trigger(trigger)
                .w(px(256.))
                .p_2()
                .on_open_change(move |_, _, cx| {
                    screen.update(cx, |this, cx| {
                        this.expanded = None;
                        cx.notify();
                    });
                })
                .content(move |_, _, cx| {
                    let menu = Menu {
                        screen: content.clone(),
                        popover: cx.entity(),
                    };
                    menu.types(cx)
                }),
        )
    }

    /// A mesma escolha à vista, para quem já procurou. Com uma fonte só ela é texto.
    pub(super) fn source_picker(
        &self,
        info: &MediaType,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = cx.palette();
        let current = self.sources.current(info)?;
        if self.sources.serving(info).len() == 1 {
            let name = current.name.clone();
            return Some(div().text_size(px(14.)).child(name).into_any_element());
        }
        let trigger = Button::new("search-source")
            .outline()
            .h_8()
            .px_2p5()
            .accessibility_label(copy::change_source(&current.name))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_size(px(14.))
                    .child(current.name.clone())
                    .child(icon("icons/chevron-down.svg", 12., palette.muted)),
            );
        let (screen, media_type) = (cx.entity(), info.slug.clone());
        let picker = Popover::new("search-source-menu")
            .anchor(Anchor::TopRight)
            .trigger(trigger)
            .w(px(208.))
            .p_2()
            .content(move |_, _, cx| {
                let menu = Menu {
                    screen: screen.clone(),
                    popover: cx.entity(),
                };
                let info = menu.screen.read(cx).vocabulary.info(&media_type).cloned();
                div().children(info.map(|info| menu.sources(&info, cx)))
            });
        Some(picker.into_any_element())
    }
}

/// O conteúdo dos menus, que é desenhado fora da tela a que pertence.
struct Menu {
    screen: Entity<Search>,
    popover: Entity<PopoverState>,
}

impl Menu {
    /// Escolher fecha o menu.
    fn choose(
        &self,
        apply: impl Fn(&mut Search, &mut Context<Search>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        crate::widgets::choose(&self.screen, &self.popover, apply)
    }

    fn types(&self, cx: &App) -> impl IntoElement + use<> {
        let screen = self.screen.read(cx);
        let (served, unserved): (Vec<_>, Vec<_>) = screen
            .offered()
            .into_iter()
            .partition(|info| screen.sources.current(info).is_some());
        let divided = !served.is_empty() && !unserved.is_empty();
        // Tipos não têm teto, e o menu tem.
        div()
            .id("scopes")
            .max_h(px(400.))
            .overflow_y_scroll()
            .children(served.iter().map(|info| self.scope(info, cx)))
            .when(divided, |this| this.child(menu_separator(cx)))
            .when(!unserved.is_empty(), |this| {
                this.child(menu_section(copy::NO_SOURCE, cx))
            })
            .children(unserved.iter().map(|info| self.scope(info, cx)))
    }

    /// Um tipo, e ao lado quem responde por ele. Com mais de uma fonte, o nome abre a
    /// lista delas embaixo.
    fn scope(&self, info: &MediaType, cx: &App) -> Div {
        let palette = cx.palette();
        let screen = self.screen.read(cx);
        let on = screen.scope.as_ref() == Some(&info.slug);
        let color = if on { palette.ink } else { palette.muted };
        let slug = info.slug.clone();
        let label = info.resolved.plural.clone();
        let expanded = screen.expanded.as_ref() == Some(&info.slug);
        let serving = screen.sources.serving(info).len();
        let source = screen.sources.current(info).map(|source| {
            let name = div()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(source.name.clone());
            if serving == 1 {
                return name.max_w(relative(0.45)).px_2().into_any_element();
            }
            let id = SharedString::from(format!("sources-of-{}", info.slug));
            let glyph = if expanded {
                "icons/chevron-up.svg"
            } else {
                "icons/chevron-down.svg"
            };
            let (screen, slug) = (self.screen.clone(), info.slug.clone());
            pressable(id, copy::change_source_of(&label), true, cx)
                .aria_expanded(expanded)
                .max_w(relative(0.45))
                .h_9()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .hover(|style| style.bg(palette.raised))
                .child(name)
                .child(icon(glyph, 12., palette.faint))
                .on_click(move |_, _, cx| {
                    screen.update(cx, |this, cx| {
                        this.expanded = (!expanded).then(|| slug.clone());
                        cx.notify();
                    });
                })
                .into_any_element()
        });
        let id = SharedString::from(format!("scope-{}", info.slug));
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        pressable(id, label.clone(), true, cx)
                            .role(Role::MenuItemRadio)
                            .aria_toggled(on.into())
                            .flex_1()
                            .min_w_0()
                            .h_9()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .text_size(px(14.))
                            .text_color(color)
                            .when(!on, |this| {
                                this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
                            })
                            .child(icon(type_icon(Some(info)), 14., color))
                            .child(div().flex_1().min_w_0().truncate().child(label))
                            .on_click(self.choose(move |this, cx| this.set_scope(&slug, cx))),
                    )
                    .children(source)
                    .when(on, |this| {
                        this.child(div().flex_none().pr_2().child(icon(
                            "icons/check.svg",
                            14.,
                            palette.ink,
                        )))
                    }),
            )
            .when(expanded, |this| {
                this.child(self.sources(info, cx).pl_6().pb_1())
            })
    }

    fn sources(&self, info: &MediaType, cx: &App) -> Div {
        let sources = &self.screen.read(cx).sources;
        let current = sources.current(info).map(|source| &source.slug);
        let options = sources.serving(info).into_iter().map(|source| {
            let ProviderName { slug, name } = source;
            let id = SharedString::from(format!("source-{slug}"));
            let (kind, provider) = (info.slug.clone(), slug.clone());
            menu_row(id, name.clone(), current == Some(slug), cx)
                .on_click(self.choose(move |this, cx| this.set_source(&kind, &provider, cx)))
        });
        div().children(options)
    }
}
