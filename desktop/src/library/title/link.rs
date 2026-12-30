//! A folha que liga a obra a um provedor: procura no catálogo dele, e a pessoa aponta
//! qual é.
use crate::art::Covers;
use crate::client::{Client, Failure};
use crate::copy::form::YEAR_UNKNOWN;
use crate::copy::settings::open;
use crate::copy::{error, title::sources as copy};
use crate::library::TYPING;
use crate::library::entry::cover;
use crate::settings::{Section, remedy};
use crate::theme::{ActivePalette as _, DISABLED, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Pressable, chip, pressable};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use watchpile_server::api::{Entry, Found, MediaType, Obstacle, ProviderName, Results};

const WIDTH: Pixels = px(384.);
const COVER: Size<Pixels> = size(px(40.), px(56.));

pub enum Event {
    Linked,
    /// Outra obra da biblioteca já é esta do catálogo.
    Owned(Box<Entry>),
    /// Ir resolver nas configurações.
    SetUp(Section),
    SignedOut,
}

pub struct LinkSheet {
    client: Client,
    is_admin: bool,
    entry: i64,
    media_type: String,
    title: String,
    /// Quem serve o tipo, e destes quem a obra já tem.
    serving: Vec<String>,
    linked: Vec<String>,
    /// Os que sobram, por slug. `None` até o servidor responder.
    options: Option<Vec<ProviderName>>,
    /// Qual deles responde.
    chosen: usize,
    term: Entity<InputState>,
    /// O que se procurou, e o que voltou.
    answer: Option<(String, Results)>,
    failure: Option<Failure>,
    waiting: bool,
    searching: Task<()>,
    /// Gravando o vínculo, ou abrindo a outra obra.
    busy: bool,
    failed: bool,
    covers: Entity<Covers>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Event> for LinkSheet {}

impl LinkSheet {
    pub fn open(
        client: Client,
        is_admin: bool,
        entry: &Entry,
        info: Option<&MediaType>,
        linked: Vec<String>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let this = cx.new(|cx| Self::new(client, is_admin, entry, info, linked, window, cx));
        let (sheet, term) = (this.clone(), this.read(cx).term.clone());
        window.open_sheet(cx, move |panel, _, cx| {
            panel
                .size(WIDTH)
                .resizable(false)
                .bg(cx.palette().card)
                .title(copy::LINK_TITLE)
                .child(sheet.clone())
        });
        term.update(cx, |input, cx| input.focus(window, cx));
        this
    }

