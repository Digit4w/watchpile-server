//! O primeiro uso, depois da conta: a língua da instalação e os tipos de mídia que ela
//! mantém.
use crate::assets::icon;
use crate::client::{Client, Failure};
use crate::copy::{error, setup as copy};
use crate::library::entry::type_icon;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::{alert, notice, panel, pressable};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use watchpile_server::api::MediaType;

/// Não há mais o que fazer aqui: está pronto, ou a sessão acabou.
pub struct Done;

pub struct Setup {
    client: Client,
    language: &'static str,
    /// `None` até o servidor responder. Ele está no mesmo processo, então não há espera
    /// a mostrar.
    types: Option<Vec<MediaType>>,
    unreadable: bool,
    /// Todos nascem ligados: a escolha é o que tirar.
    off: HashSet<String>,
    saving: bool,
    failed: bool,
    scroll: ScrollHandle,
}

impl EventEmitter<Done> for Setup {}

impl Setup {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            client,
            language: copy::LANGUAGES[0].0,
            types: None,
            unreadable: false,
            off: HashSet::new(),
            saving: false,
            failed: false,
            scroll: ScrollHandle::new(),
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.unreadable = false;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.media_types() });
        cx.spawn(async move |this, cx| {
            let types = asking.await;
            this.update(cx, |this, cx| {
                match types {
                    Ok(types) => this.types = Some(types),
                    Err(Failure::Refused(401)) => cx.emit(Done),
                    Err(_) => this.unreadable = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn keep(&self) -> Vec<String> {
        let types = self.types.iter().flatten();
        types
            .map(|info| info.slug.clone())
            .filter(|slug| !self.off.contains(slug))
            .collect()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let keep = self.keep();
        if self.saving || keep.is_empty() {
            return;
        }
        (self.saving, self.failed) = (true, false);
        let (client, language) = (self.client.clone(), self.language);
        let saving = cx.background_spawn(async move { client.configure(language, &keep) });
        cx.spawn(async move |this, cx| {
            let saved = saving.await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match saved {
                    // 409 é alguém que terminou isto antes, por outro aparelho.
                    Ok(()) | Err(Failure::Refused(401 | 409)) => cx.emit(Done),
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn languages(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let options = copy::LANGUAGES.map(|(code, name)| {
            let on = code == self.language;
            pressable(code, name, true, cx)
                .aria_toggled(on.into())
                .h_7()
                .flex()
                .items_center()
                .px_2p5()
                .text_size(px(12.))
                .text_color(if on { palette.surface } else { palette.muted })
                .when(on, |this| {
                    this.bg(palette.ink).font_weight(FontWeight::MEDIUM)
                })
                .when(!on, |this| {
                    this.hover(|style| style.bg(palette.raised).text_color(palette.ink))
                })
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.language = code;
                    cx.notify();
                }))
        });
        div().flex().child(
            div()
                .flex()
                .gap_0p5()
                .p_0p5()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(palette.line)
                .children(options),
        )
    }

    fn row(&self, index: usize, info: &MediaType, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        // O servidor manda os nomes em toda língua, então trocar aqui já se vê abaixo.
        let named = info.names.get(self.language).unwrap_or(&info.resolved);
        let slug = info.slug.clone();
        let unit = named.progress_unit.clone();
        div()
            .h_9()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(14.))
            .child(icon(type_icon(Some(info)), 18., palette.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(named.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(palette.faint)
                    .child(unit.unwrap_or(copy::NO_UNIT.to_owned())),
            )
            .child(
                Switch::new(("keep", index))
                    .accessibility_label(copy::track(&named.name))
                    .checked(!self.off.contains(&info.slug))
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        if *on {
                            this.off.remove(&slug);
                        } else {
                            this.off.insert(slug.clone());
                        }
                        cx.notify();
                    })),
            )
    }

    fn form(&self, types: &[MediaType], cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let none = self.keep().is_empty();
        let section = |title: &'static str, hint: &'static str| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .mt_1()
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(hint),
                )
        };
        let rows: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(index, info)| self.row(index, info, cx))
            .collect();
        let submit = if self.saving {
            copy::SAVING
        } else {
            copy::SUBMIT
        };
        panel(px(512.), copy::TITLE, copy::BODY, cx)
            .gap_6()
            .child(section(copy::LANGUAGE, copy::LANGUAGE_HINT).child(self.languages(cx).mt_3()))
            .child(div().h(px(1.)).bg(palette.line))
            .child(section(copy::TYPES, copy::TYPES_HINT).child(div().mt_2().children(rows)))
            .children(self.failed.then(|| alert("setup-error", copy::FAILED, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Button::new("finish-setup")
                            .primary()
                            .w_full()
                            .label(submit)
                            .disabled(none || self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    )
                    // A recusa vem antes do clique, e o lugar dela é fixo: o painel fica no
                    // meio da janela, e crescer andaria com a chave que acabou de ser tocada.
                    .child(div().h_4().children(none.then(|| {
                        div()
                            .id("needs-one")
                            .role(Role::Status)
                            .aria_label(copy::NEEDS_ONE)
                            .text_center()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(palette.faint)
                            .child(copy::NEEDS_ONE)
                            .test_support()
                    }))),
            )
    }
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if self.unreadable {
            let line = cx.palette().line;
            Some(
                notice(copy::UNREADABLE, copy::UNREADABLE_BODY, line, cx)
                    .w(px(512.))
                    .child(
                        Button::new("retry")
                            .outline()
                            .label(error::RETRY)
                            .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
            )
        } else {
            self.types.as_ref().map(|types| self.form(types, cx))
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("setup")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        // No meio enquanto cabe, e rolando do topo quando não cabe.
                        div()
                            .min_h_full()
                            .p_8()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .children(content),
                    ),
            )
            .vertical_scrollbar(&self.scroll)
    }
}
