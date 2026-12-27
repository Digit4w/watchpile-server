//! A tela de uma pilha: o que ela é, e as obras que estão nela.
mod add;
mod header;
mod order;

use super::form;
use super::tile::cover_of;
use crate::art::Covers;
use crate::client::{Client, Failure, Result};
use crate::copy::{error, pile as copy};
use crate::library::entry::column_labels;
use crate::library::fit::Grid;
use crate::library::shelf::{self, Shelf, Vocabulary};
use crate::library::title::parts::back;
use crate::library::{ROW_COVER, skeleton};
use crate::page_rows::{measure, on_screen, visible};
use crate::prefs::{Prefs, ViewMode};
use crate::shell::SIDEBAR;
use crate::theme::ActivePalette as _;
use crate::widgets::{notice, patiently};
use add::AddTitles;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use watchpile_server::api::{Entry, MediaType, PileWithDetails, Status};

const PADDING: f32 = 32.;
/// O lado da capa da pilha: a altura de uma carta.
const ART: Pixels = px(200.);

pub enum Event {
    SignedOut,
    /// Alguém quer ver a obra. Vão junto os tipos que ela pode ter.
    Open(Box<Entry>, Vec<MediaType>),
    Changed(Box<Entry>),
    Cover(i64),
    Removed(i64),
    /// A pilha mudou, ou o que há nela.
    Edited,
    /// De volta para onde se estava, por escolha ou porque a pilha foi apagada.
    Closed,
}

/// A pilha inteira já está aqui, então quem ordena é a tela.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EntrySort {
    /// A ordem que a pessoa deu.
    #[default]
    Manual,
    Title,
    Added,
    Rating,
}

impl EntrySort {
    const ALL: [Self; 4] = [Self::Manual, Self::Title, Self::Added, Self::Rating];

    fn order(self, entries: &[Entry]) -> Vec<i64> {
        let mut entries: Vec<_> = entries.iter().collect();
        match self {
            Self::Manual => {}
            Self::Title => entries.sort_by_cached_key(|entry| entry.title.to_lowercase()),
            Self::Added => entries.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
            // Sem nota é menos que qualquer nota, e fica no fim.
            Self::Rating => {
                let rating = |entry: &Entry| entry.rating.unwrap_or(f64::NEG_INFINITY);
                entries.sort_by(|a, b| rating(b).total_cmp(&rating(a)));
            }
        }
        entries.into_iter().map(|entry| entry.id).collect()
    }
}

/// O que se faz com a pilha, no menu dela.
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Menu,
    /// Apagar pergunta antes.
    Confirm,
}

pub struct PilePage {
    client: Client,
    pile: PileWithDetails,
    covers: Entity<Covers>,
    /// Todas as obras dela. `None` até a primeira resposta.
    entries: Option<Vec<Entry>>,
    /// A ordem em que elas aparecem. Só se refaz quando se pede outra, ou quando uma
    /// obra entra ou sai.
    order: Vec<i64>,
    /// As que cabem no recorte.
    shelf: Entity<Shelf>,
    search: Entity<InputState>,
    media_type: Option<String>,
    sort: EntrySort,
    view: ViewMode,
    /// O menu está mostrando os tipos, no lugar da raiz.
    choosing_type: bool,
    panel: Option<Panel>,
    deleting: bool,
    /// A descrição longa está aberta inteira.
    unfolded: bool,
    gone: bool,
    failed: bool,
    skeleton: bool,
    scroll: ScrollHandle,
    /// A que altura da página começam os controles, e as linhas.
    controls_top: Rc<Cell<Pixels>>,
    rows_top: Rc<Cell<Pixels>>,
    loading: Task<()>,
    /// As mudanças de ordem que o servidor ainda não respondeu.
    placing: usize,
    placed: Task<()>,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<Event> for PilePage {}

impl PilePage {
    pub fn id(&self) -> i64 {
        self.pile.pile.id
    }

