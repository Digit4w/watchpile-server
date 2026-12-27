//! O que o provedor diz de uma obra, e o pedaço da página que sai só dele: as
//! temporadas, os episódios e as outras obras. É o mesmo para a obra da biblioteca e
//! para a que ainda não está nela.
use super::related::Related;
use super::units::{self, Units};
use crate::art::Covers;
use crate::client::{Client, Failure, Source};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use watchpile_server::api::{Details, MediaType, Relation};

/// O provedor pode levar segundos, e aí a página diz que espera.
const SLOW_AFTER: Duration = Duration::from_millis(200);

pub enum Event {
    /// Mover o contador, este tanto.
    Advance(i64),
    Open(Box<Relation>),
    SignedOut,
}

/// O que a pessoa já registrou da obra.
pub struct Mine {
    pub progress: i64,
    pub total: Option<i64>,
}

pub struct Catalog {
    pub(super) client: Client,
    pub(super) source: Source,
    pub(super) info: Option<MediaType>,
    /// `None` na obra que não está na biblioteca.
    pub(super) mine: Option<Mine>,
    pub(super) details: Option<Details>,
    pub(super) failure: Option<Failure>,
    /// O provedor ainda não respondeu.
    pub(super) waiting: bool,
    /// E já passou do tempo em que isso não se nota.
    pub(super) slow: bool,
    loading: Task<()>,
    /// A temporada aberta. `None` na obra que não se divide.
    pub(super) group: Option<i64>,
    pub(super) units: Units,
    pub(super) units_task: Task<()>,
    pub(super) units_top: Rc<Cell<Pixels>>,
    pub(super) related: Vec<Related>,
    pub(super) group_art: Entity<Covers>,
    pub(super) unit_art: Entity<Covers>,
    pub(super) related_art: Entity<Covers>,
    /// A rolagem da página inteira, que é de quem a desenha.
    pub(super) scroll: ScrollHandle,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Event> for Catalog {}

impl Catalog {
    pub fn new(
        client: Client,
        source: Source,
        info: Option<MediaType>,
        scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let art = [(); 3].map(|()| cx.new(|_| Covers::new(client.clone())));
        let subscriptions = art
            .each_ref()
            .map(|covers| cx.observe(covers, |_, _, cx| cx.notify()));
        let [group_art, unit_art, related_art] = art;
        Self {
            client,
            source,
            info,
            mine: None,
            details: None,
            failure: None,
            waiting: false,
            slow: false,
            loading: Task::ready(()),
            group: None,
            units: Units::Loading,
            units_task: Task::ready(()),
            units_top: Rc::default(),
            related: Vec::new(),
            group_art,
            unit_art,
            related_art,
            scroll,
            _subscriptions: subscriptions,
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.waiting = true;
        self.failure = None;
        let (client, source) = (self.client.clone(), self.source.clone());
        let asking = cx.background_spawn(async move { client.details(&source) });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW_AFTER).await;
            this.update(cx, |this, cx| {
                this.slow = this.waiting;
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.loading = cx.spawn(async move |this, cx| {
            let details = asking.await;
            this.update(cx, |this, cx| {
                (this.waiting, this.slow) = (false, false);
                match details {
                    Ok(details) => this.show(details, cx),
                    Err(failure) => {
                        Self::failed(&failure, cx);
                        this.failure = Some(failure);
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Esquece o que o provedor disse: a obra não fala mais dele.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.rest(cx);
        (self.waiting, self.slow) = (false, false);
        self.loading = Task::ready(());
        self.units_task = Task::ready(());
        self.units = Units::Loading;
        self.group = None;
        self.details = None;
        self.failure = None;
        self.related.clear();
        cx.notify();
    }

    fn show(&mut self, mut details: Details, cx: &mut Context<Self>) {
        if details.has_units {
            // Relida, a obra continua na temporada que estava aberta.
            let groups = &details.unit_groups;
            let open = groups.iter().any(|group| Some(group.number) == self.group);
            let group = if open {
                self.group
            } else {
                units::first(groups)
            };
            self.load_units(group, cx);
        }
        self.related = Related::of(&mut details);
        self.details = Some(details);
    }

    /// A pessoa voltou a esta página: a obra pode ter entrado na biblioteca, ou saído.
    pub fn recheck(&mut self, cx: &mut Context<Self>) {
        if self.details.is_none() {
            return;
        }
        let (client, source) = (self.client.clone(), self.source.clone());
        let asking = cx.background_spawn(async move { client.details(&source) });
        cx.spawn(async move |this, cx| {
            let fresh = asking.await;
            this.update(cx, |this, cx| {
                if let (Ok(fresh), Some(details)) = (fresh, &mut this.details) {
                    details.owned_entry_id = fresh.owned_entry_id;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Fora da tela não se segura imagem.
    pub fn rest(&self, cx: &mut App) {
        for covers in [&self.group_art, &self.unit_art, &self.related_art] {
            covers.update(cx, |covers, cx| covers.release(cx));
        }
    }

    /// O total que se mostra: o da pessoa, ou o que o provedor diz.
    pub fn total(&self) -> Option<i64> {
        let ours = self.mine.as_ref().and_then(|mine| mine.total);
        ours.or_else(|| self.details.as_ref()?.total)
    }

    /// A obra de uma parte só não tem o que contar, seja de que tipo for.
    pub fn counts(&self) -> bool {
        let info = self.info.as_ref();
        info.is_some_and(|info| info.counts_progress) && self.total() != Some(1)
    }

    pub(super) fn failed(failure: &Failure, cx: &mut Context<Self>) {
        if matches!(failure, Failure::Refused(401)) {
            cx.emit(Event::SignedOut);
        }
    }
}

impl Render for Catalog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_8()
            .children(self.groups(window, cx))
            .children(self.units(window, cx))
            // Por último: são caminhos para fora desta obra.
            .children(self.related(window, cx))
    }
}
