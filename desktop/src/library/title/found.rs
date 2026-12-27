//! `/search/:provider/:id`: uma obra do catálogo de um provedor. A página é a mesma,
//! e onde a da biblioteca mostra o que a pessoa registrou, esta oferece adicionar.
use super::catalog::{self, Catalog};
use super::parts::{
    COVER, Header, back, columns, header, known, links, page, score_box, scores, small,
};
use crate::art::Covers;
use crate::client::{Client, Failure, Source};
use crate::copy::{error, title as copy};
use crate::library::entry::cover;
use crate::library::form::{self, Picked, Subject};
use crate::library::piles::PilePicker;
use crate::theme::{ActivePalette as _, RADIUS_LG};
use crate::widgets::notice;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon};
use gpui_kit::*;
use watchpile_server::api::{Entry, MediaType, Relation, Status};

/// Quem trouxe até aqui já mostrava uma capa. Ela fica até a do detalhe chegar.
const FIRST_COVER: i64 = 0;
const OWN_COVER: i64 = 1;

pub enum Event {
    Closed,
    /// Entrou na biblioteca, e a página dela toma o lugar desta.
    Added(Box<Entry>),
    /// Já estava na biblioteca.
    Owned(Box<Entry>),
    Related(Box<Relation>),
    SignedOut,
}

pub struct Found {
    client: Client,
    /// O que quem trouxe até aqui já sabia da obra.
    known: Relation,
    types: Vec<MediaType>,
    catalog: Entity<Catalog>,
    covers: Entity<Covers>,
    /// Buscando a obra da biblioteca.
    opening: bool,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Event> for Found {}

impl Found {
    pub fn new(
        client: Client,
        known: Relation,
        types: Vec<MediaType>,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll = ScrollHandle::new();
        let info = types.iter().find(|info| info.slug == known.media_type);
        let info = info.cloned();
        let source = Source::Provider(known.clone());
        let catalog = cx.new(|cx| Catalog::new(client.clone(), source, info, scroll.clone(), cx));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe(&catalog, |_, _, cx| cx.notify()),
            cx.subscribe(&catalog, |_, _, event, cx| match event {
                // Sem contador não há o que mover.
                catalog::Event::Advance(_) => {}
                catalog::Event::Open(title) => cx.emit(Event::Related(title.clone())),
                catalog::Event::SignedOut => cx.emit(Event::SignedOut),
            }),
        ];
        catalog.update(cx, |catalog, cx| catalog.load(cx));
        Self {
            client,
            known,
            types,
            catalog,
            covers,
            opening: false,
            scroll,
            _subscriptions: subscriptions,
        }
    }

    pub fn rest(&self, cx: &mut App) {
        self.covers.update(cx, |covers, cx| covers.release(cx));
        self.catalog.update(cx, |catalog, cx| catalog.rest(cx));
    }

    pub fn resume(&self, cx: &mut App) {
        self.catalog.update(cx, |catalog, cx| catalog.recheck(cx));
    }

    fn info(&self) -> Option<&MediaType> {
        let slug = &self.known.media_type;
        self.types.iter().find(|info| info.slug == *slug)
    }

    fn image(&self, cx: &App) -> Option<std::sync::Arc<RenderImage>> {
        let covers = self.covers.read(cx);
        covers
            .image(OWN_COVER)
            .or_else(|| covers.image(FIRST_COVER))
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(details) = &self.catalog.read(cx).details else {
            return;
        };
        let picked = Picked {
            provider: self.known.provider.clone(),
            provider_name: details.provider.name.clone(),
            external_id: self.known.external_id.clone(),
            media_type: self.known.media_type.clone(),
            title: details.title.clone(),
            year: details.year,
            synopsis: details.synopsis.clone(),
            total: details.total,
            image: self.image(cx),
        };
        let client = self.client.clone();
        let subject = Subject::New {
            status: Status::Watching,
            piles: cx.new(|cx| PilePicker::field(client.clone(), None, window, cx)),
            picked: Some(Box::new(picked)),
        };
        let types = self.types.clone();
        form::open(client, subject, types, window, cx, |_, added, _, cx| {
            cx.emit(Event::Added(Box::new(added)));
        });
    }

