//! Os arrastos da Home: levar um widget, puxar um canto dele, e trazer um do painel.
use super::arrange::{NARROWEST, Side, dragged, resized, widest};
use super::layout::{Frame, GAP, PITCH, Place, column, compact, height, shortest};
use super::widget::Tile;
use super::{Home, PADDING, TITLE};
use gpui_kit::base::AutoScroll;
use gpui_kit::*;
use serde_json::json;
use watchpile_server::api::Kind;

/// Meia largura, e a altura de uma fileira de cartas.
const NEW: (i64, i64) = (6, 4);

/// O que o GPUI carrega durante um arrasto. O gesto mesmo mora na Home.
pub struct Held;

/// O que se desenha sob o ponteiro quando é o próprio widget que o segue.
pub struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Grip {
    Move,
    Resize(Side),
    /// Um widget que ainda não existe, vindo do painel.
    New(Kind),
}

pub struct Gesture {
    grip: Grip,
    pub moving: usize,
    /// A grade como estava: cada passo se calcula a partir dela.
    before: Vec<Place>,
    pub now: Vec<Place>,
    /// Onde o ponteiro pegou, em relação à grade.
    grabbed: Point<Pixels>,
    pointer: Point<Pixels>,
    /// O widget preso ao ponteiro.
    pub held: Option<Frame>,
    /// O widget do painel já está em cima da grade.
    pub over: bool,
    #[expect(dead_code)]
    escape: Subscription,
}

impl Gesture {
    /// O lugar em que ele cai se soltar agora.
    pub fn landing(&self) -> Option<Place> {
        self.over.then(|| self.now[self.moving])
    }

    /// Sobra embaixo, para soltar depois do último.
    pub fn room(&self) -> Pixels {
        let tallest = self.before.iter().map(|place| place.h).max().unwrap_or(0);
        height(&self.before) + px((tallest + 1) as f32 * PITCH)
    }
}

impl Home {
    /// A grade como aparece sem gesto nenhum.
    pub fn places(&self, cx: &App) -> Vec<Place> {
        let tiles = self.tiles.iter().flatten();
        let mut places: Vec<_> = tiles
            .map(|(tile, _)| Place::of(&tile.read(cx).widget))
            .collect();
        compact(&mut places);
        places
    }

    /// Os lugares de hoje e, embaixo de todos, o de um widget que chega.
    pub fn with_new(&self, cx: &App) -> Vec<Place> {
        let mut places = self.places(cx);
        let y = places.iter().map(Place::bottom).max().unwrap_or(0);
        let (w, h) = NEW;
        places.push(Place { x: 0, y, w, h });
        places
    }

    fn origin(&self) -> Point<Pixels> {
        self.scroll.bounds().origin + self.scroll.offset() + point(px(PADDING), px(TITLE))
    }

    pub fn grab_tile(
        &mut self,
        grip: Grip,
        tile: &Entity<Tile>,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let mut tiles = self.tiles.iter().flatten();
        if let Some(index) = tiles.position(|(other, _)| other == tile) {
            self.grab(grip, index, pointer, cx);
        }
    }

