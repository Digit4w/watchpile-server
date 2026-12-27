//! `/library`: todas as obras de quem entrou.
mod actions;
pub mod carry;
pub mod entry;
pub mod fit;
mod form;
mod header;
mod piles;
pub mod shelf;
pub mod title;

use crate::client::{Client, Failure, Filters, Result};
use crate::copy::{error, library as copy};
use crate::prefs::{Prefs, ViewMode};
use crate::shell::SIDEBAR;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::notice;
use entry::column_labels;
use fit::Grid;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use header::Axis;
use shelf::{Shelf, Vocabulary};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;
use watchpile_server::api::{Entry, MediaType, Sort};

const PADDING: f32 = 32.;
/// A capa de uma linha da lista.
const ROW_COVER: Size<Pixels> = size(px(36.), px(54.));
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
    /// As obras da lista. Vazia até a primeira resposta, e depois a lista anterior fica
    /// na tela enquanto a próxima não chega.
    shelf: Entity<Shelf>,
    filters: Filters,
    sort: Sort,
    prefs: Prefs,
    view: ViewMode,
    axis: Option<Axis>,
    total: Option<usize>,
    failed: bool,
    skeleton: bool,
    scroll: UniformListScrollHandle,
    loading: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Event> for Library {}

impl Library {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(copy::SEARCH));
        let shelf = cx.new(|cx| Shelf::new(client.clone(), cx));
        let subscriptions = [
            cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                let text = search.read(cx).value();
                if matches!(event, InputEvent::Change) && this.filters.search != *text {
                    this.filters.search = text.to_string();
                    this.reload(TYPING, cx);
                }
            }),
            cx.observe(&shelf, |_, _, cx| cx.notify()),
            cx.subscribe(&shelf, |this, _, event: &shelf::Event, cx| match event {
                shelf::Event::Open(entry, types) => {
                    cx.emit(Event::Open(entry.clone(), types.clone()));
                }
                shelf::Event::Removed(_) => this.count_one_less(cx),
                shelf::Event::Stale => this.reload(Duration::ZERO, cx),
                shelf::Event::Changed { .. }
                | shelf::Event::Cover(_)
                | shelf::Event::Piled
                | shelf::Event::Placed { .. } => {}
            }),
        ];
        let prefs = Prefs::load(&client.data_dir);
        let mut this = Self {
            client,
            search,
            shelf,
            filters: Filters::default(),
            sort: Sort::default(),
            view: prefs.library_view,
            prefs,
            axis: None,
            total: None,
            failed: false,
            skeleton: false,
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
        let unknown = self.shelf.read(cx).vocabulary.is_empty();
        self.failed = false;
        self.shelf.update(cx, |shelf, cx| shelf.close_panel(cx));
        self.loading = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let whole = !filters.any();
            let asking = cx.background_spawn(async move {
                let vocabulary = unknown.then(|| Vocabulary::load(&client)).transpose()?;
                Ok((vocabulary, client.entries(&filters, sort)?))
            });
            let skeleton = this
                .update(cx, |_, cx| {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(SKELETON_AFTER).await;
                        this.update(cx, |this, cx| {
                            this.skeleton = this.shelf.read(cx).entries.is_none();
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
                    Ok((vocabulary, entries)) => {
                        if whole {
                            this.total = Some(entries.len());
                        }
                        this.shelf.update(cx, |shelf, cx| {
                            if let Some(vocabulary) = vocabulary {
                                shelf.vocabulary = Arc::new(vocabulary);
                            }
                            shelf.show_all(entries, cx);
                        });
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
        self.shelf.update(cx, |shelf, cx| shelf.close_panel(cx));
        cx.notify();
    }

    pub fn replace(&mut self, saved: Entry, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.replace(saved, cx));
    }

    /// A capa mudou no servidor.
    pub fn forget_cover(&mut self, id: i64, cx: &mut Context<Self>) {
        self.shelf
            .update(cx, |shelf, cx| shelf.forget_cover(id, cx));
    }

    /// A obra deixou de existir.
    pub fn forget(&mut self, id: i64, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.forget(id, cx));
        self.count_one_less(cx);
    }

    fn count_one_less(&mut self, cx: &mut Context<Self>) {
        self.total = self.total.map(|total| total.saturating_sub(1));
        cx.notify();
    }

    /// A tela saiu da frente.
    pub fn rest(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.close_panel(cx);
            shelf.rest(window, cx);
        });
    }

    /// Os tipos que se oferecem, com o do filtro entre eles.
    fn offered(&self, cx: &App) -> Vec<MediaType> {
        let chosen = self.filters.media_type.as_slice();
        self.shelf.read(cx).vocabulary.offered(chosen)
    }

    fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.
    }

    fn grid(&self, window: &Window) -> Option<Grid> {
        (!self.view.is_list())
            .then(|| Grid::new(Self::width(window), self.view == ViewMode::CompactGrid))
    }

    fn rows(&self, window: &Window, cx: &App) -> usize {
        let columns = self.grid(window).map_or(1, |grid| grid.columns);
        self.shelf.read(cx).len().div_ceil(columns)
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (grid, view) = (self.grid(window), self.view);
        let width = window.viewport_size().width;
        self.shelf.update(cx, |shelf, cx| {
            let rows = match grid {
                Some(grid) => shelf.cards(rows, grid, view == ViewMode::CompactGrid, window, cx),
                None => {
                    let cover = (view == ViewMode::List).then_some(ROW_COVER);
                    shelf.lines(rows, cover, window, cx, |entry, cx| {
                        div().child(entry.row(view, width, cx))
                    })
                }
            };
            rows.into_iter()
                .map(|row| row.px(px(PADDING)).into_any_element())
                .collect()
        })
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
        let rows = self.rows(window, cx);
        let listing = rows > 0 && !self.failed;
        if !listing {
            self.shelf.update(cx, |shelf, cx| shelf.rest(window, cx));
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
                    .when(
                        self.failed || self.shelf.read(cx).entries.is_some() && !listing,
                        |this| this.child(self.nothing(cx)),
                    )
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
