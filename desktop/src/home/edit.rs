//! O modo de arrumar a Home: a barra que o liga, e o painel de onde vêm os widgets.
use super::Home;
use crate::assets::icon;
use crate::copy::home as copy;
use crate::theme::{ActivePalette as _, RADIUS_LG, RADIUS_MD, chrome_motion};
use crate::widgets::{Pressable, alert, pressable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use watchpile_server::api::Kind;

const PICKER: Pixels = px(288.);
/// O `stats` existe no servidor e ainda não mostra nada, então não se oferece.
pub const OFFERED: [Kind; 3] = [Kind::List, Kind::Grid, Kind::Scroll];
/// Meia largura, e a altura de uma fileira de cartas.
const NEW: (i64, i64) = (6, 4);

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mode {
    #[default]
    Looking,
    Editing {
        picker: bool,
    },
}

impl Home {
    pub fn switch(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.unadded = false;
        let editing = mode != Mode::Looking;
        self.each(cx, |tile, cx| tile.edit(editing, cx));
        cx.notify();
    }

    fn add(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.adding {
            return;
        }
        self.adding = true;
        self.unadded = false;
        let bottom = self
            .tiles
            .iter()
            .flatten()
            .map(|(tile, _)| tile.read(cx))
            .map(|tile| tile.widget.y + tile.widget.h)
            .max();
        let (w, h) = NEW;
        let widget = json!({ "type": kind, "y": bottom.unwrap_or(0), "w": w, "h": h });
        let client = self.client.clone();
        let writing = cx.background_spawn(async move { client.add_widget(widget) });
        cx.spawn(async move |this, cx| {
            let added = writing.await;
            this.update(cx, |this, cx| {
                this.adding = false;
                match added {
                    Ok(widget) => {
                        this.newest = Some(widget.id);
                        this.load(cx);
                    }
                    Err(_) => this.unadded = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Fica por cima da grade, no centro do que o painel deixa à vista.
    pub fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let shell = div()
            .occlude()
            .flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(palette.line)
            // Sem desfoque, o vidro deixaria o texto por cima de uma capa qualquer.
            .bg(palette.card)
            .shadow_lg();
        let shell = match self.mode {
            Mode::Looking => shell.child(
                action("edit-layout", copy::EDIT, false, cx)
                    .child(icon("icons/layout-dashboard.svg", 16., palette.ink))
                    .child(copy::EDIT)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch(Mode::Editing { picker: false }, cx);
                    })),
            ),
            Mode::Editing { picker } => {
                let color = if picker { palette.surface } else { palette.ink };
                shell
                    .child(
                        action("add-widget", copy::ADD, picker, cx)
                            .aria_expanded(picker)
                            .child(icon("icons/plus.svg", 16., color))
                            .child(copy::ADD)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.switch(Mode::Editing { picker: !picker }, cx);
                            })),
                    )
                    .child(div().mx_1().h_5().w(px(1.)).bg(palette.line))
                    .child(
                        action("done-editing", copy::DONE, false, cx)
                            .text_color(palette.muted)
                            .child(copy::DONE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch(Mode::Looking, cx);
                            })),
                    )
            }
        };
        let covered = self.mode == (Mode::Editing { picker: true });
        div()
            .absolute()
            .bottom_6()
            .left_0()
            .right(if covered { PICKER } else { px(0.) })
            .flex()
            .justify_center()
            .child(shell)
    }

    /// Não escurece a Home nem a prende: é nela que se vê o widget chegar.
    pub fn picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let note = |text| {
            div()
                .text_size(px(12.))
                .line_height(px(19.))
                .text_color(palette.faint)
                .child(text)
        };
        let title = div()
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(copy::ADD);
        let close = pressable("close-picker", copy::CLOSE, true, cx)
            .flex_none()
            .p_1()
            .hover(|style| style.bg(palette.raised))
            .child(icon("icons/x.svg", 16., palette.faint))
            .on_click(cx.listener(|this, _, _, cx| {
                this.switch(Mode::Editing { picker: false }, cx);
            }));
        let kinds = OFFERED.map(|kind| {
            pressable(("add", kind as usize), copy::kind(kind), !self.adding, cx)
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .p_2()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(palette.line)
                .hover(|style| style.bg(palette.raised).border_color(palette.muted))
                .child(miniature(kind, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(copy::kind(kind)),
                        )
                        .child(note(copy::describe(kind)).line_height(px(16.))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.add(kind, cx)))
        });
        div()
            .id("picker")
            .role(Role::Dialog)
            .aria_label(copy::ADD)
            .occlude()
            .absolute()
            .top_0()
            .bottom_0()
            .w(PICKER)
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(palette.line)
            .bg(palette.card)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .p_4()
                    .border_b_1()
                    .border_color(palette.line)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(title)
                            .child(note(copy::ADD_HINT).mt_1()),
                    )
                    .child(close),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .children(kinds)
                    .when(self.unadded, |this| {
                        this.child(alert("add-failed", copy::ADD_FAILED, cx))
                    })
                    .child(note(copy::ADD_SOURCE).px_2().pt_2()),
            )
            .with_animation("slide", chrome_motion(), |this, shown| {
                this.right(PICKER * (shown - 1.))
            })
    }
}

fn action(id: &'static str, label: &'static str, on: bool, cx: &App) -> Pressable {
    let palette = cx.palette();
    pressable(id, label, true, cx)
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(RADIUS_MD)
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .map(|this| {
            if on {
                this.bg(palette.ink).text_color(palette.surface)
            } else {
                this.hover(|style| style.bg(palette.raised))
            }
        })
}

/// Como as obras se arrumam em cada um.
fn miniature(kind: Kind, cx: &App) -> Div {
    let palette = cx.palette();
    let block = |w: f32, h: f32, strength: f32| {
        div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(2.))
            .bg(palette.muted.opacity(strength))
    };
    let shade = |index: usize| if index.is_multiple_of(2) { 0.5 } else { 0.25 };
    let frame = div()
        .flex()
        .flex_none()
        .w(px(80.))
        .h(px(56.))
        .overflow_hidden()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.line)
        .bg(palette.surface);
    match kind {
        Kind::Grid => frame
            .flex_wrap()
            .items_center()
            .content_center()
            .justify_center()
            .gap_1()
            .px_2()
            .children((0..6).map(|index| block(14., 21., shade(index)))),
        Kind::Scroll => frame
            .items_center()
            .gap_1p5()
            .pl_1p5()
            .children((0..4).map(|index| block(20., 40., shade(index)))),
        Kind::List | Kind::Stats => {
            frame
                .flex_col()
                .justify_center()
                .gap_1p5()
                .px_2()
                .children([38., 28., 34.].map(|width| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(block(8., 10., 0.5))
                        .child(block(width, 4., 0.25))
                }))
        }
    }
}