    pub fn new(
        client: Client,
        pile: PileWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(copy::SEARCH));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let shelf = cx.new(|cx| {
            let mut shelf = Shelf::new(client.clone(), cx);
            shelf.pile = Some(pile.pile.id);
            shelf
        });
        let subscriptions = [
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.restart(cx);
                }
            }),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.observe(&shelf, |_, _, cx| cx.notify()),
            cx.subscribe(&shelf, |this, _, event, cx| this.heard(event, cx)),
        ];
        let mut this = Self {
            view: Prefs::load(&client.data_dir).pile_view,
            client,
            pile,
            covers,
            entries: None,
            order: Vec::new(),
            shelf,
            search,
            media_type: None,
            sort: EntrySort::default(),
            choosing_type: false,
            panel: None,
            deleting: false,
            unfolded: false,
            gone: false,
            failed: false,
            skeleton: false,
            scroll: ScrollHandle::new(),
            controls_top: Rc::default(),
            rows_top: Rc::default(),
            loading: Task::ready(()),
            placing: 0,
            placed: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.set_grab(cx);
        this.load(cx);
        this
    }

    fn heard(&mut self, event: &shelf::Event, cx: &mut Context<Self>) {
        match event {
            shelf::Event::Open(entry, types) => cx.emit(Event::Open(entry.clone(), types.clone())),
            shelf::Event::Changed { entry, moved } => {
                let mut entries = self.entries.iter_mut().flatten();
                if let Some(held) = entries.find(|held| held.id == entry.id) {
                    held.clone_from(entry);
                }
                cx.emit(Event::Changed(entry.clone()));
                // Terminada, ela pode ter saído sozinha.
                let leaves = self.pile.pile.remove_when_completed;
                if *moved && leaves && entry.status == Status::Completed {
                    self.load(cx);
                }
            }
            shelf::Event::Cover(id) => cx.emit(Event::Cover(*id)),
            shelf::Event::Removed(id) => {
                self.drop_entry(*id, cx);
                cx.emit(Event::Removed(*id));
            }
            shelf::Event::Left(id) => {
                self.drop_entry(*id, cx);
                cx.emit(Event::Edited);
            }
            shelf::Event::Piled | shelf::Event::Stale => self.load(cx),
            shelf::Event::Placed { id, after } => self.place(*id, *after, cx),
        }
    }

    /// Relê a pilha e as obras, com as de antes na tela até a resposta chegar.
    fn load(&mut self, cx: &mut Context<Self>) {
        // Com uma mudança de ordem no ar, é ela que relê quando chega.
        if self.placing > 0 {
            return;
        }
        let (client, id) = (self.client.clone(), self.pile.pile.id);
        let unknown = self.shelf.read(cx).vocabulary.is_empty();
        self.failed = false;
        let asking = cx.background_spawn(async move {
            let vocabulary = unknown.then(|| Vocabulary::load(&client)).transpose()?;
            Ok((vocabulary, client.pile(id)?, client.pile_entries(id)?))
        });
        self.loading = cx.spawn(async move |this, cx| {
            let first = |this: &Self, _: &App| this.entries.is_none();
            let answer: Result<_> =
                patiently(&this, asking, first, |this| &mut this.skeleton, cx).await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok((vocabulary, pile, entries)) => {
                        if let Some(vocabulary) = vocabulary {
                            this.shelf
                                .update(cx, |shelf, _| shelf.vocabulary = Arc::new(vocabulary));
                        }
                        this.pile = pile;
                        this.arrive(entries, cx);
                    }
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    Err(Failure::Refused(404)) => this.gone = true,
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn arrive(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        let ids = |entries: &[Entry]| entries.iter().map(|entry| entry.id).collect::<Vec<_>>();
        let same = self
            .entries
            .as_ref()
            .is_some_and(|held| ids(held) == ids(&entries));
        if !same {
            self.order = self.sort.order(&entries);
        }
        self.entries = Some(entries);
        self.narrow(cx);
    }

    /// A obra já saiu da lista. O resto fica onde está, e o total se relê.
    fn drop_entry(&mut self, id: i64, cx: &mut Context<Self>) {
        self.order.retain(|held| *held != id);
        if let Some(entries) = &mut self.entries {
            entries.retain(|entry| entry.id != id);
        }
        self.load(cx);
    }

    fn term(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    fn narrowed(&self, cx: &App) -> bool {
        self.media_type.is_some() || !self.term(cx).is_empty()
    }

    /// Mostra as obras que cabem no recorte.
    fn narrow(&mut self, cx: &mut Context<Self>) {
        let Some(entries) = &self.entries else {
            return;
        };
        let term = self.term(cx);
        let fits = |entry: &&Entry| {
            let of_type = self.media_type.as_ref();
            of_type.is_none_or(|slug| entry.media_type == *slug)
                && entry.title.to_lowercase().contains(&term)
        };
        let by_id: HashMap<_, _> = entries.iter().map(|entry| (entry.id, entry)).collect();
        let shown = self.order.iter().filter_map(|id| by_id.get(id).copied());
        let shown = shown.filter(fits).cloned().collect();
        self.shelf.update(cx, |shelf, cx| shelf.show_all(shown, cx));
        cx.notify();
    }

    /// Outra lista começa do topo dela, com os controles onde estão.
    fn restart(&mut self, cx: &mut Context<Self>) {
        if self.stuck() {
            self.scroll
                .set_offset(point(px(0.), -self.controls_top.get()));
        }
        self.shelf.update(cx, |shelf, cx| shelf.close_panel(cx));
        self.narrow(cx);
    }

    fn set_sort(&mut self, sort: EntrySort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.set_grab(cx);
        self.order = sort.order(self.entries.as_deref().unwrap_or_default());
        self.restart(cx);
    }

    fn set_type(&mut self, media_type: Option<String>, cx: &mut Context<Self>) {
        self.media_type = media_type;
        self.restart(cx);
    }

    fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        self.view = view;
        self.set_grab(cx);
        Prefs::change(&self.client.data_dir, |prefs| prefs.pile_view = view);
        self.restart(cx);
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.set_type(None, cx);
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let saved = move |pile: PileWithDetails, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.covers
                    .update(cx, |covers, cx| covers.forget(pile.pile.id, cx));
                this.pile = pile;
                cx.emit(Event::Edited);
                cx.notify();
            })
            .ok();
        };
        form::open(self.client.clone(), self.pile.clone(), saved, window, cx);
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vocabulary = self.shelf.read(cx).vocabulary.clone();
        let sheet = AddTitles::open(self.client.clone(), self.id(), vocabulary, window, cx);
        cx.subscribe(&sheet, |this, _, _: &add::Changed, cx| {
            this.load(cx);
            cx.emit(Event::Edited);
        })
        .detach();
    }

    fn pin(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        let changes = json!({ "pinned": self.pile.pile.pinned_at.is_none() });
        let (client, id) = (self.client.clone(), self.id());
        let pinning = cx.background_spawn(async move { client.edit_pile(id, changes) });
        cx.spawn(async move |this, cx| {
            let pinned = pinning.await;
            this.update(cx, |this, cx| match pinned {
                Ok(pile) => {
                    this.pile = pile;
                    cx.emit(Event::Edited);
                    cx.notify();
                }
                Err(_) => this.load(cx),
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        if self.deleting {
            return;
        }
        self.deleting = true;
        let (client, id) = (self.client.clone(), self.pile.pile.id);
        let deleting = cx.background_spawn(async move { client.remove_pile(id) });
        cx.spawn(async move |this, cx| {
            let deleted = deleting.await;
            this.update(cx, |this, cx| {
                this.deleting = false;
                this.panel = None;
                if deleted.is_ok() {
                    cx.emit(Event::Closed);
                } else {
                    this.load(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// A tela saiu da frente.
    pub fn rest(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        self.set_grab(cx);
        self.covers.update(cx, |covers, cx| covers.release(cx));
        self.shelf.update(cx, |shelf, cx| shelf.release(cx));
    }

    /// Ela voltou à vista, e as obras podem ter mudado na tela de uma delas.
    pub fn resume(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
    }

    fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.
    }

    /// O cabeçalho rolou para fora, e os controles ficam no topo.
    fn stuck(&self) -> bool {
        let top = self.controls_top.get();
        top > px(0.) && -self.scroll.offset().y > top
    }

    fn rows(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let grid = (!self.view.is_list())
            .then(|| Grid::new(Self::width(window), self.view == ViewMode::CompactGrid));
        let columns = grid.map_or(1, |grid| grid.columns);
        let line = px(if self.view == ViewMode::List {
            56.
        } else {
            36.
        });
        let (item, card, gap) = match grid {
            Some(grid) => (size(px(grid.slot), grid.card.height), grid.card, grid.gap),
            None => (size(px(Self::width(window)), line), Size::default(), 0.),
        };
        let height = item.height + px(gap);
        self.lay_out(columns, item, gap, cx);
        let count = self.shelf.read(cx).len().div_ceil(columns);
        let screen = on_screen(&self.scroll, window);
        let mut shown = visible(self.rows_top.get(), screen, height, count);
        // Uma linha a mais: a prateleira toma o pedido de uma só por medida.
        shown.end = (shown.end + 1).min(count);
        let (view, width) = (self.view, window.viewport_size().width);
        let first = shown.start;
        let rows = self.shelf.update(cx, |shelf, cx| match grid {
            Some(grid) => shelf.cards(shown, grid, false, window, cx),
            None => {
                let cover = (view == ViewMode::List).then_some(ROW_COVER);
                shelf.lines(shown, cover, window, cx, |entry, cx| {
                    div().child(entry.slot(item, cx, |entry, cx| entry.row(view, width, cx)))
                })
            }
        });
        let carried = self.carried(item, card, width, cx);
        div()
            .relative()
            .flex_none()
            .h(height * count as f32)
            .child(measure(&self.rows_top, &self.scroll, cx.entity_id()))
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                let top = height * (first + index) as f32;
                row.absolute().left_0().right_0().top(top)
            }))
            .children(carried)
    }

    /// Sem o que listar. "Pilha vazia" vence "nada casa": sem obra nenhuma, todo recorte
    /// devolve zero.
    fn nothing(&self, cx: &mut Context<Self>) -> Div {
        let line = cx.palette().line;
        if self.entries.as_ref().is_some_and(Vec::is_empty) {
            return notice(copy::EMPTY, copy::EMPTY_BODY, line, cx).child(
                Button::new("add-first")
                    .primary()
                    .label(copy::ADD)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            );
        }
        notice(copy::NO_MATCH, copy::NO_MATCH_BODY, line, cx).child(
            Button::new("clear-filters")
                .outline()
                .label(copy::CLEAR)
                .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
        )
    }

    fn content(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let listed = self.shelf.read(cx).entries.as_ref().map(Vec::len);
        if listed.unwrap_or_default() == 0 {
            self.shelf.update(cx, |shelf, cx| shelf.rest(window, cx));
        }
        let content = div().flex_none().flex().flex_col().pt_4();
        match listed {
            None if self.skeleton => content.child(skeleton(Self::width(window))),
            None => content,
            Some(0) => content.child(self.nothing(cx)),
            Some(_) => {
                let width = window.viewport_size().width;
                content
                    .when(self.view.is_list(), |this| {
                        this.child(div().pb_1().child(column_labels(
                            self.view,
                            self.has_handles(cx),
                            width,
                            cx,
                        )))
                    })
                    .child(self.rows(window, cx))
            }
        }
    }

    /// A tela sem pilha para mostrar.
    fn instead(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        if self.gone {
            return notice(copy::GONE, copy::GONE_BODY, palette.line, cx).child(
                Button::new("to-piles")
                    .outline()
                    .label(copy::TO_PILES)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Closed))),
            );
        }
        notice(error::TITLE, error::BODY, palette.danger.opacity(0.4), cx).child(
            Button::new("retry")
                .outline()
                .label(error::RETRY)
                .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
        )
    }
}

impl Render for PilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cover = cover_of(&self.pile.pile);
        self.covers.update(cx, |covers, cx| {
            let art = cover.iter().map(|path| (self.pile.pile.id, path.as_str()));
            covers.hold(art, size(ART, ART), window, cx);
        });
        let page =
            div()
                .id("pile-page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(px(PADDING))
                .pt_4()
                .pb_8()
                .flex()
                .flex_col()
                .child(
                    div().flex().flex_none().mb_4().child(
                        back(cx).on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Closed))),
                    ),
                );
        // O que já se sabe não espera: pilha que não existe não carrega para sempre.
        if self.gone || self.failed {
            self.shelf.update(cx, |shelf, cx| shelf.rest(window, cx));
            return div().size_full().child(page.child(self.instead(cx)));
        }
        let stuck = self.stuck();
        let height = self.controls_height();
        let (above, inside) = if stuck {
            (Some(self.controls(cx)), None)
        } else {
            (None, Some(self.controls(cx)))
        };
        // Com um recorte ligado a lista pode encolher, e a página não encolhe junto:
        // senão o campo sairia de baixo de quem digita.
        let room = window.viewport_size().height - height;
        let content = self
            .content(window, cx)
            .when(self.narrowed(cx), |this| this.min_h(room));
        div()
            .relative()
            .size_full()
            .child(
                page.child(self.header(window, cx))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .mx(px(-PADDING))
                            .h(height)
                            .child(measure(&self.controls_top, &self.scroll, cx.entity_id()))
                            .children(inside),
                    )
                    .child(content),
            )
            .children(above.map(|controls| {
                controls
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .block_mouse_except_scroll()
            }))
            .on_drag_move(cx.listener(Self::carry_to))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.put_down(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.put_down(cx)),
            )
            .vertical_scrollbar(&self.scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::EntrySort;
    use core::prelude::v1::test;
    use serde_json::json;
    use watchpile_server::api::Entry;

    fn entry(id: i64, title: &str, day: u32, rating: Option<f64>) -> Entry {
        serde_json::from_value(json!({
            "id": id,
            "title": title,
            "mediaType": "movie",
            "status": "planned",
            "progress": 0,
            "total": null,
            "rating": rating,
            "notes": null,
            "timeSpent": null,
            "art": null,
            "createdAt": format!("2026-01-{day:02}T00:00:00.000Z"),
            "updatedAt": "2026-01-01T00:00:00.000Z",
        }))
        .unwrap()
    }

    #[test]
    fn a_pile_is_sorted_here() {
        let entries = [
            entry(1, "monster", 2, None),
            entry(2, "Akira", 3, Some(7.5)),
            entry(3, "Berserk", 1, Some(10.)),
        ];
        for (sort, order) in [
            (EntrySort::Manual, [1, 2, 3]),
            (EntrySort::Title, [2, 3, 1]),
            (EntrySort::Added, [2, 1, 3]),
            (EntrySort::Rating, [3, 2, 1]),
        ] {
            assert_eq!(sort.order(&entries), order, "{sort:?}");
        }
    }
}