    fn open_owned(&mut self, id: i64, cx: &mut Context<Self>) {
        self.opening = true;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.entry(id) });
        cx.spawn(async move |this, cx| {
            let entry = asking.await;
            this.update(cx, |this, cx| {
                this.opening = false;
                match entry {
                    Ok(entry) => cx.emit(Event::Owned(Box::new(entry))),
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    // Foi apagada enquanto esta página estava aberta.
                    Err(_) => this.resume(cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn column(&self, cx: &mut Context<Self>) -> Div {
        let image = self.image(cx);
        let details = self.catalog.read(cx).details.as_ref();
        let facts = details.and_then(|details| known(details, self.info(), cx));
        let links = details.and_then(|details| links(details, cx));
        // Sem a resposta não se sabe se a obra já está na biblioteca.
        let action = details.map(|details| match details.owned_entry_id {
            None => div().child(
                Button::new("add-title")
                    .primary()
                    .w_full()
                    .h_10()
                    .label(copy::found::ADD)
                    .icon(Icon::empty().path("icons/plus.svg"))
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            ),
            Some(id) => div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    Button::new("open-owned")
                        .outline()
                        .w_full()
                        .h_10()
                        .disabled(self.opening)
                        .label(copy::found::OWNED)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_owned(id, cx))),
                )
                .child(small(copy::found::OWNED_HINT, cx).line_height(px(18.))),
        });
        let title = details.map_or(&self.known.title, |details| &details.title);
        let cover = cover(title, image, COVER, RADIUS_LG, 30., cx);
        div()
            .child(cover)
            .children(action)
            .children(facts)
            .children(links)
    }

    fn about(&self, cx: &mut Context<Self>) -> Div {
        let catalog = self.catalog.read(cx);
        let details = catalog.details.as_ref();
        let title = details.map_or(&self.known.title, |details| &details.title);
        let header = header(
            Header {
                title: title.clone(),
                info: self.info(),
                details,
                slow: catalog.slow,
                settled: !catalog.waiting,
                actions: None,
            },
            cx,
        );
        let score = details.map(|details| {
            let hint = if details.owned_entry_id.is_some() {
                copy::found::OWNED_SCORE_HINT
            } else {
                copy::found::ADD_HINT
            };
            let empty = div()
                .text_color(cx.palette().faint)
                .child(copy::SCORE_EMPTY);
            let hint = small(hint, cx).into_any_element();
            scores(
                score_box(copy::YOUR_SCORE, empty, Some(hint), cx),
                Some(details),
                cx,
            )
        });
        div()
            .children(header)
            .children(score)
            .child(self.catalog.clone())
    }

    /// O provedor respondeu que não, ou não respondeu.
    fn refusal(&self, cx: &mut Context<Self>) -> Option<Div> {
        let failure = self.catalog.read(cx).failure.as_ref()?;
        // O que não existe no catálogo não passa a existir na segunda vez.
        let missing = matches!(failure, Failure::Refused(404));
        let (title, body) = match failure {
            Failure::Refused(404) => copy::found::NOT_THERE,
            Failure::Unavailable(reason) => copy::found::unavailable(*reason),
            Failure::Refused(_) | Failure::Broken(_) => copy::found::BROKEN,
        };
        let retry = (!missing).then(|| {
            Button::new("retry")
                .outline()
                .label(error::RETRY)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.catalog.update(cx, |catalog, cx| catalog.load(cx));
                }))
        });
        Some(notice(title, body, cx.palette().line, cx).children(retry))
    }
}

impl Render for Found {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let back = back(cx).on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Closed)));
        if let Some(refusal) = self.refusal(cx) {
            return page(&self.scroll, back, refusal);
        }
        let first = self.known.art.clone();
        let own = self.catalog.read(cx).details.as_ref();
        let own = own.and_then(|details| details.art.clone());
        self.covers.update(cx, |covers, cx| {
            let own = own.filter(|own| Some(own) != first.as_ref());
            let first = first.filter(|_| own.is_none() || covers.image(OWN_COVER).is_none());
            let art = [(FIRST_COVER, &first), (OWN_COVER, &own)];
            let art = art.map(|(key, art)| Some((key, art.as_deref()?)));
            covers.hold(art.into_iter().flatten(), COVER, window, cx);
        });
        page(&self.scroll, back, columns(self.column(cx), self.about(cx)))
    }
}
