//! Um widget: o nome, e as obras do recorte dele numa lista, em cartas ou numa fita.
use super::Home;
use super::arrange::Side;
use super::gesture::{Grip, Held};
use super::layout::{GAP, HEADER, HEADER_GAP, INSET};
use super::settings::Panel;
use crate::assets::icon;
use crate::client::Client;
use crate::copy::{error, home as copy};
use crate::library::carry::{Carried, Grab, Slots};
use crate::library::fit::Grid;
use crate::library::shelf::{self, Shelf, Vocabulary};
use crate::theme::{ActivePalette as _, RADIUS_LG, chrome_motion};
use crate::widgets::{Nothing, hint};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use watchpile_server::api::{Entry, Kind, Pile, Widget};

const LINE: Pixels = px(56.);
const LINE_COVER: Size<Pixels> = size(px(36.), px(54.));
/// A carta da fita tem a menor largura: aqui não há fileira a preencher.
const CARD: Size<Pixels> = size(px(133.33), px(200.));

pub struct Tile {
    pub home: WeakEntity<Home>,
    pub client: Client,
    pub widget: Widget,
    /// O nome que se mandou gravar por último.
    pub name: Option<String>,
    pub piles: Arc<[Pile]>,
    pub shelf: Entity<Shelf>,
    failed: bool,
    /// O lugar que a Home deu a ele.
    pub size: Size<Pixels>,
    list: UniformListScrollHandle,
    strip: ScrollHandle,
    /// Onde a rolagem de dentro estava no último giro da roda.
    rolled: Rc<Cell<Point<Pixels>>>,
    loading: Task<()>,
    pub editing: bool,
    pub panel: Option<Panel>,
    /// Quantas mudanças do widget estão no ar.
    pub saving: usize,
    pub writing: Task<()>,
    /// A última não se gravou.
    pub unsaved: bool,
    pub leaving: bool,
    /// Onde o botão do mouse desceu numa alça.
    pressed: Point<Pixels>,
    /// Quantas mudanças de ordem estão a caminho do servidor.
    placing: usize,
    placed: Task<()>,
    _shelf: [Subscription; 2],
}

impl Tile {
    pub fn new(
        home: WeakEntity<Home>,
        client: Client,
        widget: Widget,
        cx: &mut Context<Self>,
    ) -> Self {
        let shelf = cx.new(|cx| Shelf::new(client.clone(), cx));
        Self {
            home,
            client,
            name: widget.title.clone(),
            widget,
            piles: Arc::new([]),
            _shelf: [
                cx.observe(&shelf, |_, _, cx| cx.notify()),
                cx.subscribe(&shelf, |this, _, event, cx| {
                    if let shelf::Event::Placed { id, after } = *event {
                        this.place(id, after, cx);
                    }
                }),
            ],
            shelf,
            failed: false,
            size: Size::default(),
            list: UniformListScrollHandle::new(),
            strip: ScrollHandle::new(),
            rolled: Rc::default(),
            loading: Task::ready(()),
            editing: false,
            panel: None,
            saving: 0,
            writing: Task::ready(()),
            unsaved: false,
            leaving: false,
            pressed: Point::default(),
            placing: 0,
            placed: Task::ready(()),
        }
    }

    /// O que o servidor diz dele agora.
    pub fn set(
        &mut self,
        widget: Widget,
        piles: Arc<[Pile]>,
        vocabulary: Arc<Vocabulary>,
        cx: &mut Context<Self>,
    ) {
        self.piles = piles;
        self.shelf
            .update(cx, |shelf, _| shelf.vocabulary = vocabulary);
        self.become_widget(widget, cx);
    }

    pub fn become_widget(&mut self, widget: Widget, cx: &mut Context<Self>) {
        // Um nome que ainda vai se gravar não volta atrás.
        if self.saving == 0 {
            self.name.clone_from(&widget.title);
        }
        self.widget = widget;
        let cards = matches!(self.widget.r#type, Kind::Grid | Kind::Scroll);
        self.shelf.update(cx, |shelf, cx| match shelf.order.grab {
            Grab::Card(_) if cards => {}
            _ if cards => shelf.grab_by(Grab::Card(false), cx),
            Grab::Handle => {}
            _ => shelf.grab_by(Grab::Handle, cx),
        });
        self.load(cx);
    }

    /// As cartas voltam a abrir a obra.
    pub fn stop_reordering(&self, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| {
            if shelf.order.grab == Grab::Card(true) {
                shelf.grab_by(Grab::Card(false), cx);
            }
        });
    }

