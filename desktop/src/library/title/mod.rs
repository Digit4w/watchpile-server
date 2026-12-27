//! `/library/:id`: uma obra da biblioteca. O que é da pessoa vem do banco e já está
//! na tela quando ela abre. O que é do provedor chega depois.
mod catalog;
pub mod found;
mod link;
pub mod parts;
mod related;
mod sources;
mod units;
mod view;

use super::actions::{Pick, progress_delta};
use super::form::{self, Subject};
use super::piles::PilePicker;
use crate::art::Covers;
use crate::client::{Client, Failure, Result, Source};
use crate::copy::title as copy;
use crate::settings::Section;
use catalog::{Catalog, Mine};
pub use found::Found;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
pub use related::{CardLook, catalog_card};
use sources::Sources;
use std::time::Duration;
use watchpile_server::api::{Entry, History, Link, MediaType, Relation, Status};

/// Quanto a nota espera depois da última tecla antes de se gravar.
const NOTES_AFTER: Duration = Duration::from_millis(600);

/// A capa do provedor que se está vendo. As obras contam a partir do 1.
const PREVIEW_COVER: i64 = 0;

const PROGRESS: usize = 0;
const RATING: usize = 1;
const HOURS: usize = 2;
const MINUTES: usize = 3;

/// O que a biblioteca, que continua aberta atrás, precisa saber.
pub enum Event {
    Closed,
    /// Direto para a lista, sem passar pelas páginas de trás.
    Home,
    Changed(Box<Entry>),
    /// O provedor mandou outra capa.
    Cover(i64),
    Removed(i64),
    /// Outra obra do catálogo de onde esta veio.
    Related(Box<Relation>),
    /// Outra obra da biblioteca.
    Owned(Box<Entry>),
    /// Ir resolver nas configurações.
    SetUp(Section),
    SignedOut,
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Menu,
    Piles,
    Confirm,
}

#[derive(Clone, Copy, PartialEq)]
enum Notes {
    Saved,
    Saving,
    Failed,
}

/// Um catálogo, e a escuta dele.
struct Heard {
    catalog: Entity<Catalog>,
    _subscriptions: [Subscription; 2],
}

/// A obra vista por outro provedor, sem nada gravado.
struct Preview {
    link: Link,
    heard: Heard,
    saving: bool,
    failed: bool,
}