    fn new(
        client: Client,
        is_admin: bool,
        entry: &Entry,
        info: Option<&MediaType>,
        linked: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let term = cx.new(|cx| InputState::new(window, cx).default_value(entry.title.clone()));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.subscribe(&term, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => this.search(TYPING, cx),
                InputEvent::PressEnter { .. } => this.search(Duration::ZERO, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.on_release(|this, cx| this.covers.update(cx, |covers, cx| covers.release(cx))),
        ];
        let mut this = Self {
            client,
            is_admin,
            entry: entry.id,
            media_type: entry.media_type.clone(),
            title: entry.title.clone(),
            serving: info.map(|info| info.providers.clone()).unwrap_or_default(),
            linked,
            options: None,
            chosen: 0,
            term,
            answer: None,
            failure: None,
            waiting: false,
            searching: Task::ready(()),
            busy: false,
            failed: false,
            covers,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    /// O contrato do tipo traz só os slugs, e a tela mostra nomes.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.failure = None;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.providers() });
        self.searching = cx.spawn(async move |this, cx| {
            let providers = asking.await;
            this.update(cx, |this, cx| match providers {
                Ok(mut providers) => {
                    providers.retain(|provider| {
                        this.serving.contains(&provider.slug)
                            && !this.linked.contains(&provider.slug)
                    });
                    providers.sort_by(|a, b| a.slug.cmp(&b.slug));
                    this.options = Some(providers);
                    this.search(Duration::ZERO, cx);
                }
                Err(failure) => this.fail(failure, cx),
            })
            .ok();
        });
        cx.notify();
    }

    fn fail(&mut self, failure: Failure, cx: &mut Context<Self>) {
        if matches!(failure, Failure::Refused(401)) {
            cx.emit(Event::SignedOut);
        }
        self.failure = Some(failure);
        cx.notify();
    }

    fn provider(&self) -> Option<&ProviderName> {
        self.options.as_ref()?.get(self.chosen)
    }

    fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let Some(provider) = self.provider().map(|provider| provider.slug.clone()) else {
            return cx.notify();
        };
        let term = self.term.read(cx).value().trim().to_owned();
        self.failure = None;
        self.waiting = !term.is_empty();
        if term.is_empty() {
            self.answer = None;
            self.searching = Task::ready(());
            return cx.notify();
        }
        let (client, media_type) = (self.client.clone(), self.media_type.clone());
        self.searching = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let asked = term.clone();
            let results = cx
                .background_spawn(async move { client.search(&media_type, &asked, &provider) })
                .await;
            this.update(cx, |this, cx| {
                this.waiting = false;
                match results {
                    Ok(results) => this.answer = Some((term, results)),
                    Err(failure) => {
                        this.answer = None;
                        this.fail(failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.chosen != index {
            self.chosen = index;
            // O que está na tela é do outro.
            self.answer = None;
            self.search(Duration::ZERO, cx);
        }
    }

    fn link(&mut self, external_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = self.provider().map(|provider| provider.slug.clone()) else {
            return;
        };
        (self.busy, self.failed) = (true, false);
        let (client, id) = (self.client.clone(), self.entry);
        let linking = cx.background_spawn(async move { client.link(id, &provider, &external_id) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = linking.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match answer {
                    Ok(()) => {
                        cx.emit(Event::Linked);
                        window.close_sheet(cx);
                    }
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open_owned(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.entry(id) });
        cx.spawn_in(window, async move |this, cx| {
            let entry = asking.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match entry {
                    Ok(entry) => {
                        cx.emit(Event::Owned(Box::new(entry)));
                        window.close_sheet(cx);
                    }
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    // Foi apagada enquanto a folha estava aberta, e o vínculo está livre.
                    Err(_) => this.search(Duration::ZERO, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        found: &Found,
        owned: Option<i64>,
        cx: &mut Context<Self>,
    ) -> Pressable {
        let palette = cx.palette();
        let year = found.year.map(|year| year.to_string());
        let year = year.unwrap_or(YEAR_UNKNOWN.to_owned());
        let what = match &found.subtype {
            Some(subtype) => format!("{year} · {subtype}"),
            None => year,
        };
        let external_id = found.external_id.clone();
        let line = |text: String| {
            div()
                .truncate()
                .text_size(px(11.))
                .text_color(palette.faint)
                .child(text)
        };
        let image = self.covers.read(cx).image(index as i64);
        let label = format!("{}, {what}", found.title);
        pressable(("match", index), label, !self.busy, cx)
            .rounded(RADIUS_MD)
            .p_2()
            .flex()
            .items_center()
            .gap_3()
            .when(owned.is_some(), |this| this.opacity(DISABLED))
            .child(cover(&found.title, image, COVER, RADIUS_SM, 14., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .child(found.title.clone()),
                    )
                    .child(line(what))
                    .children(owned.map(|_| line(copy::TAKEN.to_owned()))),
            )
            .when(!self.busy, |this| {
                this.hover(|style| style.bg(palette.raised))
                    .on_click(cx.listener(move |this, _, window, cx| match owned {
                        Some(id) => this.open_owned(id, window, cx),
                        None => this.link(external_id.clone(), window, cx),
                    }))
            })
    }

    fn results(&self, cx: &mut Context<Self>) -> Div {
        let status = |text: String| {
            div().child(
                div()
                    .id("search-status")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .text_size(px(12.))
                    .text_color(cx.palette().faint)
                    .child(text)
                    .test_support(),
            )
        };
        if let Some(failure) = &self.failure {
            return self.refusal(failure, cx);
        }
        match &self.answer {
            // Enquanto a próxima não chega, a lista que já está na tela fica.
            Some((_, results)) if !results.results.is_empty() => {
                div()
                    .flex()
                    .flex_col()
                    .children(results.results.iter().enumerate().map(|(index, found)| {
                        // A linha vai até a borda da coluna quando o mouse passa.
                        let owned = results.owned.get(&found.external_id).copied();
                        self.row(index, found, owned, cx).mx(px(-8.))
                    }))
            }
            _ if self.waiting => status(copy::SEARCHING.to_owned()),
            Some((term, _)) => status(copy::no_results(term)),
            None => div(),
        }
    }

    fn refusal(&self, failure: &Failure, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let (title, body, outline, again) = match failure {
            Failure::Unsearchable(refusal) => {
                let theirs = matches!(
                    refusal.reason,
                    Obstacle::ProviderRefused | Obstacle::Unreachable
                );
                (
                    copy::refusal(refusal.reason),
                    refusal.message.clone(),
                    if theirs {
                        palette.danger.opacity(0.4)
                    } else {
                        palette.line
                    },
                    refusal.reason != Obstacle::NotConfigured,
                )
            }
            _ => {
                let (title, body) = copy::BROKEN;
                (title, body.to_owned(), palette.danger.opacity(0.4), true)
            }
        };
        let set_up = match failure {
            Failure::Unsearchable(refusal) => self.set_up(refusal.reason, cx),
            _ => None,
        };
        self.frame(title, Some(body), outline, cx)
            .children(set_up)
            .when(again, |this| {
                this.child(
                    div().flex().mt_1().child(
                        Button::new("search-again")
                            .outline()
                            .small()
                            .label(error::RETRY)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.options.is_some() {
                                    this.search(Duration::ZERO, cx);
                                } else {
                                    this.load(cx);
                                }
                            })),
                    ),
                )
            })
    }

    /// Onde o admin resolve.
    fn set_up(&self, obstacle: Obstacle, cx: &mut Context<Self>) -> Option<Div> {
        let section = remedy(obstacle).filter(|_| self.is_admin)?;
        let button = Button::new("set-up")
            .outline()
            .small()
            .label(open(section))
            .on_click(cx.listener(move |_, _, window, cx| {
                cx.emit(Event::SetUp(section));
                // Fechar descarta esta folha, e o aviso dela junto se ainda não saiu.
                window.defer(cx, |window, cx| window.close_sheet(cx));
            }));
        Some(div().flex().mt_1().child(button))
    }

    /// O que a folha diz quando não há o que escolher.
    fn frame(&self, title: &'static str, body: Option<String>, outline: Hsla, cx: &App) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .px_3()
            .py_4()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(outline)
            .child(
                div()
                    .id("link-refusal")
                    .role(Role::Status)
                    .aria_label(title)
                    .text_size(px(14.))
                    .child(title)
                    .test_support(),
            )
            .children(body.map(|body| {
                div()
                    .text_size(px(12.))
                    .text_color(cx.palette().faint)
                    .child(body)
            }))
    }

    fn content(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        if self.serving.is_empty() {
            let body = Some(copy::NO_SOURCE_BODY.to_owned());
            return self
                .frame(copy::NO_SOURCE, body, palette.line, cx)
                .children(self.set_up(Obstacle::NoProvider, cx));
        }
        let options = match &self.options {
            Some(options) if options.is_empty() => {
                return self.frame(copy::ALL_LINKED, None, palette.line, cx);
            }
            Some(options) => options.as_slice(),
            None => &[],
        };
        // Com um só não há o que escolher.
        let choice = (options.len() > 1).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_1p5()
                .children(options.iter().enumerate().map(|(index, provider)| {
                    let on = index == self.chosen;
                    chip(("provider", index), provider.name.clone(), on, true, cx)
                        .h_8()
                        .px_2p5()
                        .text_size(px(12.))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)))
                }))
        });
        let credit = self.answer.as_ref();
        let credit = credit.and_then(|(_, results)| results.provider.attribution.clone());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Input::new(&self.term)
                    .id("link-search")
                    .aria_label(copy::SEARCH),
            )
            .children(choice)
            .children(credit.map(|credit| {
                div()
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .child(credit)
            }))
            .when(self.failed, |this| {
                this.child(
                    div()
                        .id("link-error")
                        .role(Role::Alert)
                        .aria_label(copy::LINK_FAILED)
                        .text_size(px(12.))
                        .text_color(palette.danger)
                        .child(copy::LINK_FAILED)
                        .test_support(),
                )
            })
            .child(self.results(cx))
    }
}

impl Render for LinkSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.covers.update(cx, |covers, cx| {
            let results = self.answer.iter().flat_map(|(_, answer)| &answer.results);
            let art = results.enumerate();
            let art = art.filter_map(|(index, found)| Some((index as i64, found.art.as_deref()?)));
            covers.hold(art, COVER, window, cx);
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .pb_4()
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(cx.palette().muted)
                    .child(copy::link_body(&self.title)),
            )
            .child(self.content(cx))
    }
}
