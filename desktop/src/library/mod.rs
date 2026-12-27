//! `/library`: todas as obras de quem entrou.
mod actions;
mod entry;
mod fit;
mod form;
mod header;
mod piles;
pub mod title;

pub use title::Title;

use crate::art::Covers;
use crate::client::{Client, Failure, Filters, Result};
use crate::copy::{error, library as copy};
use crate::prefs::{Prefs, ViewMode};
use crate::shell::SIDEBAR;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::notice;
use actions::Open;
use entry::{EntryView, column_labels};
use fit::Grid;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use header::Axis;
use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;
use watchpile_server::api::{Entry, MediaType, Sort};

const PADDING: f32 = 32.;
/// Quanto a digitação espera antes de virar busca.
const TYPING: Duration = Duration::from_millis(250);
/// O esqueleto só aparece se a resposta demorar, e aí fica o bastante para ser visto.
const SKELETON_AFTER: Duration = Duration::from_millis(200);
const SKELETON_FOR: Duration = Duration::from_millis(300);

/// O que quem mostra as telas precisa saber.
pub enum Event {
    /// A sessão caiu enquanto a tela estava aberta.
    SignedOut,
    /// Alguém quer ver a obra. Vão junto os tipos que ela pode ter.
    Open(Box<Entry>, Vec<MediaType>),
}

