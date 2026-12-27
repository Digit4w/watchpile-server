//! O que o app oferece a esta pessoa: por enquanto, quais tipos de mídia. Esconder um
//! recorta o que se oferece, e nunca o que ela já tem.
use super::{Event, Panel, Section, described, header, signed_out, status, unreadable};
use crate::assets::icon;
use crate::client::{Client, Result};
use crate::copy::settings::preferences as copy;
use crate::library::entry::type_icon;
use crate::theme::ActivePalette as _;
use crate::widgets::{field_error, fine_print};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::*;
use watchpile_server::api::MediaType;

pub struct Preferences {
    client: Client,
    types: Option<Vec<MediaType>>,
    /// O que a tela mostra, que vai na frente do que o servidor já guardou.
    hidden: Vec<String>,
    saved: Vec<String>,
    /// Uma escrita espera a anterior: a última escolha é a que fica.
    saving: Task<()>,
    pending: usize,
    failed: bool,
    broken: bool,
}

impl Preferences {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            types: None,
            hidden: Vec::new(),
            saved: Vec::new(),
            saving: Task::ready(()),
            pending: 0,
            failed: false,
            broken: false,
        }
    }

    fn toggle(&mut self, slug: &str, on: bool, cx: &mut Context<Self>) {
        self.hidden.retain(|hidden| hidden != slug);
        if !on {
            self.hidden.push(slug.to_owned());
        }
        self.failed = false;
        self.pending += 1;
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        let (client, hidden) = (self.client.clone(), self.hidden.clone());
        self.saving = cx.spawn(async move |this, cx| {
            before.await;
            let saving = cx.background_spawn(async move { client.hide_types(hidden) });
            let saved = saving.await;
            this.update(cx, |this, cx| {
                this.pending -= 1;
                match saved {
                    Ok(saved) => {
                        this.saved = saved.hidden;
                        cx.emit(Event::Retyped);
                    }
                    Err(failure) => {
                        this.failed = true;
                        signed_out(&failure, cx);
                    }
                }
                if this.pending == 0 {
                    this.hidden.clone_from(&this.saved);
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn row(&self, index: usize, info: &MediaType, last: bool, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let slug = info.slug.clone();
        let named = &info.resolved;
        let unit = named.progress_unit.clone();
        div()
            .h(px(56.))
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
                Switch::new(("show", index))
                    .accessibility_label(copy::show(&named.name))
                    .checked(!self.hidden.contains(&info.slug))
                    .disabled(last)
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.toggle(&slug, *on, cx);
                    })),
            )
    }
}

impl EventEmitter<Event> for Preferences {}

impl Panel for Preferences {
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.broken, self.failed) = (false, false);
        let client = self.client.clone();
        let asking =
            cx.background_spawn(async move { Ok((client.media_types()?, client.visibility()?)) });
        cx.spawn(async move |this, cx| {
            let answer: Result<_> = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok((types, visibility)) => {
                        this.types = Some(types);
                        // Uma escolha a caminho é mais nova que esta resposta.
                        if this.pending == 0 {
                            this.hidden.clone_from(&visibility.hidden);
                            this.saved = visibility.hidden;
                        }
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

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Preferences, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let types = self.types.as_deref().unwrap_or_default();
        let shown = types
            .iter()
            .filter(|info| !self.hidden.contains(&info.slug));
        let alone = shown.count() == 1;
        let rows: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(index, info)| {
                let last = alone && !self.hidden.contains(&info.slug);
                self.row(index, info, last, cx)
            })
            .collect();
        page.child(described(copy::TYPES, copy::TYPES_BODY, cx))
            .child(fine_print(copy::KEEPS, cx).mt_1())
            .child(div().mt_2().children(rows))
            .children(alone.then(|| status("last-type", copy::LAST, cx)))
            .children(self.failed.then(|| {
                div()
                    .mt_2()
                    .child(field_error("not-saved", copy::FAILED, cx))
            }))
    }
}