    pub fn grab(
        &mut self,
        grip: Grip,
        moving: usize,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let before = match grip {
            Grip::New(_) => self.with_new(cx),
            _ => self.places(cx),
        };
        let home = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_active_drag(window);
                cx.stop_propagation();
                home.update(cx, |home, cx| home.let_go(cx)).ok();
            }
        });
        self.unarranged = false;
        self.gesture = Some(Gesture {
            grip,
            moving,
            now: before.clone(),
            held: None,
            over: !matches!(grip, Grip::New(_)),
            before,
            grabbed: pointer - self.origin(),
            pointer,
            escape,
        });
        cx.notify();
    }

    pub fn let_go(&mut self, cx: &mut Context<Self>) {
        self.gesture = None;
        self.pull.stop();
        cx.notify();
    }

    pub fn drag_to(&mut self, pointer: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        gesture.pointer = pointer;
        let cursor = match gesture.grip {
            Grip::Resize(Side::Right) => CursorStyle::ResizeUpLeftDownRight,
            Grip::Resize(Side::Left) => CursorStyle::ResizeUpRightDownLeft,
            Grip::Move | Grip::New(_) => CursorStyle::ClosedHand,
        };
        self.follow(cx);
        cx.set_active_drag_cursor_style(cursor, window);
        // Perto da borda a página anda sozinha, e o widget com ela.
        let over = self.gesture.as_ref().is_some_and(|gesture| gesture.over);
        let pull = AutoScroll::compute_delta(pointer.y, self.scroll.bounds()).filter(|_| over);
        self.pull.set(pull, cx, |by, this: &mut Self, cx| {
            let (at, end) = (this.scroll.offset(), this.scroll.max_offset().y);
            let y = (at.y - by).clamp(-end, px(0.));
            this.scroll.set_offset(point(at.x, y));
            this.follow(cx);
        });
    }

    /// Refaz a grade para onde o ponteiro está. A página pode ter rolado sem ele andar.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let (origin, width) = (self.origin(), self.width);
        let shown = self.scroll.bounds();
        let covered = self.covered();
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let (moving, before) = (gesture.moving, &gesture.before);
        let from = before[moving];
        let start = from.frame().bounds(width);
        let at = gesture.pointer - origin;
        let moved = at - gesture.grabbed;
        let column = column(width);
        let cells = |across: Pixels, down: Pixels| (f32::from(across) / column, down / px(PITCH));
        match gesture.grip {
            Grip::Move => {
                let left = (start.origin.x + moved.x).clamp(px(0.), px(width) - start.size.width);
                let top = (start.origin.y + moved.y).clamp(px(0.), height(before) + px(GAP));
                let (x, y) = cells(left, top);
                gesture.now = dragged(before, moving, x.round() as i64, y.round() as i64);
                gesture.held = Some(Frame {
                    x,
                    y,
                    ..from.frame()
                });
            }
            Grip::Resize(side) => {
                let Some((tile, _)) = self.tiles.iter().flatten().nth(moving) else {
                    return;
                };
                let kind = tile.read(cx).widget.r#type;
                let across = match side {
                    Side::Right => moved.x,
                    Side::Left => -moved.x,
                };
                let gap = px(GAP);
                let (w, h) = cells(
                    start.size.width + across + gap,
                    start.size.height + moved.y + gap,
                );
                let (wide, high) = (w.round() as i64, h.round() as i64);
                gesture.now = resized(before, moving, kind, side, wide, high);
                let most = widest(before, moving, side, gesture.now[moving].h);
                let w = w.clamp(NARROWEST as f32, most as f32);
                let least = shortest(kind) as f32;
                gesture.held = Some(Frame {
                    x: match side {
                        Side::Right => from.x as f32,
                        Side::Left => from.right() as f32 - w,
                    },
                    y: from.y as f32,
                    w,
                    h: if kind == Kind::Scroll {
                        least
                    } else {
                        h.max(least)
                    },
                });
            }
            Grip::New(_) => {
                let pointer = gesture.pointer;
                gesture.over = shown.contains(&pointer) && pointer.x < shown.right() - covered;
                gesture.now.clone_from(before);
                if gesture.over {
                    let (x, y) = cells(at.x, at.y);
                    let x = (x - from.w as f32 / 2.).round() as i64;
                    let end = from.y;
                    gesture.now = dragged(before, moving, x.max(0), (y as i64).clamp(0, end));
                }
            }
        }
        cx.notify();
    }

    pub fn release(&mut self, cx: &mut Context<Self>) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        self.let_go(cx);
        match gesture.grip {
            Grip::New(kind) if gesture.over => self.add(kind, gesture.now, true, cx),
            Grip::New(_) => {}
            Grip::Move | Grip::Resize(_) => self.settle(&gesture.now, cx),
        }
    }

    /// Põe cada widget no lugar novo, e grava se algum mudou.
    pub fn settle(&mut self, places: &[Place], cx: &mut Context<Self>) {
        let mut changed = false;
        let mut layout = Vec::new();
        for ((tile, _), place) in self.tiles.iter().flatten().zip(places) {
            tile.update(cx, |tile, cx| {
                let widget = &mut tile.widget;
                let Place { x, y, w, h } = *place;
                if (widget.x, widget.y, widget.w, widget.h) != (x, y, w, h) {
                    (widget.x, widget.y, widget.w, widget.h) = (x, y, w, h);
                    changed = true;
                    cx.notify();
                }
                layout.push(json!({ "id": widget.id, "x": x, "y": y, "w": w, "h": h }));
            });
        }
        if !changed {
            return;
        }
        // Uma arrumação espera a anterior, senão a mais velha poderia ficar por último.
        self.saving += 1;
        let before = std::mem::replace(&mut self.writing, Task::ready(()));
        let client = self.client.clone();
        self.writing = cx.spawn(async move |this, cx| {
            before.await;
            let writing = cx.background_spawn(async move { client.arrange_widgets(layout) });
            let saved = writing.await;
            this.update(cx, |this, cx| {
                this.saving -= 1;
                this.arranged += 1;
                if saved.is_err() {
                    // O que vale é o que o servidor tem.
                    this.unarranged = true;
                    this.load(cx);
                }
            })
            .ok();
        });
        cx.notify();
    }
}