    fn reordering(&self, cx: &App) -> bool {
        self.shelf.read(cx).order.grab == Grab::Card(true)
    }

    fn place(&mut self, id: i64, after: Option<i64>, cx: &mut Context<Self>) {
        // Uma leitura que já saiu traria a ordem de antes.
        self.loading = Task::ready(());
        self.placing += 1;
        let before = std::mem::replace(&mut self.placed, Task::ready(()));
        let (client, widget) = (self.client.clone(), self.widget.id);
        self.placed = cx.spawn(async move |this, cx| {
            before.await;
            let writing =
                cx.background_spawn(async move { client.place_in_widget(widget, id, after) });
            // Recusada ou não, a releitura traz o que o servidor tem.
            writing.await.ok();
            this.update(cx, |this, cx| {
                this.placing -= 1;
                this.load(cx);
            })
            .ok();
        });
    }

    /// De onde as obras vêm: as pilhas, ou a biblioteca.
    fn source(&self) -> String {
        let piles = self.piles.iter();
        let names: Vec<_> = piles
            .filter(|pile| self.widget.pile_ids.contains(&pile.id))
            .map(|pile| pile.name.as_str())
            .collect();
        if names.is_empty() {
            copy::WHOLE_LIBRARY.to_owned()
        } else {
            names.join(" · ")
        }
    }

