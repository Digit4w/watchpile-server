//! Um aviso. O painel resume, e a tela mostra inteiro: não há outro lugar para ler o que
//! o painel corta.
use crate::assets::icon;
use crate::copy::settings::open;
use crate::copy::{notifications as copy, since};
use crate::settings::Section;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Pressable, hint, pressable, revealed};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::Notification;

const GROUP: &str = "notification";

#[derive(Clone, Copy, PartialEq)]
pub enum On {
    Panel,
    Page,
}

fn glyph(kind: &str) -> &'static str {
    match kind {
        "provider-missing-key" | "provider-embedded-key" => "icons/key-round.svg",
        "art-cache-full" => "icons/images.svg",
        "update-available" => "icons/circle-arrow-up.svg",
        "import-finished" | "import-failed" => "icons/download.svg",
        _ => "icons/bell.svg",
    }
}

/// Onde se resolve o que o aviso diz.
fn remedy(kind: &str) -> Option<Section> {
    match kind {
        "provider-missing-key" | "provider-embedded-key" => Some(Section::Providers),
        "import-finished" | "import-failed" => Some(Section::Import),
        "update-available" => Some(Section::Updates),
        _ => None,
    }
}

pub fn row(
    notification: &Notification,
    on: On,
    set_up: impl Fn(Section, &mut Window, &mut App) + 'static,
    dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Pressable {
    let palette = cx.palette();
    let id = notification.id as usize;
    let (title, body) = copy::text(notification);
    let when = since(&notification.created_at);
    // Dispensar já é ter visto.
    let unread = !notification.read && !notification.dismissed;
    let said = format!("{title}. {body} {when}");
    let said = if unread {
        format!("{}. {said}", copy::UNREAD)
    } else {
        said
    };
    let tone = match &*notification.severity {
        "danger" => palette.danger,
        "warning" => palette.warning,
        _ => palette.faint,
    };
    let line = |text: String| div().text_size(px(14.)).line_height(px(20.)).child(text);
    let stamp = div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(palette.faint)
        .child(when);
    let close = pressable(("dismiss", id), copy::DISMISS, true, cx)
        .size_11()
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_MD)
        .tooltip(hint(copy::DISMISS))
        .hover(|style| style.bg(palette.raised))
        .child(icon("icons/x.svg", 14., palette.muted))
        .on_click(dismiss);
    let panel = on == On::Panel;
    let (below, beside) = if panel {
        (Some(stamp.mt_1()), None)
    } else {
        let column = stamp.w(px(112.)).flex_none().pt_0p5().text_right();
        (None, Some(column))
    };
    div()
        .id((GROUP, id))
        .group(GROUP)
        .role(Role::ListItem)
        .aria_label(said)
        // Frase tem medida: larga demais, ela se desmonta.
        .max_w(px(896.))
        .flex_none()
        .flex()
        .items_start()
        .gap_3()
        .px_2()
        .py_3()
        .rounded(RADIUS_MD)
        .hover(|style| style.bg(palette.raised))
        .child(
            div()
                .mt_2()
                .size(px(6.))
                .flex_none()
                .rounded_full()
                .when(unread, |this| this.bg(palette.ink)),
        )
        .child(
            div()
                .w_9()
                .h(px(54.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_SM)
                .bg(palette.raised)
                .child(icon(glyph(&notification.kind), 16., tone)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    line(title)
                        .font_weight(FontWeight::MEDIUM)
                        .when(panel, |this| this.line_clamp(2).text_ellipsis()),
                )
                .child(
                    line(body)
                        .mt_0p5()
                        .text_color(palette.muted)
                        .when(panel, |this| this.line_clamp(3).text_ellipsis()),
                )
                .children(remedy(&notification.kind).map(|section| {
                    let button = Button::new(("set-up", id))
                        .outline()
                        .small()
                        .label(open(section))
                        .on_click(move |_, window, cx| set_up(section, window, cx));
                    div().flex().mt_1p5().child(button)
                }))
                .children(below),
        )
        .children(beside)
        .child(
            revealed(("shortcuts", id), GROUP, false)
                .size_11()
                .flex_none()
                // A dispensada fica no histórico, e não há mais o que tirar dela.
                .when(!notification.dismissed, |this| this.child(close)),
        )
        .test_support()
}
