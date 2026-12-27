//! Os tipos de mídia da instalação: a lista, e as folhas de acrescentar e de editar um.
mod form;
mod icons;
mod serving;
mod templates;

use super::{Event, Panel, Section, header, signed_out, unreadable};
use crate::assets::icon;
use crate::client::{Client, Result};
use crate::copy::settings::media_types as copy;
use crate::library::entry::type_icon;
use crate::theme::ActivePalette as _;
use crate::widgets::{Pressable, notice, pressable};
use form::Changed;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;
use watchpile_server::api::{MediaType, ProviderName, Template};

pub struct MediaTypes {
    client: Client,
    types: Option<Vec<MediaType>>,
    /// Os nomes de quem pode responder a busca.
    providers: Vec<ProviderName>,
    broken: bool,
}

impl MediaTypes {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            types: None,
            providers: Vec::new(),
            broken: false,
        }
    }

    /// Quem embarca um conjunto pronto o mostra antes do formulário em branco.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = templates::open(self.client.clone(), window, cx);
        cx.subscribe_in(
            &picker,
            window,
            |this, _, templates::Picked(template), window, cx| {
                this.fill(form::Subject::New(template.clone()), window, cx);
            },
        )
        .detach();
    }

    fn fill(&mut self, subject: form::Subject, window: &mut Window, cx: &mut Context<Self>) {
        let types = self.types.clone().unwrap_or_default();
        let form = form::open(
            self.client.clone(),
            subject,
            types,
            self.providers.clone(),
            window,
            cx,
        );
        cx.subscribe(&form, |this, _, change: &Changed, cx| {
            let types = this.types.get_or_insert_default();
            match change {
                Changed::Saved(saved) => {
                    match types.iter_mut().find(|info| info.slug == saved.slug) {
                        Some(info) => info.clone_from(saved),
                        None => types.push(saved.as_ref().clone()),
                    }
                }
                Changed::Removed(slug) => types.retain(|info| info.slug != *slug),
            }
            cx.emit(Event::Retyped);
            cx.notify();
        })
        .detach();
    }

    fn row(&self, index: usize, info: &MediaType, cx: &mut Context<Self>) -> Pressable {
        let palette = cx.palette();
        let subject = info.clone();
        let unit = info.resolved.progress_unit.clone();
        let faint = || div().flex_none().text_color(palette.faint);
        pressable(("type", index), info.resolved.name.clone(), true, cx)
            .w_full()
            .h(px(56.))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(14.))
            .hover(|style| style.bg(palette.raised))
            .child(icon(type_icon(Some(info)), 18., palette.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(info.resolved.name.clone()),
            )
            .child(faint().child(unit.unwrap_or(copy::NO_UNIT.to_owned())))
            .child(faint().child(copy::tracked(info.entry_count)))
            .child(icon("icons/chevron-right.svg", 16., palette.faint))
            .on_click(cx.listener(move |this, _, window, cx| {
                let subject = form::Subject::Existing(Box::new(subject.clone()));
                this.fill(subject, window, cx);
            }))
    }
}

fn add_button(id: &'static str, cx: &mut Context<MediaTypes>) -> Button {
    Button::new(id)
        .primary()
        .icon(Icon::empty().path("icons/plus.svg"))
        .label(copy::ADD)
        .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)))
}

impl EventEmitter<Event> for MediaTypes {}

impl Panel for MediaTypes {
    fn load(&mut self, cx: &mut Context<Self>) {
        self.broken = false;
        let client = self.client.clone();
        let asking =
            cx.background_spawn(async move { Ok((client.media_types()?, client.providers()?)) });
        cx.spawn(async move |this, cx| {
            let answer: Result<_> = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok((types, providers)) => {
                        (this.types, this.providers) = (Some(types), providers);
                    }
                    Err(failure) => {
                        this.broken = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for MediaTypes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .child(
                    header(Section::MediaTypes, copy::BODY, cx)
                        .flex_1()
                        .min_w_0(),
                )
                .child(add_button("add-type", cx).flex_none()),
        );
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(types) = &self.types else {
            return page;
        };
        if types.is_empty() {
            let line = cx.palette().line;
            return page.child(
                notice(copy::EMPTY, copy::EMPTY_BODY, line, cx).child(add_button("add-first", cx)),
            );
        }
        let rows: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(index, info)| self.row(index, info, cx))
            .collect();
        page.child(div().mx(px(-12.)).children(rows))
    }
}

/// O que as folhas daqui têm em comum.
const SHEET: Pixels = px(352.);

fn intro(body: &'static str, cx: &App) -> Div {
    div()
        .text_size(px(14.))
        .text_color(cx.palette().muted)
        .child(body)
}
