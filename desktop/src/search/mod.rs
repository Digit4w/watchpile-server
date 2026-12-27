//! `/search`: procura uma obra no catálogo de um provedor. Uma busca é de um tipo, e um
//! provedor só responde.
mod answer;
mod field;
mod sources;

use crate::art::Covers;
use crate::client::{Client, Failure, Result};
use crate::library::form::{self, Subject};
use crate::library::piles::PilePicker;
use crate::library::shelf::Vocabulary;
use crate::prefs::Prefs;
use crate::settings::Section;
use crate::shell::SIDEBAR;
use crate::theme::ActivePalette as _;
use crate::widgets::{TYPING, patiently};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;
use sources::Sources;
use std::slice::from_ref;
use std::time::Duration;
use watchpile_server::api::{Entry, MediaType, Relation, Results, Status};

const PADDING: f32 = 32.;

pub enum Event {
    /// Ver a obra no provedor. Vão junto os tipos que ela pode ter.
    Open(Box<Relation>, Vec<MediaType>),
    /// Ver a que já é da pessoa.
    Owned(Box<Entry>, Vec<MediaType>),
    /// Uma obra digitada à mão entrou na biblioteca.
    Added,
    /// Procurar isto na biblioteca, ou só ir até ela.
    Library(String),
    /// Ir resolver nas configurações.
    SetUp(Section),
    SignedOut,
}

#[derive(Clone, PartialEq)]
struct Query {
    media_type: String,
    provider: String,
    term: String,
}

