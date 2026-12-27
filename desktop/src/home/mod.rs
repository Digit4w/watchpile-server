//! `/`: os widgets que a pessoa escolheu, cada um com o seu recorte da biblioteca.
mod arrange;
mod edit;
mod gesture;
mod layout;
mod settings;
mod widget;

use crate::client::{Client, Failure};
use crate::copy::{error, home as copy, nav};
use crate::library::shelf::{self, Vocabulary};
use crate::shell::SIDEBAR;
use crate::theme::{ActivePalette as _, CHROME, RADIUS_LG, chrome_ease};
use crate::widgets::notice;
use edit::Mode;
use gesture::{Gesture, Held};
use gpui_kit::base::AutoScroll;
use gpui_kit::base::motion::{Transition, transition};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use layout::height;
use std::sync::Arc;
use std::time::Duration;
use watchpile_server::api::{Entry, MediaType, Pile, Widget};
use widget::Tile;

const PADDING: f32 = 32.;
const TITLE: f32 = 72.;

pub enum Event {
    SignedOut,
    /// Alguém quer ver a obra. Vão junto os tipos que ela pode ter.
    Open(Box<Entry>, Vec<MediaType>),
    Changed(Box<Entry>),
    Cover(i64),
    Removed(i64),
}

pub struct Home {
    client: Client,
    /// `None` até a primeira resposta.
    tiles: Option<Vec<(Entity<Tile>, Subscription)>>,
    mode: Mode,
    adding: bool,
    /// O servidor recusou o último widget.
    unadded: bool,
    /// O widget que acabou de nascer, até ele aparecer.
    newest: Option<i64>,
    gesture: Option<Gesture>,
    /// Onde o botão do mouse desceu no painel.
    pressed: Point<Pixels>,
    /// A página que anda quando o ponteiro chega na borda.
    pull: AutoScroll,
    /// A largura da grade no último quadro.
    width: f32,
    /// Arrumações a caminho do servidor, e quantas já voltaram.
    saving: usize,
    arranged: usize,
    writing: Task<()>,
    /// O servidor recusou a última.
    unarranged: bool,
    failed: bool,
    scroll: ScrollHandle,
    loading: Task<()>,
}

impl EventEmitter<Event> for Home {}

