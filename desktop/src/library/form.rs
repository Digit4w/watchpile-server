//! A folha que acrescenta uma obra digitada, ou conserta o que se digitou.
use super::Library;
use super::entry::{STATUSES, cover, type_icon};
use super::piles::PilePicker;
use super::shelf::Shelf;
use crate::assets::icon;
use crate::client::Client;
use crate::copy::{entry, form as copy, library, piles, title};
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::{Pressable, chip, chip_tint};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::slice::from_ref;
use std::sync::Arc;
use std::time::Duration;
use watchpile_server::api::{Entry, MediaType, Status};

const WIDTH: Pixels = px(320.);

pub enum Subject {
    New {
        status: Status,
        piles: Entity<PilePicker>,
        /// A obra do provedor. `None` é a que se digita inteira.
        picked: Option<Box<Picked>>,
    },
    Existing {
        entry: Box<Entry>,
        /// De quem veio o tipo, quando já se sabe.
        provider: Option<String>,
    },
}

/// O que veio do provedor. Só o título e o total se editam: o resto é procedência.
pub struct Picked {
    pub provider: String,
    pub provider_name: String,
    pub external_id: String,
    pub media_type: String,
    pub title: String,
    pub year: Option<i64>,
    pub synopsis: Option<String>,
    pub total: Option<i64>,
    pub image: Option<Arc<RenderImage>>,
}

pub struct EntryForm {
    client: Client,
    subject: Subject,
    /// Os tipos que se oferecem, com o da obra entre eles.
    types: Vec<MediaType>,
    media_type: Option<String>,
    title: Entity<InputState>,
    total: Entity<InputState>,
    saving: bool,
    failed: bool,
    _subscriptions: [Subscription; 2],
}

pub struct Saved(pub Entry);

impl EventEmitter<Saved> for EntryForm {}

/// O total que se grava. `None` por fora é um número que não serve; por dentro,
/// é "ainda não acabou".
fn total_of(typed: &str, counts: bool) -> Option<Option<i64>> {
    // O que não se conta é uma coisa só.
    if !counts {
        return Some(Some(1));
    }
    if typed.is_empty() {
        return Some(None);
    }
    typed
        .parse()
        .ok()
        .map(|total: i64| (total > 0).then_some(total))
}

