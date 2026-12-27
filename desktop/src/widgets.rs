//! As peças que mais de uma tela usa.
use crate::assets::icon;
use crate::copy::{entry::CANCEL, library::BACK};
use crate::theme::{ActivePalette as _, DISABLED, RADIUS_LG, RADIUS_MD, RADIUS_SM};
use gpui_kit::base::ObservedElement;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Fora dos testes é só o `Stateful<Div>`.
pub type Pressable = ObservedElement<Stateful<Div>>;

/// Uma área que se aperta, com o mouse ou pelo teclado. O desenho é de quem usa.
pub fn pressable(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    cx: &App,
) -> Pressable {
    let ink = cx.palette().ink;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .rounded(RADIUS_SM)
        .when(enabled, |this| {
            this.cursor_pointer()
                .tab_index(0)
                .focus_visible(move |style| style.shadow(ring(ink)))
        })
        .when(!enabled, |this| this.opacity(DISABLED))
        .test_support()
}

fn ring(ink: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: ink.opacity(0.5),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(3.),
        inset: false,
    }]
}

pub fn chip_tint(on: bool, cx: &App) -> Hsla {
    let palette = cx.palette();
    if on { palette.surface } else { palette.muted }
}

/// Uma opção que se liga. O tamanho é de quem usa.
pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let label = label.into();
    pressable(id, label.clone(), enabled, cx)
        .aria_toggled(on.into())
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .border_1()
        .border_color(if on { palette.ink } else { palette.line })
        .text_color(chip_tint(on, cx))
        .when(on, |this| this.bg(palette.ink))
        .when(!on && enabled, |this| {
            this.hover(|style| style.bg(palette.raised))
        })
        .child(div().min_w_0().truncate().child(label))
}

pub fn hint(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// A linha de um menu. Escolhida, ela tem o ✓ e não reage ao mouse.
pub fn menu_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let label = label.into();
    pressable(id, label.clone(), true, cx)
        .role(Role::MenuItemRadio)
        .aria_toggled(on.into())
        .w_full()
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(if on { palette.ink } else { palette.muted })
        .when(!on, |this| {
            this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
        })
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(on, |this| {
            this.child(icon("icons/check.svg", 14., palette.ink))
        })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Ready,
    Unavailable,
    /// Não tem volta.
    Destructive,
}

/// A linha de um menu que faz alguma coisa.
pub fn menu_item(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: &'static str,
    action: Action,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let (color, over, wash) = if action == Action::Destructive {
        (palette.danger, palette.danger, palette.danger.opacity(0.1))
    } else {
        (palette.muted, palette.ink, palette.raised)
    };
    let enabled = action != Action::Unavailable;
    pressable(id, label, enabled, cx)
        .role(Role::MenuItem)
        .w_full()
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(color)
        .when(enabled, |this| {
            this.hover(|style| style.bg(wash).text_color(over))
        })
        .child(icon(glyph, 15., color))
        .child(label)
}

/// Volta da lista que abriu no lugar da raiz do menu.
pub fn menu_back(cx: &App) -> Pressable {
    let palette = cx.palette();
    pressable("menu-back", BACK, true, cx)
        .h_9()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .text_size(px(14.))
        .text_color(palette.muted)
        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
        .child(icon("icons/chevron-left.svg", 14., palette.muted))
        .child(BACK)
}

pub fn menu_section(label: &'static str, cx: &App) -> Div {
    div()
        .px_2()
        .py_1()
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(label)
}

pub fn menu_separator(cx: &App) -> Div {
    div().my_1().h(px(1.)).bg(cx.palette().line)
}

/// O cartão das telas de antes do app, com a marca e o que se faz nele.
pub fn panel(width: Pixels, title: &'static str, subtitle: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .w(width)
        .p_8()
        .flex()
        .flex_col()
        .gap_4()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(palette.line)
        .bg(palette.card)
        .child(
            div()
                .mb_4()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .text_center()
                .child(icon("brand.svg", 40., palette.accent))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(palette.muted)
                        .child(subtitle),
                ),
        )
}

/// O que deu errado ao gravar um formulário.
pub fn alert(id: &'static str, text: &'static str, cx: &App) -> impl IntoElement + use<> {
    let danger = cx.palette().danger;
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text)
        .px_3()
        .py_2()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(danger.opacity(0.3))
        .bg(danger.opacity(0.1))
        .text_size(px(14.))
        .text_color(danger)
        .child(text)
        .test_support()
}

/// O quadro de uma tela sem o que listar: vazia, nada casa, erro.
pub fn notice(title: &'static str, body: &'static str, outline: Hsla, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .px_6()
        .py(px(64.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(outline)
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(
            div()
                .max_w(px(384.))
                .text_center()
                .text_size(px(14.))
                .text_color(cx.palette().muted)
                .child(body),
        )
}

/// A pergunta antes do que não tem volta.
pub struct Question {
    pub title: &'static str,
    pub body: &'static str,
    pub confirm: &'static str,
}

pub fn confirm(
    question: &Question,
    busy: bool,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(question.title),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(question.body),
        )
        .child(
            div()
                .mt_2()
                .flex()
                .justify_end()
                .gap_2()
                .text_size(px(12.))
                .child(
                    pressable("cancel", CANCEL, true, cx)
                        .px_2p5()
                        .py_1p5()
                        .text_color(palette.muted)
                        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                        .child(CANCEL)
                        .on_click(cancel),
                )
                .child(
                    pressable("confirm-remove", question.confirm, !busy, cx)
                        .px_2p5()
                        .py_1p5()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.danger)
                        .bg(palette.danger.opacity(0.1))
                        .child(question.confirm)
                        .when(!busy, |this| {
                            this.hover(|style| style.bg(palette.danger.opacity(0.2)))
                                .on_click(remove)
                        }),
                ),
        )
}