pub struct Library {
    client: Client,
    search: Entity<InputState>,
    covers: Entity<Covers>,
    types: Vec<MediaType>,
    hidden: Vec<String>,
    filters: Filters,
    sort: Sort,
    prefs: Prefs,
    view: ViewMode,
    axis: Option<Axis>,
    /// `None` até a primeira resposta. Depois a lista anterior fica na tela
    /// enquanto a próxima não chega.
    entries: Option<Vec<Entry>>,
    total: Option<usize>,
    failed: bool,
    skeleton: bool,
    /// As obras com uma escrita no ar.
    saving: HashSet<i64>,
    /// As que estão sendo relidas no provedor, o que leva segundos.
    refreshing: HashSet<i64>,
    open: Option<Open>,
    scroll: UniformListScrollHandle,
    loading: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<Event> for Library {}

impl Library {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(copy::SEARCH));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                let text = search.read(cx).value();
                if matches!(event, InputEvent::Change) && this.filters.search != *text {
                    this.filters.search = text.to_string();
                    this.reload(TYPING, cx);
                }
            }),
            cx.observe(&covers, |_, _, cx| cx.notify()),
        ];
        let prefs = Prefs::load(&client.data_dir);
        let mut this = Self {
            client,
            search,
            covers,
            types: Vec::new(),
            hidden: Vec::new(),
            filters: Filters::default(),
            sort: Sort::default(),
            view: prefs.library_view,
            prefs,
            axis: None,
            entries: None,
            total: None,
            failed: false,
            skeleton: false,
            saving: HashSet::new(),
            refreshing: HashSet::new(),
            open: None,
            scroll: UniformListScrollHandle::new(),
            loading: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.reload(Duration::ZERO, cx);
        this
    }

    /// Pede a lista de novo. Guardar a tarefa no campo cancela a anterior: a
    /// resposta velha não disputa a tela com a nova.
    fn reload(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let (client, filters, sort) = (self.client.clone(), self.filters.clone(), self.sort);
        let vocabulary = self.types.is_empty();
        self.failed = false;
        self.open = None;
        self.loading = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let whole = !filters.any();
            let asking = cx.background_spawn(async move {
                let types = if vocabulary {
                    Some((client.media_types()?, client.visibility()?.hidden))
                } else {
                    None
                };
                Ok((types, client.entries(&filters, sort)?))
            });
            let skeleton = this
                .update(cx, |_, cx| {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(SKELETON_AFTER).await;
                        this.update(cx, |this, cx| {
                            this.skeleton = this.entries.is_none();
                            cx.notify();
                        })
                        .ok();
                        cx.background_executor().timer(SKELETON_FOR).await;
                    })
                })
                .ok();
            let answer: Result<_> = asking.await;
            if this.read_with(cx, |this, _| this.skeleton).unwrap_or(false)
                && let Some(skeleton) = skeleton
            {
                skeleton.await;
            }
            this.update(cx, |this, cx| {
                this.skeleton = false;
                match answer {
                    Ok((types, entries)) => {
                        if let Some((types, hidden)) = types {
                            (this.types, this.hidden) = (types, hidden);
                        }
                        if whole {
                            this.total = Some(entries.len());
                        }
                        this.entries = Some(entries);
                        this.failed = false;
                        // Outra lista começa do topo.
                        this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    }
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn filter(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Filters)) {
        change(&mut self.filters);
        self.reload(Duration::ZERO, cx);
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters = Filters::default();
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.reload(Duration::ZERO, cx);
    }

    fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.reload(Duration::ZERO, cx);
    }

    fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        self.view = view;
        self.prefs.library_view = view;
        self.prefs.save(&self.client.data_dir);
        self.scroll = UniformListScrollHandle::new();
        self.open = None;
        cx.notify();
    }

    /// Grava uma obra e troca a linha dela no lugar: a ordem só se refaz quando
    /// alguém pede outra lista.
    fn save(
        &mut self,
        id: i64,
        cx: &mut Context<Self>,
        write: impl FnOnce(Client) -> Result<Entry> + Send + 'static,
    ) {
        if !self.saving.insert(id) {
            return;
        }
        let client = self.client.clone();
        let writing = cx.background_spawn(async move { write(client) });
        cx.spawn(async move |this, cx| {
            let saved = writing.await;
            this.update(cx, |this, cx| {
                this.saving.remove(&id);
                match saved {
                    Ok(saved) => this.replace(saved, cx),
                    // O que está na tela não é o que o servidor tem.
                    Err(_) => this.reload(Duration::ZERO, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn replace(&mut self, saved: Entry, cx: &mut Context<Self>) {
        let mut entries = self.entries.iter_mut().flatten();
        if let Some(entry) = entries.find(|entry| entry.id == saved.id) {
            *entry = saved;
            cx.notify();
        }
    }

    fn visit(&mut self, id: i64, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(entry) = self.entry(id) {
            let types = self.offered(Some(&entry.media_type)).cloned().collect();
            cx.emit(Event::Open(Box::new(entry.clone()), types));
        }
        cx.notify();
    }

    /// A capa mudou no servidor.
    pub fn forget_cover(&mut self, id: i64, cx: &mut Context<Self>) {
        self.covers.update(cx, |covers, cx| covers.forget(id, cx));
    }

    /// Provedor fora do ar não muda a obra: ela fica como estava.
    fn refresh(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.refreshing.insert(id) {
            return;
        }
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.refresh(id) });
        cx.spawn(async move |this, cx| {
            let fresh = asking.await;
            this.update(cx, |this, cx| {
                this.refreshing.remove(&id);
                if let Ok(fresh) = fresh {
                    this.replace(fresh, cx);
                    this.forget_cover(id, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Tira a obra da lista sem pedir a lista de novo: o resto não se mexe.
    fn remove(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.saving.insert(id) {
            return;
        }
        let client = self.client.clone();
        let removing = cx.background_spawn(async move { client.remove(id) });
        cx.spawn(async move |this, cx| {
            let removed = removing.await;
            this.update(cx, |this, cx| {
                this.saving.remove(&id);
                if removed.is_err() {
                    return this.reload(Duration::ZERO, cx);
                }
                this.forget(id, cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// A obra deixou de existir.
    pub fn forget(&mut self, id: i64, cx: &mut Context<Self>) {
        self.open = None;
        self.total = self.total.map(|total| total.saturating_sub(1));
        if let Some(entries) = &mut self.entries {
            entries.retain(|entry| entry.id != id);
        }
        cx.notify();
    }

    fn info(&self, slug: &str) -> Option<&MediaType> {
        self.types.iter().find(|info| info.slug == slug)
    }

    /// Os tipos que esta pessoa vê. O que já está escolhido fica, mesmo escondido.
    fn offered<'a>(&'a self, chosen: Option<&'a str>) -> impl Iterator<Item = &'a MediaType> {
        let chosen = chosen.or(self.filters.media_type.as_deref());
        self.types
            .iter()
            .filter(move |info| !self.hidden.contains(&info.slug) || chosen == Some(&info.slug))
    }

    fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.
    }

    fn grid(&self, window: &Window) -> Option<Grid> {
        (!self.view.is_list())
            .then(|| Grid::new(Self::width(window), self.view == ViewMode::CompactGrid))
    }

    fn rows(&self, window: &Window) -> usize {
        let columns = self.grid(window).map_or(1, |grid| grid.columns);
        let entries = self.entries.as_ref().map_or(0, Vec::len);
        entries.div_ceil(columns)
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let grid = self.grid(window);
        let columns = grid.map_or(1, |grid| grid.columns);
        // A lista mede a primeira linha sozinha antes de pintar o que se vê, e só o
        // segundo pedido diz o que está na tela.
        let measuring = rows == (0..1) && self.rows(window) > 1;
        let entries = self.entries.as_deref().unwrap_or_default();
        let last = (rows.end * columns).min(entries.len());
        let visible = &entries[(rows.start * columns).min(last)..last];
        let cover = grid.map_or(size(px(36.), px(54.)), |grid| grid.card);
        self.covers.update(cx, |covers, cx| {
            if self.view == ViewMode::CompactList {
                covers.hold([], cover, window, cx);
            } else if !measuring {
                let art = visible
                    .iter()
                    .filter_map(|entry| Some((entry.id, entry.art.as_deref()?)));
                covers.hold(art, cover, window, cx);
            }
        });

        let covers = self.covers.read(cx);
        let visible: Vec<EntryView> = visible
            .iter()
            .map(|entry| EntryView {
                entry,
                image: covers.image(entry.id),
                media_type: self.info(&entry.media_type),
                saving: self.saving.contains(&entry.id),
                open: self.opened(entry.id),
            })
            .collect();
        let Some(grid) = grid else {
            let width = window.viewport_size().width;
            return visible
                .iter()
                .map(|entry| {
                    div()
                        .px(px(PADDING))
                        .child(entry.row(self.view, width, cx))
                        .into_any_element()
                })
                .collect();
        };
        let small = self.view == ViewMode::CompactGrid;
        visible
            .chunks(columns)
            .map(|row| {
                div()
                    .flex()
                    .px(px(PADDING))
                    .pb(px(grid.gap))
                    .gap(px(grid.gap))
                    .children(row.iter().map(|entry| {
                        div()
                            .w(px(grid.slot))
                            .flex()
                            .flex_none()
                            .justify_center()
                            .child(entry.card(grid.card, small, cx))
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn skeleton(window: &Window) -> impl IntoElement {
        const GHOSTS: [f32; 12] = [1., 1., 0.9, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.15];
        let grid = Grid::new(Self::width(window), false);
        div()
            .flex()
            .flex_wrap()
            .px(px(PADDING))
            .gap(px(grid.gap))
            .children(GHOSTS.map(|opacity| {
                div().w(px(grid.slot)).flex().justify_center().child(
                    Skeleton::new()
                        .w(grid.card.width)
                        .h(grid.card.height)
                        .rounded(RADIUS_MD)
                        .opacity(opacity),
                )
            }))
    }

    /// A tela sem o que listar. Biblioteca vazia vence "nada casa": sem obra
    /// nenhuma, todo filtro devolve zero.
    fn nothing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let notice = if self.failed {
            notice(error::TITLE, error::BODY, palette.danger.opacity(0.4), cx).child(
                Button::new("retry")
                    .outline()
                    .label(error::RETRY)
                    .on_click(cx.listener(|this, _, _, cx| this.reload(Duration::ZERO, cx))),
            )
        } else if self.total == Some(0) {
            notice(copy::EMPTY, copy::EMPTY_BODY, palette.line, cx).child(
                Button::new("add-first")
                    .primary()
                    .label(copy::ADD)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            )
        } else {
            notice(copy::NO_MATCH, copy::NO_MATCH_BODY, palette.line, cx).child(
                Button::new("clear-filters")
                    .outline()
                    .label(copy::CLEAR)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
            )
        };
        div().px(px(PADDING)).child(notice)
    }
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(window);
        let listing = rows > 0 && !self.failed;
        if !listing {
            self.covers.update(cx, |covers, cx| {
                covers.hold([], Size::default(), window, cx);
            });
        }
        let width = window.viewport_size().width;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(Self::width(window), window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .pt_4()
                    .when(self.skeleton, |this| this.child(Self::skeleton(window)))
                    .when(self.failed || self.entries.is_some() && !listing, |this| {
                        this.child(self.nothing(cx))
                    })
                    .when(listing && self.view.is_list(), |this| {
                        this.child(
                            div()
                                .px(px(PADDING))
                                .pb_1()
                                .child(column_labels(self.view, width, cx)),
                        )
                    })
                    .when(listing, |this| {
                        this.child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    uniform_list("entries", rows, cx.processor(Self::render_rows))
                                        .track_scroll(&self.scroll)
                                        .size_full(),
                                )
                                .vertical_scrollbar(&self.scroll),
                        )
                    }),
            )
    }
}