pub struct Search {
    client: Client,
    is_admin: bool,
    term: Entity<InputState>,
    /// O que o campo diz que procura.
    prompt: String,
    vocabulary: Vocabulary,
    sources: Sources,
    /// O tipo em que se procura. `None` até se saber quais existem.
    scope: Option<String>,
    /// De qual tipo o menu mostra as fontes.
    expanded: Option<String>,
    /// Fica na tela enquanto a próxima não chega.
    answer: Option<(Query, Results)>,
    failure: Option<Failure>,
    skeleton: bool,
    covers: Entity<Covers>,
    scroll: ScrollHandle,
    loading: Task<()>,
    searching: Task<()>,
    opening: Task<()>,
    saving: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<Event> for Search {}

impl Search {
    pub fn new(
        client: Client,
        is_admin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let term = cx.new(|cx| InputState::new(window, cx));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.subscribe(&term, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => this.search(TYPING, cx),
                InputEvent::PressEnter { .. } => this.search(Duration::ZERO, cx),
                // O contorno do campo é desenhado aqui.
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
            }),
        ];
        Self {
            client,
            is_admin,
            term,
            prompt: String::new(),
            vocabulary: Vocabulary::default(),
            sources: Sources::default(),
            scope: None,
            expanded: None,
            answer: None,
            failure: None,
            skeleton: false,
            covers,
            scroll: ScrollHandle::new(),
            loading: Task::ready(()),
            searching: Task::ready(()),
            opening: Task::ready(()),
            saving: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    /// A tela veio à frente. Os tipos e as fontes podem ter mudado, e o que se achou pode
    /// ter entrado na biblioteca.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move {
            Ok((Vocabulary::load(&client)?, Sources::load(&client)?))
        });
        self.loading = cx.spawn(async move |this, cx| {
            let answer: Result<_> = asking.await;
            this.update(cx, |this, cx| match answer {
                Ok((vocabulary, sources)) => {
                    (this.vocabulary, this.sources) = (vocabulary, sources);
                    let chosen = this.scope.take();
                    let known = |slug: &String| this.vocabulary.info(slug).is_some();
                    this.scope = chosen.filter(known).or_else(|| {
                        let remembered = Prefs::load(&this.client.data_dir).search_type;
                        let types = this.vocabulary.offered(&[]);
                        this.sources.opening(&types, remembered.as_deref())
                    });
                    this.search(Duration::ZERO, cx);
                }
                Err(failure) => this.fail(failure, cx),
            })
            .ok();
        });
    }

    /// A tela saiu da frente.
    pub fn rest(&self, cx: &mut Context<Self>) {
        self.covers.update(cx, |covers, cx| covers.release(cx));
    }

    fn fail(&mut self, failure: Failure, cx: &mut Context<Self>) {
        if matches!(failure, Failure::Refused(401)) {
            cx.emit(Event::SignedOut);
        }
        self.answer = None;
        self.failure = Some(failure);
        cx.notify();
    }

    fn info(&self) -> Option<&MediaType> {
        self.vocabulary.info(self.scope.as_ref()?)
    }

    /// Os tipos em que se pode procurar, com o de agora entre eles.
    fn offered(&self) -> Vec<MediaType> {
        self.vocabulary.offered(self.scope.as_slice())
    }

    fn typed(&self, cx: &App) -> String {
        self.term.read(cx).value().trim().to_owned()
    }

    /// `None` se não há o que procurar, ou onde.
    fn query(&self, cx: &App) -> Option<Query> {
        let info = self.info()?;
        let term = self.typed(cx);
        (!term.is_empty()).then_some(Query {
            media_type: info.slug.clone(),
            provider: self.sources.current(info)?.slug.clone(),
            term,
        })
    }

    fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.failure = None;
        cx.notify();
        let Some(query) = self.query(cx) else {
            self.answer = None;
            self.skeleton = false;
            self.searching = Task::ready(());
            return;
        };
        let client = self.client.clone();
        self.searching = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let asking = cx.background_spawn({
                let query = query.clone();
                async move { client.search(&query.media_type, &query.term, &query.provider) }
            });
            let first = |this: &Self, _: &App| this.answer.is_none();
            let results = patiently(&this, asking, first, |this| &mut this.skeleton, cx).await;
            this.update(cx, |this, cx| {
                match results {
                    Ok(results) => {
                        // Outra lista começa do topo.
                        if this
                            .answer
                            .as_ref()
                            .is_none_or(|(asked, _)| *asked != query)
                        {
                            this.scroll.set_offset(point(px(0.), px(0.)));
                        }
                        this.answer = Some((query, results));
                    }
                    Err(failure) => this.fail(failure, cx),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        if self.vocabulary.is_empty() {
            self.failure = None;
            self.load(cx);
            cx.notify();
        } else {
            self.search(Duration::ZERO, cx);
        }
    }

    fn set_scope(&mut self, media_type: &str, cx: &mut Context<Self>) {
        self.scope = Some(media_type.to_owned());
        Prefs::change(&self.client.data_dir, |prefs| {
            prefs.search_type = Some(media_type.to_owned());
        });
        self.search(Duration::ZERO, cx);
    }

    /// Vale já para esta busca, e fica na conta para as próximas deste tipo.
    fn set_source(&mut self, media_type: &str, provider: &str, cx: &mut Context<Self>) {
        self.sources.prefer(media_type, provider);
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        let client = self.client.clone();
        let (kind, chosen) = (media_type.to_owned(), provider.to_owned());
        self.saving = cx.spawn(async move |this, cx| {
            before.await;
            let saving =
                cx.background_spawn(async move { client.set_search_source(&kind, &chosen) });
            // Se não gravou, a escolha ainda vale enquanto o app estiver aberto.
            if let Err(Failure::Refused(401)) = saving.await {
                this.update(cx, |_, cx| cx.emit(Event::SignedOut)).ok();
            }
        });
        self.set_scope(media_type, cx);
    }

    fn open_owned(&mut self, id: i64, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.entry(id) });
        self.opening = cx.spawn(async move |this, cx| {
            let entry = asking.await;
            this.update(cx, |this, cx| match entry {
                Ok(entry) => {
                    let types = this.vocabulary.offered(from_ref(&entry.media_type));
                    cx.emit(Event::Owned(Box::new(entry), types));
                }
                Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                // Foi apagada enquanto a tela estava aberta.
                Err(_) => this.search(Duration::ZERO, cx),
            })
            .ok();
        });
    }

    /// Digitar a obra continua valendo quando o catálogo não a tem, ou não há catálogo.
    fn add_by_hand(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let subject = Subject::New {
            status: Status::Watching,
            piles: cx.new(|cx| PilePicker::field(client.clone(), None, window, cx)),
            picked: None,
        };
        let types = self.vocabulary.offered(&[]);
        form::open(client, subject, types, window, cx, |_, _, _, cx| {
            cx.emit(Event::Added);
        });
    }

    fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.
    }
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hold_covers(window, cx);
        let header = self.header(window, cx).px(px(PADDING));
        let content = self.content(window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                header
                    .flex_none()
                    .border_b_1()
                    .border_color(cx.palette().line),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("results")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(PADDING))
                            .pt_4()
                            .pb_8()
                            .children(self.strip(cx))
                            .children(content),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
    }
}
