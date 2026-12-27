//! As pilhas da pessoa: achar uma, criar e apagar.
mod cover;
mod form;
mod header;
pub mod page;
mod pins;
mod tile;

use crate::art::Covers;
use crate::client::{Client, Failure, Result};
use crate::copy::{error, pile_list as copy};
use crate::library::fit::Grid;
use crate::prefs::{Prefs, ViewMode};
use crate::shell::SIDEBAR;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{TYPING, notice, patiently};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use header::Naming;
use std::ops::Range;
use std::time::Duration;
use tile::{Menu, PileView, ROW_ART, cover_of};
use watchpile_server::api::{PileSort, PileWithDetails};

pub use pins::{Open, Pins};

const PADDING: f32 = 32.;

pub enum Event {
    /// A sessão caiu enquanto a tela estava aberta.
    SignedOut,
    Open(Box<PileWithDetails>),
    /// Uma pilha mudou, ou acabou.
    Changed,
}

pub struct Piles {
    client: Client,
    search: Entity<InputState>,
    sort: PileSort,
    view: ViewMode,
    /// `None` até a primeira resposta, e depois a lista anterior fica na tela enquanto a
    /// próxima não chega.
    piles: Option<Vec<PileWithDetails>>,
    /// Quantas há, com ou sem busca.
    total: Option<usize>,
    covers: Entity<Covers>,
    menu: Option<Menu>,
    naming: Naming,
    failed: bool,
    skeleton: bool,
    scroll: UniformListScrollHandle,
    loading: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Event> for Piles {}

impl Piles {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(copy::SEARCH));
        let naming = Naming::new(window, cx);
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.reload(TYPING, cx);
                }
            }),
            cx.subscribe_in(
                &naming.name,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.create(window, cx);
                    }
                    cx.notify();
                },
            ),
            cx.observe(&covers, |_, _, cx| cx.notify()),
        ];
        Self {
            view: Prefs::load(&client.data_dir).piles_view,
            client,
            search,
            sort: PileSort::default(),
            piles: None,
            total: None,
            covers,
            menu: None,
            naming,
            failed: false,
            skeleton: false,
            scroll: UniformListScrollHandle::new(),
            loading: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    /// A tela voltou à vista. As pilhas também mudam de fora dela.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.reload(Duration::ZERO, cx);
    }

    fn term(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_owned()
    }

    /// Guardar a tarefa no campo cancela a anterior: a resposta velha não disputa a tela
    /// com a nova.
    fn reload(&mut self, wait: Duration, cx: &mut Context<Self>) {
        let (client, term, sort) = (self.client.clone(), self.term(cx), self.sort);
        self.failed = false;
        self.menu = None;
        self.loading = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let asking = cx.background_spawn(async move {
                let piles = client.pile_tiles(&term, sort)?;
                let total = if term.is_empty() {
                    piles.len()
                } else {
                    client.piles()?.len()
                };
                Ok((piles, total))
            });
            let answer: Result<_> = patiently(
                &this,
                asking,
                |this, _| this.piles.is_none(),
                |this| &mut this.skeleton,
                cx,
            )
            .await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok((piles, total)) => {
                        this.piles = Some(piles);
                        this.total = Some(total);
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

    /// Outra lista começa do topo.
    fn restart(&mut self, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.reload(Duration::ZERO, cx);
    }

    fn set_sort(&mut self, sort: PileSort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.restart(cx);
    }

    fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        self.view = view;
        Prefs::change(&self.client.data_dir, |prefs| prefs.piles_view = view);
        self.scroll = UniformListScrollHandle::new();
        self.menu = None;
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.restart(cx);
    }

    /// Tira a pilha da lista sem pedir a lista de novo: o resto não se mexe.
    fn remove(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut().filter(|menu| !menu.busy) else {
            return;
        };
        menu.busy = true;
        let client = self.client.clone();
        let removing = cx.background_spawn(async move { client.remove_pile(id) });
        cx.spawn(async move |this, cx| {
            let removed = removing.await;
            this.update(cx, |this, cx| {
                this.menu = None;
                if removed.is_err() {
                    return this.reload(Duration::ZERO, cx);
                }
                if let Some(piles) = &mut this.piles {
                    piles.retain(|pile| pile.pile.id != id);
                }
                this.total = this.total.map(|total| total.saturating_sub(1));
                cx.emit(Event::Changed);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn find(&self, id: i64) -> Option<&PileWithDetails> {
        let mut piles = self.piles.iter().flatten();
        piles.find(|pile| pile.pile.id == id)
    }

    fn visit(&mut self, id: i64, cx: &mut Context<Self>) {
        self.menu = None;
        if let Some(pile) = self.find(id) {
            cx.emit(Event::Open(Box::new(pile.clone())));
        }
        cx.notify();
    }

    fn edit(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
        let (this, client) = (cx.weak_entity(), self.client.clone());
        if let Some(pile) = self.find(id).cloned() {
            let saved = move |pile, cx: &mut App| {
                this.update(cx, |this, cx| this.keep(pile, cx)).ok();
            };
            form::open(client, pile, saved, window, cx);
        }
    }

    /// Troca a pilha no lugar em que ela está: a ordem não se refaz.
    fn keep(&mut self, saved: PileWithDetails, cx: &mut Context<Self>) {
        let mut piles = self.piles.iter_mut().flatten();
        if let Some(pile) = piles.find(|pile| pile.pile.id == saved.pile.id) {
            self.covers
                .update(cx, |covers, cx| covers.forget(saved.pile.id, cx));
            *pile = saved;
        }
        cx.emit(Event::Changed);
        cx.notify();
    }

    /// A tela saiu da frente.
    pub fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.hold(0..0, None, window, cx);
    }

    /// Passa a segurar as capas destas pilhas, e só delas. Sem tamanho, nenhuma.
    fn hold(
        &self,
        visible: Range<usize>,
        side: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let piles = self.piles.as_deref().unwrap_or_default();
        let art: Vec<_> = piles[visible]
            .iter()
            .filter(|_| side.is_some())
            .filter_map(|pile| Some((pile.pile.id, cover_of(&pile.pile)?)))
            .collect();
        let side = side.unwrap_or_default();
        self.covers.update(cx, |covers, cx| {
            let art = art.iter().map(|(id, path)| (*id, path.as_str()));
            covers.hold(art, size(side, side), window, cx);
        });
    }

    fn len(&self) -> usize {
        self.piles.as_ref().map_or(0, Vec::len)
    }

    fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.
    }

    fn grid(&self, window: &Window) -> Option<Grid> {
        (!self.view.is_list()).then(|| Grid::squares(Self::width(window)))
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let grid = self.grid(window);
        let columns = grid.map_or(1, |grid| grid.columns);
        let last = (rows.end * columns).min(self.len());
        let visible = (rows.start * columns).min(last)..last;
        // A lista mede a primeira linha sozinha antes de pintar o que se vê, e só o
        // segundo pedido diz o que está na tela.
        if rows != (0..1) || self.len() <= columns {
            let art = match self.view {
                ViewMode::CompactList => None,
                ViewMode::List => Some(ROW_ART),
                _ => grid.map(|grid| grid.card.width),
            };
            self.hold(visible.clone(), art, window, cx);
        }
        let width = window.viewport_size().width;
        let piles = &self.piles.as_deref().unwrap_or_default()[visible];
        piles
            .chunks(columns)
            .map(|row| {
                let mut views = row.iter().map(|pile| PileView {
                    pile,
                    image: self.covers.read(cx).image(pile.pile.id),
                    menu: self.menu.filter(|menu| menu.id == pile.pile.id),
                });
                let line = div().px(px(PADDING));
                match grid {
                    None => line.children(views.next().map(|pile| {
                        let compact = self.view == ViewMode::CompactList;
                        pile.row(compact, width, cx)
                    })),
                    Some(grid) => {
                        let tiles: Vec<_> = views.collect();
                        line.flex()
                            .pb(px(grid.gap))
                            .gap(px(grid.gap))
                            .children(tiles.iter().map(|pile| {
                                div()
                                    .w(px(grid.slot))
                                    .flex_none()
                                    .flex()
                                    .justify_center()
                                    .child(pile.tile(grid.card.width, cx))
                            }))
                    }
                }
                .into_any_element()
            })
            .collect()
    }

    fn skeleton(window: &Window) -> impl IntoElement {
        let grid = Grid::squares(Self::width(window));
        let side = grid.card.width;
        let line = |width: f32, height: f32| {
            Skeleton::new()
                .w(side * width)
                .h(px(height))
                .rounded(RADIUS_SM)
        };
        div()
            .flex()
            .flex_wrap()
            .px(px(PADDING))
            .gap(px(grid.gap))
            .children((0..12).map(|_| {
                div().w(px(grid.slot)).flex().justify_center().child(
                    div()
                        .w(side)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(Skeleton::new().size(side).rounded(RADIUS_MD))
                        .child(line(0.75, 16.))
                        .child(line(0.33, 12.)),
                )
            }))
    }

    /// A tela sem o que listar. "Nenhuma pilha" vence "nada casa": sem pilha nenhuma,
    /// toda busca devolve zero.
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
            notice(copy::EMPTY, copy::EMPTY_BODY, palette.line, cx).child(self.new_pile(
                "first-pile",
                true,
                Anchor::TopCenter,
                cx,
            ))
        } else {
            notice(copy::NO_MATCH, copy::NO_MATCH_BODY, palette.line, cx).child(
                Button::new("clear-search")
                    .outline()
                    .label(copy::CLEAR)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx))),
            )
        };
        div().px(px(PADDING)).child(notice)
    }
}

impl Render for Piles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = self.grid(window).map_or(1, |grid| grid.columns);
        let rows = self.len().div_ceil(columns);
        let listing = rows > 0 && !self.failed;
        if !listing {
            self.hold(0..0, None, window, cx);
        }
        let width = window.viewport_size().width;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(Self::width(window), cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .pt_4()
                    .when(self.skeleton, |this| this.child(Self::skeleton(window)))
                    .when(self.failed || self.piles.is_some() && !listing, |this| {
                        this.child(self.nothing(cx))
                    })
                    .when(listing && self.view.is_list(), |this| {
                        let compact = self.view == ViewMode::CompactList;
                        this.child(
                            div()
                                .px(px(PADDING))
                                .pb_1()
                                .child(tile::column_labels(compact, width, cx)),
                        )
                    })
                    .when(listing, |this| {
                        this.child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    uniform_list("piles", rows, cx.processor(Self::render_rows))
                                        .track_scroll(&self.scroll)
                                        .size_full(),
                                )
                                .vertical_scrollbar(&self.scroll),
                        )
                    }),
            )
    }
}