pub struct Title {
    client: Client,
    entry: Entry,
    types: Vec<MediaType>,
    /// A obra foi apagada em outro lugar.
    gone: bool,
    /// Ela já foi mexida aqui, e a leitura que ainda está no ar ficou velha.
    touched: bool,
    /// Quantas escritas ainda não voltaram.
    writing: usize,
    /// O catálogo de quem a obra fala.
    own: Heard,
    preview: Option<Preview>,
    sources: Entity<Sources>,
    /// A capa que já se via, até a da obra chegar do provedor novo.
    stand_in: Option<String>,
    history: Option<History>,
    covers: Entity<Covers>,
    piles: Entity<PilePicker>,
    progress: Entity<InputState>,
    rating: Entity<InputState>,
    hours: Entity<InputState>,
    minutes: Entity<InputState>,
    notes: Entity<TextareaState>,
    noting: bool,
    notes_state: Notes,
    notes_task: Task<()>,
    panel: Option<Panel>,
    menu_piles: Option<Entity<PilePicker>>,
    refreshing: bool,
    removing: bool,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Event> for Title {}

impl Title {
    pub fn new(
        client: Client,
        is_admin: bool,
        entry: Entry,
        types: Vec<MediaType>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let covers = cx.new(|_| Covers::new(client.clone()));
        let scroll = ScrollHandle::new();
        let info = types.iter().find(|info| info.slug == entry.media_type);
        let own = Heard::new(
            &client,
            Source::Entry(entry.id),
            info.cloned(),
            &scroll,
            window,
            cx,
        );
        let sources =
            cx.new(|cx| Sources::new(client.clone(), is_admin, entry.clone(), info.cloned(), cx));
        let piles = cx.new(|cx| PilePicker::field(client.clone(), Some(entry.id), window, cx));
        let digits = |cx: &mut Context<Self>, window: &mut Window, hint: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .validate(|text, _| text.bytes().all(|byte| byte.is_ascii_digit()))
            })
        };
        let [progress, hours, minutes] = [(); 3].map(|()| digits(cx, window, "0"));
        let rating = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(copy::SCORE_EMPTY)
                .validate(|text, _| {
                    let part = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'.' | b',');
                    text.bytes().all(part)
                })
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .default_value(entry.notes.clone().unwrap_or_default())
                .placeholder(copy::NOTES_PLACEHOLDER)
        });
        let mut subscriptions = vec![
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe(&sources, |_, _, cx| cx.notify()),
            cx.subscribe_in(&sources, window, |this, _, event, window, cx| match event {
                sources::Event::Preview(link) => this.look(link.clone(), window, cx),
                sources::Event::Moved => this.moved(window, cx),
                sources::Event::Owned(entry) => cx.emit(Event::Owned(entry.clone())),
                sources::Event::SetUp(section) => cx.emit(Event::SetUp(*section)),
                sources::Event::SignedOut => cx.emit(Event::SignedOut),
            }),
            cx.subscribe_in(&notes, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.note_later(window, cx);
                }
            }),
        ];
        type Commit = fn(&mut Title, &mut Window, &mut Context<Title>);
        let fields: [(&Entity<InputState>, Commit); 4] = [
            (&progress, Self::commit_progress),
            (&rating, Self::commit_rating),
            (&hours, Self::commit_time),
            (&minutes, Self::commit_time),
        ];
        for (input, commit) in fields {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => commit(this, window, cx),
                    InputEvent::Change | InputEvent::Focus => cx.notify(),
                },
            ));
        }
        let mut this = Self {
            client,
            noting: entry.notes.is_some(),
            entry,
            types,
            gone: false,
            touched: false,
            writing: 0,
            history: None,
            covers,
            own,
            preview: None,
            sources,
            stand_in: None,
            piles,
            progress,
            rating,
            hours,
            minutes,
            notes,
            notes_state: Notes::Saved,
            notes_task: Task::ready(()),
            panel: None,
            menu_piles: None,
            refreshing: false,
            removing: false,
            scroll,
            _subscriptions: subscriptions,
        };
        this.share(cx);
        this.fill(PROGRESS..=MINUTES, window, cx);
        this.load(window, cx);
        this.load_details(cx);
        this
    }

    fn info(&self) -> Option<&MediaType> {
        let slug = &self.entry.media_type;
        self.types.iter().find(|info| info.slug == *slug)
    }

    /// O catálogo que está na tela.
    fn catalog(&self) -> &Entity<Catalog> {
        let preview = self.preview.as_ref();
        &preview.map_or(&self.own, |preview| &preview.heard).catalog
    }

    fn total(&self, cx: &App) -> Option<i64> {
        self.catalog().read(cx).total()
    }

    fn counts(&self, cx: &App) -> bool {
        self.catalog().read(cx).counts()
    }

    /// O catálogo mostra nos episódios até onde a pessoa foi.
    fn share(&self, cx: &mut Context<Self>) {
        let preview = self.preview.iter().map(|preview| &preview.heard);
        for heard in preview.chain([&self.own]) {
            let mine = Mine {
                progress: self.entry.progress,
                total: self.entry.total,
            };
            heard
                .catalog
                .update(cx, |catalog, _| catalog.mine = Some(mine));
        }
    }

    /// Volta a mostrar o que a obra tem, só nestes campos: nos outros a pessoa pode
    /// estar digitando.
    fn fill(
        &self,
        fields: impl IntoIterator<Item = usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inputs = [&self.progress, &self.rating, &self.hours, &self.minutes];
        let mut values = shown(&self.entry);
        for field in fields {
            let value = std::mem::take(&mut values[field]);
            if *inputs[field].read(cx).value() != value {
                inputs[field].update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// Lê a obra de novo. A que está na tela veio de uma lista que pode ser antiga.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (client, id) = (self.client.clone(), self.entry.id);
        self.touched = false;
        let asking = cx.background_spawn(async move { (client.entry(id), client.history(id)) });
        cx.spawn_in(window, async move |this, cx| {
            let (entry, history) = asking.await;
            this.update_in(cx, |this, window, cx| {
                this.history = history.ok();
                match entry {
                    Ok(entry) if !this.touched => {
                        // A nota lida só entra se ninguém começou a escrever.
                        let fresh = entry.notes.clone().unwrap_or_default();
                        let ours = this.entry.notes.as_deref().unwrap_or_default();
                        let typed = this.notes.read(cx).value();
                        if *typed == *ours && *typed != fresh {
                            this.noting = true;
                            this.notes
                                .update(cx, |notes, cx| notes.set_value(fresh, window, cx));
                        }
                        this.set(entry, window, cx);
                    }
                    Ok(_) => {}
                    Err(Failure::Refused(404)) => {
                        this.gone = true;
                        cx.emit(Event::Removed(id));
                    }
                    Err(failure) => Self::failed(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.entry, entry);
        self.share(cx);
        let (before, now) = (shown(&before), shown(&self.entry));
        let changed = (0..now.len()).filter(|field| before[*field] != now[*field]);
        self.fill(changed, window, cx);
        cx.emit(Event::Changed(Box::new(self.entry.clone())));
        cx.notify();
    }

    fn load_history(&self, cx: &mut Context<Self>) {
        let (client, id) = (self.client.clone(), self.entry.id);
        let asking = cx.background_spawn(async move { client.history(id) });
        cx.spawn(async move |this, cx| {
            if let Ok(history) = asking.await {
                this.update(cx, |this, cx| {
                    this.history = Some(history);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Obra sem vínculo não tem o que perguntar a ninguém.
    fn load_details(&self, cx: &mut Context<Self>) {
        if self.entry.art.is_some() {
            self.own.catalog.update(cx, |catalog, cx| catalog.load(cx));
        }
    }

    /// Mostra a obra pelo outro provedor. O que a pessoa registrou continua valendo, e
    /// nada se grava.
    fn look(&mut self, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        let source = Source::Provider(Relation {
            kind: None,
            provider: link.provider.slug.clone(),
            external_id: link.external_id.clone(),
            media_type: self.entry.media_type.clone(),
            title: self.entry.title.clone(),
            year: None,
            art: None,
        });
        let info = self.info().cloned();
        let heard = Heard::new(&self.client, source, info, &self.scroll, window, cx);
        heard.catalog.update(cx, |catalog, cx| catalog.load(cx));
        self.own.catalog.update(cx, |catalog, cx| catalog.rest(cx));
        self.sources.update(cx, |sources, cx| {
            sources.previewing = Some(link.provider.slug.clone());
            cx.notify();
        });
        self.preview = Some(Preview {
            link,
            heard,
            saving: false,
            failed: false,
        });
        self.share(cx);
        cx.notify();
    }

    /// Sai da prévia, e devolve o que ela mostrava.
    fn look_away(&mut self, cx: &mut Context<Self>) -> Option<Preview> {
        self.sources.update(cx, |sources, cx| {
            sources.previewing = None;
            cx.notify();
        });
        cx.notify();
        self.preview.take()
    }

    fn cancel_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.look_away(cx) {
            preview
                .heard
                .catalog
                .update(cx, |catalog, cx| catalog.rest(cx));
        }
    }

    /// A obra passa a falar do provedor que está na tela.
    fn use_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        (preview.saving, preview.failed) = (true, false);
        let (client, id) = (self.client.clone(), self.entry.id);
        let provider = preview.link.provider.slug.clone();
        let saving = cx.background_spawn(async move { client.set_source(id, &provider) });
        cx.spawn_in(window, async move |this, cx| {
            let links = saving.await;
            this.update_in(cx, |this, window, cx| match links {
                Ok(links) => {
                    this.sources
                        .update(cx, |sources, cx| sources.set(links, cx));
                    this.settle(window, cx);
                }
                Err(failure) => {
                    Self::failed(&failure, cx);
                    if let Some(preview) = &mut this.preview {
                        (preview.saving, preview.failed) = (false, true);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// O que já estava na tela fica: buscar tudo de novo só faria a página piscar.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.look_away(cx) else {
            return;
        };
        let id = self.entry.id;
        let left = std::mem::replace(&mut self.own, preview.heard);
        left.catalog.update(cx, |catalog, cx| catalog.rest(cx));
        self.stand_in = self.own.catalog.update(cx, |catalog, cx| {
            catalog.source = Source::Entry(id);
            if catalog.details.is_none() {
                catalog.load(cx);
            }
            catalog.details.as_ref()?.art.clone()
        });
        self.new_cover(cx);
        self.load(window, cx);
    }

    fn new_cover(&mut self, cx: &mut Context<Self>) {
        let id = self.entry.id;
        self.covers.update(cx, |covers, cx| covers.forget(id, cx));
        cx.emit(Event::Cover(id));
    }

    /// A obra ganhou o primeiro vínculo, ou perdeu aquele de que ela falava.
    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let linked = self.sources.read(cx).linked();
        self.stand_in = None;
        self.own.catalog.update(cx, |catalog, cx| {
            catalog.clear(cx);
            if linked {
                catalog.load(cx);
            }
        });
        self.new_cover(cx);
        self.load(window, cx);
    }

    fn failed(failure: &Failure, cx: &mut Context<Self>) {
        if matches!(failure, Failure::Refused(401)) {
            cx.emit(Event::SignedOut);
        }
    }

    /// Muda a obra na tela já, e grava. Se o servidor recusar, volta a valer o que
    /// ele tem.
    fn write(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Entry),
        request: impl FnOnce(Client, i64) -> Result<Entry> + Send + 'static,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let mut entry = self.entry.clone();
        change(&mut entry);
        self.set(entry, window, cx);
        self.touched = true;
        self.writing += 1;
        let (client, id) = (self.client.clone(), self.entry.id);
        let writing = cx.background_spawn(async move { request(client, id) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = writing.await;
            this.update_in(cx, |this, window, cx| {
                this.writing -= 1;
                match answer {
                    Ok(saved) => {
                        // Com outra escrita no ar, esta resposta já é passado.
                        if this.writing == 0 {
                            this.set(saved, window, cx);
                        }
                        then(this, window, cx);
                    }
                    Err(failure) => {
                        Self::failed(&failure, cx);
                        this.load(window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn advance(&mut self, delta: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.write(
            window,
            cx,
            |entry| entry.progress += delta,
            move |client, id| client.add_progress(id, delta),
            |this, _, cx| this.load_history(cx),
        );
    }

    fn commit_progress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.progress.read(cx).value();
        match progress_delta(&typed, self.entry.progress, self.total(cx)) {
            Some(delta) => self.advance(delta, window, cx),
            None => self.fill([PROGRESS], window, cx),
        }
    }

    fn set_status(&mut self, status: Status, window: &mut Window, cx: &mut Context<Self>) {
        self.write(
            window,
            cx,
            |entry| entry.status = status,
            move |client, id| client.set_status(id, status),
            // Uma pilha pode soltar sozinha a obra que termina.
            |this, window, cx| this.piles.update(cx, |piles, cx| piles.load(window, cx)),
        );
    }

    fn commit_rating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match rating_of(&self.rating.read(cx).value()) {
            Some(rating) if rating != self.entry.rating => self.set_rating(rating, window, cx),
            _ => self.fill([RATING], window, cx),
        }
    }

    fn set_rating(&mut self, rating: Option<f64>, window: &mut Window, cx: &mut Context<Self>) {
        self.write(
            window,
            cx,
            |entry| entry.rating = rating,
            move |client, id| client.edit(id, serde_json::json!({ "rating": rating })),
            |_, _, _| {},
        );
    }

    /// Horas e minutos são um valor só: passar de um campo ao outro não grava.
    fn commit_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |this, window, cx| {
            let [hours, minutes] = [&this.hours, &this.minutes].map(|input| input.read(cx));
            let inside = |input: &InputState| input.focus_handle(cx).is_focused(window);
            if inside(hours) || inside(minutes) {
                return;
            }
            match minutes_of(&hours.value(), &minutes.value()) {
                Some(spent) if spent != this.entry.time_spent => this.write(
                    window,
                    cx,
                    |entry| entry.time_spent = spent,
                    move |client, id| client.edit(id, serde_json::json!({ "timeSpent": spent })),
                    |_, _, _| {},
                ),
                _ => this.fill([HOURS, MINUTES], window, cx),
            }
        });
    }

    fn note_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notes_state = Notes::Saving;
        self.notes_task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(NOTES_AFTER).await;
            this.update(cx, |this, cx| this.save_notes(cx)).ok();
        });
        cx.notify();
    }

    /// Falhou, o texto fica: é a única cópia dele.
    fn save_notes(&mut self, cx: &mut Context<Self>) {
        let typed = Some(self.notes.read(cx).value().to_string()).filter(|text| !text.is_empty());
        if typed == self.entry.notes {
            self.notes_state = Notes::Saved;
            return cx.notify();
        }
        self.touched = true;
        self.writing += 1;
        let (client, id, notes) = (self.client.clone(), self.entry.id, typed.clone());
        let writing =
            cx.background_spawn(
                async move { client.edit(id, serde_json::json!({ "notes": notes })) },
            );
        cx.spawn(async move |this, cx| {
            let answer = writing.await;
            this.update(cx, |this, cx| {
                this.writing -= 1;
                match answer {
                    Ok(_) => {
                        let current = this.notes.read(cx).value();
                        if *current == *typed.as_deref().unwrap_or_default() {
                            this.notes_state = Notes::Saved;
                        }
                        this.entry.notes = typed;
                        cx.emit(Event::Changed(Box::new(this.entry.clone())));
                    }
                    Err(failure) => {
                        this.notes_state = Notes::Failed;
                        Self::failed(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A página saiu da frente. Quem sai logo depois de escrever não perde a nota.
    pub fn rest(&mut self, cx: &mut Context<Self>) {
        self.notes_task = Task::ready(());
        self.save_notes(cx);
        self.covers.update(cx, |covers, cx| covers.release(cx));
        for heard in self
            .preview
            .iter()
            .map(|preview| &preview.heard)
            .chain([&self.own])
        {
            heard.catalog.update(cx, |catalog, cx| catalog.rest(cx));
        }
    }

    /// E voltou: a obra pode ter mudado em outra.
    pub fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load(window, cx);
        self.sources.update(cx, |sources, cx| sources.load(cx));
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.notes_task = Task::ready(());
        self.save_notes(cx);
        // Quando a resposta chegar esta tela já se foi, então a lista sabe agora.
        let typed = self.notes.read(cx).value().to_string();
        self.entry.notes = Some(typed).filter(|text| !text.is_empty());
        cx.emit(Event::Changed(Box::new(self.entry.clone())));
        cx.emit(Event::Closed);
    }

    fn show(&mut self, panel: Option<Panel>, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(Panel::Piles) {
            // O que se marcou no menu aparece na coluna.
            self.piles.update(cx, |piles, cx| piles.load(window, cx));
        }
        self.panel = panel;
        self.menu_piles = (panel == Some(Panel::Piles)).then(|| {
            let (client, id) = (self.client.clone(), self.entry.id);
            cx.new(|cx| PilePicker::menu(client, id, window, cx))
        });
        cx.notify();
    }

    fn pick(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            Pick::Open | Pick::Reorder | Pick::Leave => {}
            Pick::Edit => {
                self.show(None, window, cx);
                let subject = Subject::existing(&self.entry);
                let (client, types) = (self.client.clone(), self.types.clone());
                form::open(
                    client,
                    subject,
                    types,
                    window,
                    cx,
                    |this, saved, window, cx| {
                        this.touched = true;
                        this.set(saved, window, cx);
                    },
                );
            }
            Pick::Piles => self.show(Some(Panel::Piles), window, cx),
            Pick::Refresh => self.refresh(window, cx),
            Pick::Remove => self.show(Some(Panel::Confirm), window, cx),
        }
    }

    /// Provedor fora do ar não muda a obra: ela fica como estava.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refreshing = true;
        let (client, id) = (self.client.clone(), self.entry.id);
        let asking = cx.background_spawn(async move { client.refresh(id) });
        cx.spawn_in(window, async move |this, cx| {
            let fresh = asking.await;
            this.update_in(cx, |this, window, cx| {
                this.refreshing = false;
                if fresh.is_ok() {
                    this.new_cover(cx);
                    this.load(window, cx);
                    this.load_details(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        self.removing = true;
        let (client, id) = (self.client.clone(), self.entry.id);
        let removing = cx.background_spawn(async move { client.remove(id) });
        cx.spawn(async move |this, cx| {
            let removed = removing.await;
            this.update(cx, |this, cx| {
                this.removing = false;
                match removed {
                    Ok(()) => {
                        cx.emit(Event::Removed(id));
                        cx.emit(Event::Closed);
                    }
                    Err(failure) => Self::failed(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Heard {
    fn new(
        client: &Client,
        source: Source,
        info: Option<MediaType>,
        scroll: &ScrollHandle,
        window: &Window,
        cx: &mut Context<Title>,
    ) -> Self {
        let catalog = cx.new(|cx| Catalog::new(client.clone(), source, info, scroll.clone(), cx));
        let subscriptions = [
            cx.observe(&catalog, |_, _, cx| cx.notify()),
            cx.subscribe_in(&catalog, window, |this, _, event, window, cx| match event {
                catalog::Event::Advance(delta) => this.advance(*delta, window, cx),
                catalog::Event::Open(title) => cx.emit(Event::Related(title.clone())),
                catalog::Event::SignedOut => cx.emit(Event::SignedOut),
            }),
        ];
        Self {
            catalog,
            _subscriptions: subscriptions,
        }
    }
}

/// O que cada campo mostra, na ordem de `PROGRESS` a `MINUTES`.
fn shown(entry: &Entry) -> [String; 4] {
    let rating = entry.rating.map(|rating| format!("{rating:.1}"));
    let part = |part: fn(i64) -> i64| entry.time_spent.map(|spent| part(spent).to_string());
    [
        entry.progress.to_string(),
        rating.unwrap_or_default(),
        part(|spent| spent / 60).unwrap_or_default(),
        part(|spent| spent % 60).unwrap_or_default(),
    ]
}

/// A nota digitada, com uma casa. `None` por fora é um número que não serve; por
/// dentro, é não ter nota.
fn rating_of(typed: &str) -> Option<Option<f64>> {
    let typed = typed.trim().replace(',', ".");
    if typed.is_empty() {
        return Some(None);
    }
    let value: f64 = typed.parse().ok()?;
    (0. ..=10.)
        .contains(&value)
        .then(|| Some((value * 10.).round() / 10.))
}

/// Os dois campos em minutos. `None` por fora é grande demais; por dentro, é vazio.
fn minutes_of(hours: &str, minutes: &str) -> Option<Option<i64>> {
    let part = |text: &str| match text {
        "" => Some(0),
        text => text.parse::<i64>().ok(),
    };
    if hours.is_empty() && minutes.is_empty() {
        return Some(None);
    }
    let whole = part(hours)?.checked_mul(60)?;
    Some(Some(whole.checked_add(part(minutes)?)?))
}

#[cfg(test)]
mod tests {
    use super::{minutes_of, rating_of};
    use core::prelude::v1::test;

    #[test]
    fn a_score_has_one_decimal_and_goes_to_ten() {
        assert_eq!(rating_of("8,25"), Some(Some(8.3)));
        assert_eq!(rating_of(" 10 "), Some(Some(10.)));
        assert_eq!(rating_of("0"), Some(Some(0.)));
        assert_eq!(rating_of(""), Some(None));
        for typed in ["10.1", ".", "1.2.3"] {
            assert_eq!(rating_of(typed), None, "{typed}");
        }
    }

    #[test]
    fn hours_and_minutes_are_one_number() {
        assert_eq!(minutes_of("38", "30"), Some(Some(2310)));
        assert_eq!(minutes_of("", "90"), Some(Some(90)));
        assert_eq!(minutes_of("0", ""), Some(Some(0)));
        assert_eq!(minutes_of("", ""), Some(None));
        assert_eq!(minutes_of("999999999999999999", ""), None);
    }
}
