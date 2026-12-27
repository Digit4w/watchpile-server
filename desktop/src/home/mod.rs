//! `/`: os widgets que a pessoa escolheu, cada um com o seu recorte da biblioteca.
mod edit;
mod layout;
mod settings;
mod widget;

use crate::client::{Client, Failure};
use crate::copy::{error, home as copy, nav};
use crate::library::shelf::{self, Vocabulary};
use crate::shell::SIDEBAR;
use crate::theme::ActivePalette as _;
use crate::widgets::notice;
use edit::Mode;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use layout::{Place, compact, height};
use settings::Removed;
use std::sync::Arc;
use watchpile_server::api::{Entry, MediaType, Pile, Widget};
use widget::Tile;

const PADDING: f32 = 32.;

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
    tiles: Option<Vec<(Entity<Tile>, [Subscription; 2])>>,
    mode: Mode,
    adding: bool,
    /// O servidor recusou o último widget.
    unadded: bool,
    /// O widget que acabou de nascer, até ele aparecer.
    newest: Option<i64>,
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
            failed: false,
            scroll: ScrollHandle::new(),
            loading: Task::ready(()),
        }
    }

    /// Relê tudo. Enquanto a resposta não chega, fica o que já está na tela.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move {
            let vocabulary = Vocabulary::load(&client)?;
            Ok((vocabulary, client.widgets()?, client.piles()?))
        });
        self.loading = cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.failed = false;
                match answer {
                    Ok((vocabulary, widgets, piles)) => {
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

    /// O widget que já estava na tela continua sendo o mesmo, com a rolagem dele.
    fn arrange(
        &mut self,
        vocabulary: Arc<Vocabulary>,
        widgets: Vec<Widget>,
        piles: Arc<[Pile]>,
        cx: &mut Context<Self>,
    ) {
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
                    let tile = cx.new(|cx| Tile::new(self.client.clone(), widget.clone(), cx));
                    let leaving = cx.subscribe(&tile, |this, tile, _: &Removed, cx| {
                        let gone = tile.entity_id();
                        if let Some(tiles) = &mut this.tiles {
                            tiles.retain(|(tile, _)| tile.entity_id() != gone);
                        }
                        cx.notify();
                    });
                    let shelf = tile.read(cx).shelf.clone();
                    let listening = cx.subscribe(&shelf, |this, _, event, cx| {
                        this.hear(event, cx);
                    });
                    (tile, [listening, leaving])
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
        for (tile, _) in self.tiles.iter().flatten() {
            let shelf = tile.read(cx).shelf.clone();
            shelf.update(cx, |shelf, cx| {
                shelf.close_panel(cx);
                shelf.rest(window, cx);
            });
        }
    }

    fn grid(
        &self,
        tiles: &[(Entity<Tile>, [Subscription; 2])],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let width = f32::from(window.viewport_size().width - SIDEBAR) - PADDING * 2.;
        let mut places: Vec<_> = tiles
            .iter()
            .map(|(tile, _)| Place::of(&tile.read(cx).widget))
            .collect();
        compact(&mut places);
        div()
            .relative()
            .w_full()
            .h(height(&places))
            .children(tiles.iter().zip(&places).map(|((tile, _), place)| {
                let at = place.bounds(width);
                tile.update(cx, |tile, _| tile.size = at.size);
                div()
                    .absolute()
                    .left(at.origin.x)
                    .top(at.origin.y)
                    .w(at.size.width)
                    .h(at.size.height)
                    .child(tile.clone())
            }))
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
        let content = match &self.tiles {
            _ if self.failed => Some(Self::failure(cx)),
            Some(tiles) if tiles.is_empty() => {
                let add = Button::new("add-first-widget")
                    .primary()
                    .label(copy::ADD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch(Mode::Editing { picker: true }, cx);
                    }));
                Some(notice(copy::EMPTY, copy::EMPTY_BODY, line, cx).child(add))
            }
            Some(tiles) => Some(self.grid(tiles, window, cx)),
            None => None,
        };
        let picking = self.mode == (Mode::Editing { picker: true });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .id("home")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(PADDING))
                    // A barra fica por cima, e o fim da grade não pode ficar debaixo dela.
                    .pb(px(96.))
                    .child(
                        div()
                            .h(px(72.))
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