    /// Relê as obras, com as de antes na tela até a resposta chegar.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        // Com uma mudança de ordem no ar, é ela que relê quando chega.
        if self.widget.r#type == Kind::Stats || self.placing > 0 {
            return;
        }
        let (client, id) = (self.client.clone(), self.widget.id);
        let asking = cx.background_spawn(async move { client.widget_entries(id) });
        self.loading = cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.failed = answer.is_err();
                if let Ok(entries) = answer {
                    this.shelf
                        .update(cx, |shelf, cx| shelf.show_all(entries, cx));
                }
                cx.notify();
            })
            .ok();
        });
    }

    pub fn replace(&self, entry: Entry, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.replace(entry, cx));
    }

    pub fn forget(&self, id: i64, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.forget(id, cx));
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let derived = format!("{} · {}", copy::kind(self.widget.r#type), self.source());
        let name = self.widget.title.clone().unwrap_or_else(|| derived.clone());
        div()
            .h(px(HEADER))
            .mb(px(HEADER_GAP))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .when(self.editing, |this| this.child(self.handle(cx)))
            .child(
                div()
                    .id("name")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .role(Role::Heading)
                    .aria_label(name.clone())
                    .tooltip(hint(derived))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.palette().faint)
                    .child(name.to_uppercase())
                    .test_support(),
            )
            .when(self.editing, |this| this.child(self.controls(cx)))
            .when(self.reordering(cx), |this| {
                let done = Button::new("reordered")
                    .outline()
                    .xsmall()
                    .label(copy::DONE)
                    .accessibility_label(copy::REORDERED)
                    .on_click(cx.listener(|this, _, _, cx| this.stop_reordering(cx)));
                this.child(done)
            })
    }

    /// Uma parte dele por onde o ponteiro o pega.
    fn grip(id: &'static str, grip: Grip, cx: &mut Context<Self>) -> Stateful<Div> {
        let tile = cx.entity();
        div()
            .id(id)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| this.pressed = event.position),
            )
            .on_drag(Held, move |_, _, _, cx| {
                let this = tile.read(cx);
                let (home, at) = (this.home.clone(), this.pressed);
                home.update(cx, |home, cx| home.grab_tile(grip, &tile, at, cx))
                    .ok();
                cx.new(|_| Nothing)
            })
    }

    fn handle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let color = cx.palette().faint;
        Self::grip("drag-widget", Grip::Move, cx)
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .cursor(CursorStyle::OpenHand)
            .tooltip(hint(copy::DRAG))
            .child(icon("icons/grip-vertical.svg", 14., color))
            .test_support()
    }

    fn corner(side: Side, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let (id, glyph, cursor) = match side {
            Side::Left => (
                "resize-left",
                "resize-left.svg",
                CursorStyle::ResizeUpRightDownLeft,
            ),
            Side::Right => (
                "resize-right",
                "resize-right.svg",
                CursorStyle::ResizeUpLeftDownRight,
            ),
        };
        Self::grip(id, Grip::Resize(side), cx)
            .absolute()
            .bottom_0()
            .map(|this| match side {
                Side::Left => this.left_0(),
                Side::Right => this.right_0(),
            })
            .size_5()
            .flex()
            .items_center()
            .justify_center()
            .cursor(cursor)
            .tooltip(hint(copy::RESIZE))
            .child(icon(glyph, 12., palette.faint))
            .test_support()
    }

    fn inside(&self) -> Size<Pixels> {
        size(
            self.size.width - px(INSET * 2.),
            self.size.height - px(INSET * 2. + HEADER + HEADER_GAP),
        )
    }

    fn grid(&self) -> Grid {
        Grid::new(self.inside().width.into(), false)
    }

    fn slots(&self) -> Slots {
        let list = || self.list.0.borrow().base_handle.clone();
        match self.widget.r#type {
            Kind::Scroll => Slots::strip(CARD, GAP, self.strip.clone()),
            Kind::Grid => {
                let grid = self.grid();
                let slot = size(px(grid.slot), grid.card.height);
                Slots::new(grid.columns, slot, GAP, list())
            }
            _ => Slots::new(1, size(self.inside().width, LINE), GAP, list()),
        }
    }

    fn carried(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (kind, grid, width) = (self.widget.r#type, self.grid(), self.inside().width);
        self.shelf.update(cx, |shelf, cx| match kind {
            Kind::List => shelf.carried(size(width, LINE), cx, |entry, cx| entry.line(width, cx)),
            Kind::Grid => {
                let slot = size(px(grid.slot), grid.card.height);
                shelf.carried(slot, cx, |entry, cx| entry.card(grid.card, false, cx))
            }
            _ => shelf.carried(CARD, cx, |entry, cx| entry.card(CARD, false, cx)),
        })
    }

    fn put_down(&self, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.put_down(cx));
    }

    fn rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (kind, grid, width) = (self.widget.r#type, self.grid(), self.inside().width);
        let rows = self.shelf.update(cx, |shelf, cx| {
            if kind == Kind::Grid {
                return shelf.cards(rows, grid, false, window, cx);
            }
            shelf.lines(rows, Some(LINE_COVER), window, cx, |entry, cx| {
                let slot = size(width, LINE);
                div()
                    .pb(px(GAP))
                    .child(entry.slot(slot, cx, |entry, cx| entry.line(width, cx)))
            })
        });
        rows.into_iter()
            .map(IntoElement::into_any_element)
            .collect()
    }

    /// A roda gira a lista de dentro, e a página só quando a lista não tem mais para
    /// onde ir.
    fn wheel(&self, inner: ScrollHandle) -> impl Fn(&ScrollEvent, &mut Window, &mut App) + use<> {
        let rolled = self.rolled.clone();
        move |_, _, cx| {
            let now = inner.offset();
            if rolled.replace(now) != now {
                cx.stop_propagation();
            }
        }
    }

    fn list(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let rows = match self.widget.r#type {
            Kind::Grid => count.div_ceil(self.grid().columns),
            _ => count,
        };
        let inner = self.list.0.borrow().base_handle.clone();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(self.wheel(inner))
            .child(
                // Cada linha traz o vão que a separa da próxima, e o da última fica
                // para fora.
                uniform_list("titles", rows, cx.processor(Self::rows))
                    .track_scroll(&self.list)
                    .w_full()
                    .h(self.inside().height + px(GAP)),
            )
            .vertical_scrollbar(&self.list)
            .into_any_element()
    }

    fn strip(&self, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let step = f32::from(CARD.width) + GAP;
        let shown = on_strip(
            -f32::from(self.strip.offset().x),
            self.inside().width.into(),
            count,
        );
        let room = |cards: usize| div().flex_none().w(px(cards as f32 * step));
        let (before, after) = (room(shown.start), room(count - shown.end));
        let cards = self
            .shelf
            .update(cx, |shelf, cx| shelf.strip(shown, CARD, window, cx));
        let strip = div()
            .id("strip")
            .size_full()
            .flex()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.strip)
            .child(before)
            .children(cards.into_iter().enumerate().map(|(index, card)| {
                div()
                    .flex_none()
                    .when(index > 0, |this| this.ml(px(GAP)))
                    .child(card)
            }))
            .child(after);
        div()
            .size_full()
            .on_scroll(self.wheel(self.strip.clone()))
            .child(strip)
            .into_any_element()
    }
}