impl Home {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            tiles: None,
            mode: Mode::default(),
            adding: false,
            unadded: false,
            newest: None,
            gesture: None,
            pressed: Point::default(),
            pull: AutoScroll::default(),
            width: 0.,
            saving: 0,
            arranged: 0,
            writing: Task::ready(()),
            unarranged: false,
            failed: false,
            scroll: ScrollHandle::new(),
            loading: Task::ready(()),
        }
    }

    /// Relê tudo. Enquanto a resposta não chega, fica o que já está na tela.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let arranged = self.arranged;
        let asking = cx.background_spawn(async move {
            let vocabulary = Vocabulary::load(&client)?;
            Ok((vocabulary, client.widgets()?, client.piles()?))
        });
        self.loading = cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.failed = false;
                match answer {
                    Ok((vocabulary, mut widgets, piles)) => {
                        if this.saving > 0 || this.arranged != arranged {
                            this.keep_places(&mut widgets, cx);
                        }
                        this.arrange(Arc::new(vocabulary), widgets, piles.into(), cx);
                    }
                    Err(Failure::Refused(401)) => cx.emit(Event::SignedOut),
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// A resposta foi lida antes da última arrumação, e quem manda é a tela.
    fn keep_places(&self, widgets: &mut [Widget], cx: &App) {
        for (tile, _) in self.tiles.iter().flatten() {
            let at = &tile.read(cx).widget;
            if let Some(widget) = widgets.iter_mut().find(|widget| widget.id == at.id) {
                (widget.x, widget.y, widget.w, widget.h) = (at.x, at.y, at.w, at.h);
            }
        }
    }

    /// O widget que já estava na tela continua sendo o mesmo, com a rolagem dele.
    fn arrange(
        &mut self,
        vocabulary: Arc<Vocabulary>,
        widgets: Vec<Widget>,
        piles: Arc<[Pile]>,
        cx: &mut Context<Self>,
    ) {
        // Os índices do gesto são desta lista.
        self.let_go(cx);
        let editing = self.mode != Mode::Looking;
        if widgets.iter().any(|widget| Some(widget.id) == self.newest) {
            self.newest = None;
            self.scroll.scroll_to_bottom();
        }
        let mut old = self.tiles.take().unwrap_or_default();
        let tiles = widgets.into_iter().map(|widget| {
            let known = old
                .iter()
                .position(|(tile, _)| tile.read(cx).widget.id == widget.id);
            let (tile, listening) = match known {
                Some(index) => old.swap_remove(index),
                None => {
                    let (home, client) = (cx.weak_entity(), self.client.clone());
                    let tile = cx.new(|cx| Tile::new(home, client, widget.clone(), cx));
                    let shelf = tile.read(cx).shelf.clone();
                    let listening = cx.subscribe(&shelf, |this, _, event, cx| {
                        this.hear(event, cx);
                    });
                    (tile, listening)
                }
            };
            tile.update(cx, |tile, cx| {
                tile.set(widget, piles.clone(), vocabulary.clone(), cx);
                tile.edit(editing, cx);
            });
            (tile, listening)
        });
        self.tiles = Some(tiles.collect());
    }

    /// O servidor já não tem este widget.
    fn lose(&mut self, gone: EntityId, cx: &mut Context<Self>) {
        if let Some(tiles) = &mut self.tiles {
            tiles.retain(|(tile, _)| tile.entity_id() != gone);
        }
        self.let_go(cx);
    }

    fn each(&self, cx: &mut Context<Self>, act: impl Fn(&mut Tile, &mut Context<Tile>)) {
        for (tile, _) in self.tiles.iter().flatten() {
            tile.update(cx, |tile, cx| act(tile, cx));
        }
    }

    /// A mesma obra pode estar em mais de um widget.
    fn hear(&mut self, event: &shelf::Event, cx: &mut Context<Self>) {
        match event {
            shelf::Event::Open(entry, types) => {
                cx.emit(Event::Open(entry.clone(), types.clone()));
            }
            shelf::Event::Changed { entry, moved } => {
                self.each(cx, |tile, cx| {
                    tile.replace(entry.as_ref().clone(), cx);
                    // Ela pode ter passado a caber num recorte, ou deixado de caber.
                    if *moved {
                        tile.load(cx);
                    }
                });
                cx.emit(Event::Changed(entry.clone()));
            }
            shelf::Event::Cover(id) => {
                self.forget_cover(*id, cx);
                cx.emit(Event::Cover(*id));
            }
            shelf::Event::Removed(id) => {
                self.each(cx, |tile, cx| tile.forget(*id, cx));
                cx.emit(Event::Removed(*id));
            }
            shelf::Event::Piled | shelf::Event::Stale => self.each(cx, Tile::load),
            // A ordem é só daquele widget, e é ele quem a grava. E um widget não
            // oferece tirar da pilha.
            shelf::Event::Placed { .. } | shelf::Event::Left(_) => {}
        }
    }

    pub fn forget_cover(&mut self, id: i64, cx: &mut Context<Self>) {
        self.each(cx, |tile, cx| {
            tile.shelf
                .update(cx, |shelf, cx| shelf.forget_cover(id, cx));
        });
    }

    /// A tela saiu da frente.
    pub fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switch(Mode::Looking, cx);
        self.each(cx, |tile, cx| tile.stop_reordering(cx));
        for (tile, _) in self.tiles.iter().flatten() {
            let shelf = tile.read(cx).shelf.clone();
            shelf.update(cx, |shelf, cx| {
                shelf.close_panel(cx);
                shelf.rest(window, cx);
            });
        }
    }

    fn grid(&mut self, tiles: &[Entity<Tile>], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.;
        self.width = width;
        // O GPUI pode ter largado o arrasto sem avisar.
        let gesture = self.gesture.as_ref().filter(|_| cx.has_active_drag());
        let places = match gesture {
            Some(gesture) => gesture.now.clone(),
            None => self.places(cx),
        };
        let moving = gesture.map(|gesture| (gesture.moving, gesture.held));
        let landing = gesture.and_then(Gesture::landing);
        let room = gesture.map_or(px(0.), Gesture::room);
        let palette = cx.palette();
        let put = |at: Bounds<Pixels>| {
            div()
                .absolute()
                .left(at.origin.x)
                .top(at.origin.y)
                .w(at.size.width)
                .h(at.size.height)
        };
        let mut drawn: Vec<_> = tiles.iter().zip(&places).enumerate().collect();
        // O que está na mão passa por cima dos outros.
        drawn.sort_by_key(|(index, _)| moving.is_some_and(|(moving, _)| moving == *index));
        let drawn: Vec<_> = drawn
            .into_iter()
            .map(|(index, (tile, place))| {
                let held = moving.and_then(|(moving, held)| held.filter(|_| moving == index));
                let pace = if held.is_some() {
                    Duration::ZERO
                } else {
                    CHROME
                };
                let frame = transition(
                    ElementId::from(("place", tile.read(cx).widget.id as usize)),
                    held.unwrap_or_else(|| place.frame()),
                    Transition::new(pace).ease(chrome_ease()),
                    window,
                    cx,
                );
                let at = frame.bounds(width);
                tile.update(cx, |tile, _| tile.size = at.size);
                put(at).child(tile.clone())
            })
            .collect();
        div()
            .relative()
            .w_full()
            .h(height(&places).max(room))
            .children(landing.map(|place| {
                put(place.frame().bounds(width))
                    .id("landing")
                    .rounded(RADIUS_LG)
                    .border_2()
                    .border_dashed()
                    .border_color(palette.accent)
                    .bg(palette.accent.opacity(0.1))
                    .test_support()
            }))
            .children(drawn)
    }

    fn failure(cx: &mut Context<Self>) -> Div {
        let outline = cx.palette().danger.opacity(0.4);
        notice(error::TITLE, copy::BROKEN, outline, cx).child(
            Button::new("retry")
                .outline()
                .label(error::RETRY)
                .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
        )
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.palette().line;
        let dropping = self.gesture.as_ref().is_some_and(|gesture| gesture.over);
        let content = match &self.tiles {
            _ if self.failed => Some(Self::failure(cx)),
            Some(tiles) if tiles.is_empty() && !dropping => {
                let add = Button::new("add-first-widget")
                    .primary()
                    .label(copy::ADD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch(Mode::Editing { picker: true }, cx);
                    }));
                Some(notice(copy::EMPTY, copy::EMPTY_BODY, line, cx).child(add))
            }
            Some(tiles) => {
                let tiles: Vec<_> = tiles.iter().map(|(tile, _)| tile.clone()).collect();
                Some(self.grid(&tiles, window, cx))
            }
            None => None,
        };
        let picking = self.mode == (Mode::Editing { picker: true });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<Held>, window, cx| {
                    this.drag_to(event.event.position, window, cx);
                }),
            )
            // Soltar em qualquer lugar acaba com o gesto, dentro da Home ou fora dela.
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.release(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.release(cx)),
            )
            .child(
                div()
                    .id("home")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .on_scroll(cx.listener(|this, _, _, cx| this.follow(cx)))
                    .px(px(PADDING))
                    // A barra fica por cima, e o fim da grade não pode ficar debaixo dela.
                    .pb(px(96.))
                    .child(
                        div()
                            .h(px(TITLE))
                            .flex()
                            .items_center()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(nav::HOME),
                    )
                    .when_some(content, |this, content| this.child(content)),
            )
            .vertical_scrollbar(&self.scroll)
            .when(self.tiles.is_some() && !self.failed, |this| {
                this.child(self.toolbar(cx))
            })
            .when(picking, |this| this.child(self.picker(cx)))
    }
}