impl EntryForm {
    fn new(
        client: Client,
        subject: Subject,
        types: Vec<MediaType>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (media_type, title, total) = match &subject {
            Subject::New {
                picked: Some(picked),
                ..
            } => (
                Some(picked.media_type.clone()),
                picked.title.clone(),
                picked.total,
            ),
            Subject::New { .. } => (types.first().map(|info| info.slug.clone()), "".into(), None),
            Subject::Existing { entry, .. } => (
                Some(entry.media_type.clone()),
                entry.title.clone(),
                entry.total,
            ),
        };
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(title)
                .placeholder(copy::TITLE_PLACEHOLDER)
        });
        let total = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(total.map(|total| total.to_string()).unwrap_or_default())
                .validate(|text, _| text.bytes().all(|byte| byte.is_ascii_digit()))
        });
        let subscriptions = [&title, &total].map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
                cx.notify();
            })
        });
        let mut this = Self {
            client,
            subject,
            types,
            media_type,
            title,
            total,
            saving: false,
            failed: false,
            _subscriptions: subscriptions,
        };
        this.name_provider(cx);
        this
    }

    /// Só o nome espera a resposta. A obra com vínculo já nasce sem poder trocar de
    /// tipo.
    fn name_provider(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.linked() else { return };
        let (client, id) = (self.client.clone(), entry.id);
        let asking = cx.background_spawn(async move { client.links(id) });
        cx.spawn(async move |this, cx| {
            let Ok(links) = asking.await else { return };
            this.update(cx, |this, cx| {
                if let Subject::Existing { provider, .. } = &mut this.subject {
                    *provider = links.into_iter().next().map(|link| link.provider.name);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// O id de um provedor só vale dentro do tipo, então a obra ligada não troca de
    /// tipo.
    fn linked(&self) -> Option<&Entry> {
        match &self.subject {
            Subject::Existing { entry, .. } if entry.art.is_some() => Some(entry),
            _ => None,
        }
    }

    fn picked(&self) -> Option<&Picked> {
        match &self.subject {
            Subject::New { picked, .. } => picked.as_deref(),
            Subject::Existing { .. } => None,
        }
    }

    fn info(&self) -> Option<&MediaType> {
        let slug = self.media_type.as_ref()?;
        self.types.iter().find(|info| info.slug == *slug)
    }

    fn counts(&self) -> bool {
        self.info().is_none_or(|info| info.counts_progress)
    }

    /// O que vai para o servidor, ou `None` se não há o que gravar.
    fn body(&self, cx: &App) -> Option<serde_json::Value> {
        let media_type = self.media_type.as_ref()?;
        let title = self.title.read(cx).value().trim().to_owned();
        let total = total_of(&self.total.read(cx).value(), self.counts())?;
        if title.is_empty() {
            return None;
        }
        let mut body = json!({ "mediaType": media_type, "title": title, "total": total });
        match &self.subject {
            Subject::New {
                status,
                piles,
                picked,
            } => {
                body["status"] = json!(status);
                body["pileIds"] = json!(piles.read(cx).picked());
                if let Some(picked) = picked {
                    body["source"] = json!({
                        "provider": picked.provider,
                        "externalId": picked.external_id,
                    });
                }
            }
            Subject::Existing { entry, .. } => {
                let same = title == entry.title
                    && *media_type == entry.media_type
                    && (!self.counts() || total == entry.total);
                if same {
                    return None;
                }
            }
        }
        Some(body)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(body) = self.body(cx).filter(|_| !self.saving) else {
            return;
        };
        self.saving = true;
        self.failed = false;
        cx.notify();
        let client = self.client.clone();
        let id = match &self.subject {
            Subject::New { .. } => None,
            Subject::Existing { entry, .. } => Some(entry.id),
        };
        let writing = cx.background_spawn(async move {
            match id {
                None => client.add_entry(body),
                Some(id) => client.edit(id, body),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let saved = writing.await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match saved {
                    Ok(entry) => {
                        cx.emit(Saved(entry));
                        window.close_sheet(cx);
                    }
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn words(&self) -> &'static copy::Copy {
        match self.subject {
            Subject::New { .. } => &copy::ADD,
            Subject::Existing { .. } => &copy::EDIT,
        }
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ready = !self.saving && self.body(cx).is_some();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Button::new("save-entry")
                    .primary()
                    .w_full()
                    .label(self.words().submit)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                Button::new("cancel-entry")
                    .outline()
                    .w_full()
                    .label(entry::CANCEL)
                    .on_click(|_, window, cx| window.close_sheet(cx)),
            )
    }

    fn type_chip(&self, info: &MediaType, on: bool, cx: &App) -> Pressable {
        let id = SharedString::from(format!("pick-{}", info.slug));
        let glyph = icon(type_icon(Some(info)), 13., chip_tint(on, cx));
        option(id, info.resolved.name.clone(), on, cx)
            .flex_row_reverse()
            .child(glyph)
    }

    fn media_types(&self, cx: &mut Context<Self>) -> Div {
        if self.linked().is_some() || self.picked().is_some() {
            let reason = match &self.subject {
                Subject::Existing { provider, .. } => provider.as_deref().map(copy::type_locked),
                Subject::New { .. } => Some(copy::TYPE_FROM_PROVIDER.to_owned()),
            };
            return div()
                .flex()
                .children(self.info().map(|info| {
                    // Sem clique: é procedência, e não escolha.
                    self.type_chip(info, true, cx).cursor_default()
                }))
                .children(reason.map(|reason| {
                    hint(reason.clone(), cx)
                        .id("type-locked")
                        .role(Role::Label)
                        .aria_label(reason)
                        .test_support()
                }))
                .flex_col()
                .items_start()
                .gap_2();
        }
        let chips: Vec<_> = self
            .types
            .iter()
            .map(|info| {
                let slug = info.slug.clone();
                let on = self.media_type.as_ref() == Some(&slug);
                self.type_chip(info, on, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.media_type = Some(slug.clone());
                        cx.notify();
                    }))
            })
            .collect();
        div().flex().flex_wrap().gap_1p5().children(chips)
    }
}

/// Que obra é esta: a capa, o nome, o ano e de quem ela veio.
fn provenance(picked: &Picked, cx: &App) -> Div {
    let palette = cx.palette();
    let year = picked.year.map(|year| year.to_string());
    div()
        .flex()
        .gap_3()
        .child(cover(
            &picked.title,
            picked.image.clone(),
            size(px(64.), px(96.)),
            RADIUS_MD,
            20.,
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.ink)
                        .child(picked.title.clone()),
                )
                .child(hint(year.unwrap_or(copy::YEAR_UNKNOWN.to_owned()), cx))
                .child(hint(title::from(&picked.provider_name), cx)),
        )
}

fn option(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Pressable {
    chip(id, label, on, true, cx)
        .h_9()
        .px_2p5()
        .text_size(px(12.))
}

fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .text_color(cx.palette().faint)
        .child(text.into())
}

fn field(label: impl Into<SharedString>, cx: &App) -> Div {
    div().flex().flex_col().gap_2().child(
        div()
            .text_size(px(12.))
            .text_color(cx.palette().muted)
            .child(label.into()),
    )
}

impl Render for EntryForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let unit = self
            .info()
            .and_then(|info| info.resolved.progress_unit.as_deref());
        let total = copy::total(unit);
        let status = match self.subject {
            Subject::New { status, .. } => Some(status),
            Subject::Existing { .. } => None,
        };
        let picker = match &self.subject {
            Subject::New { piles, .. } => Some(piles.clone()),
            Subject::Existing { .. } => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_5()
            .pb_4()
            .child(match self.picked() {
                Some(picked) => div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(provenance(picked, cx))
                    .children(picked.synopsis.clone().map(|text| {
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(palette.muted)
                            .line_clamp(3)
                            .text_ellipsis()
                            .child(text)
                    })),
                None => div()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(self.words().body),
            })
            .child(field(library::MEDIA_TYPE, cx).child(self.media_types(cx)))
            .child(
                field(copy::TITLE, cx)
                    .child(
                        Input::new(&self.title)
                            .id("entry-title")
                            .aria_label(copy::TITLE),
                    )
                    .children(self.picked().map(|_| hint(copy::TITLE_HINT, cx))),
            )
            .when_some(status, |this, current| {
                let options = STATUSES.map(|status| {
                    option(
                        ("pick-status", status as usize),
                        entry::status(status),
                        status == current,
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Subject::New {
                            status: current, ..
                        } = &mut this.subject
                        {
                            *current = status;
                        }
                        cx.notify();
                    }))
                });
                this.child(
                    field(library::STATUS, cx)
                        .child(div().flex().flex_wrap().gap_1p5().children(options)),
                )
            })
            .when(self.counts(), |this| {
                this.child(
                    field(total.clone(), cx)
                        .child(Input::new(&self.total).id("entry-total").aria_label(total))
                        .child(hint(copy::TOTAL_HINT, cx)),
                )
            })
            .when_some(picker, |this, picker| {
                this.child(field(piles::LABEL, cx).child(picker))
            })
            .when(self.failed, |this| {
                let error = self.words().failed;
                this.child(
                    div()
                        .id("form-error")
                        .role(Role::Alert)
                        .aria_label(error)
                        .text_size(px(12.))
                        .text_color(palette.danger)
                        .child(error)
                        .test_support(),
                )
            })
    }
}

impl Subject {
    pub fn existing(entry: &Entry) -> Self {
        Self::Existing {
            entry: Box::new(entry.clone()),
            provider: None,
        }
    }
}

/// Abre a folha. `saved` recebe a obra como o servidor a deixou.
pub fn open<V: 'static>(
    client: Client,
    subject: Subject,
    types: Vec<MediaType>,
    window: &mut Window,
    cx: &mut Context<V>,
    saved: impl Fn(&mut V, Entry, &mut Window, &mut Context<V>) + 'static,
) {
    let form = cx.new(|cx| EntryForm::new(client, subject, types, window, cx));
    cx.subscribe_in(&form, window, move |this, _, Saved(entry), window, cx| {
        saved(this, entry.clone(), window, cx);
    })
    .detach();
    let title = form.read(cx).title.clone();
    window.open_sheet(cx, move |sheet, _, cx| {
        let (words, footer) = form.update(cx, |form, cx| (form.words(), form.footer(cx)));
        sheet
            .size(WIDTH)
            .resizable(false)
            .bg(cx.palette().card)
            .title(words.title)
            .child(form.clone())
            .footer(footer)
    });
    title.update(cx, |input, cx| input.focus(window, cx));
    cx.notify();
}

impl Library {
    /// A lista ganhou um item, então a ordem se refaz.
    pub fn added(&mut self, cx: &mut Context<Self>) {
        self.reload(Duration::ZERO, cx);
    }

    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let types = self.offered(cx);
        let subject = Subject::New {
            status: Status::Watching,
            piles: cx.new(|cx| PilePicker::field(self.client.clone(), None, window, cx)),
            picked: None,
        };
        let client = self.client.clone();
        open(client, subject, types, window, cx, |this, _, _, cx| {
            this.added(cx);
        });
    }
}

impl Shelf {
    pub fn edit(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(id) else {
            return;
        };
        let subject = Subject::existing(entry);
        let types = self.vocabulary.offered(from_ref(&entry.media_type));
        self.open = None;
        let client = self.client.clone();
        open(client, subject, types, window, cx, |this, saved, _, cx| {
            this.keep(saved, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::total_of;
    use core::prelude::v1::test;

    #[test]
    fn an_empty_total_is_unknown_and_an_uncounted_type_has_one_part() {
        assert_eq!(total_of("24", true), Some(Some(24)));
        assert_eq!(total_of("", true), Some(None));
        assert_eq!(total_of("0", true), Some(None));
        assert_eq!(total_of("99999999999999999999", true), None);
        assert_eq!(total_of("24", false), Some(Some(1)));
    }
}