/// As cartas da fita que aparecem.
fn on_strip(scrolled: f32, width: f32, count: usize) -> Range<usize> {
    let step = f32::from(CARD.width) + GAP;
    let first = (scrolled.max(0.) / step).floor() as usize;
    let last = ((scrolled.max(0.) + width) / step).ceil() as usize;
    first.min(count)..last.min(count)
}

impl Render for Tile {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let entries = self.shelf.read(cx).entries.as_ref().map(Vec::len);
        let note = match (self.widget.r#type, entries) {
            (Kind::Stats, _) => Some((copy::NOT_BUILT, palette.faint)),
            _ if self.failed => Some((error::TITLE, palette.danger)),
            (_, Some(0)) => Some((copy::NOTHING, palette.faint)),
            _ => None,
        };
        if self.shelf.read(cx).order.carrying() && !cx.has_active_drag() {
            // O GPUI pode ter largado o arrasto sem avisar.
            self.shelf.update(cx, |shelf, cx| shelf.let_go(cx));
        }
        let slots = self.slots();
        self.shelf
            .update(cx, |shelf, _| shelf.order.slots = Some(slots));
        let carried = self.carried(cx);
        let content = match (&note, entries) {
            (Some((text, color)), _) => {
                self.shelf.update(cx, |shelf, cx| shelf.rest(window, cx));
                let line = div().text_size(px(14.)).text_color(*color).child(*text);
                Some(line.into_any_element())
            }
            (None, Some(count)) if self.widget.r#type == Kind::Scroll => {
                Some(self.strip(count, window, cx))
            }
            (None, Some(count)) => Some(self.list(count, cx)),
            (None, None) => None,
        };
        let (leaving, reordering) = (self.leaving, self.reordering(cx));
        let motion = if leaving { "leave" } else { "enter" };
        div()
            .id(("widget", self.widget.id as usize))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .p(px(INSET))
            .rounded(RADIUS_LG)
            .bg(palette.card)
            // Sombra e não borda: a borda sairia de dentro da altura, e um pixel já
            // corta a última fileira.
            .shadow(vec![BoxShadow {
                color: if reordering {
                    palette.accent
                } else {
                    palette.line
                },
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(if reordering { 2. } else { 1. }),
                inset: false,
            }])
            .child(self.header(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(content)
                    .children(carried),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<Carried>, window, cx| {
                    this.shelf.update(cx, |shelf, cx| {
                        shelf.carry_to(event.event.position, window, cx);
                    });
                }),
            )
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.put_down(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.put_down(cx)),
            )
            .when(self.editing, |this| {
                this.child(Self::corner(Side::Left, cx))
                    .child(Self::corner(Side::Right, cx))
            })
            .test_support()
            .with_animation(motion, chrome_motion(), move |this, done| {
                let shown = if leaving { 1. - done } else { done };
                this.opacity(shown).top(px(4. * (1. - shown)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::on_strip;
    use core::prelude::v1::test;

    #[test]
    fn only_the_cards_in_view_are_drawn() {
        assert_eq!(on_strip(0., 440., 1000), 0..3);
        assert_eq!(on_strip(150., 440., 1000), 1..4);
        assert_eq!(on_strip(200., 440., 1000), 1..5);
        assert_eq!(on_strip(0., 440., 2), 0..2);
        assert_eq!(on_strip(9000., 440., 10), 10..10);
        assert_eq!(on_strip(-50., 440., 10), 0..3);
    }
}
