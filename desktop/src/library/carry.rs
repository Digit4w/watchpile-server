//! Levar uma obra para outro lugar da lista em que ela está, com o mouse ou pelas setas.
use super::shelf::{Event, Shelf};
use crate::theme::{CHROME, chrome_ease};
use gpui_kit::base::AutoScroll;
use gpui_kit::base::motion::{Transition, transition};
use gpui_kit::*;
use std::ops::Range;
use std::time::{Duration, Instant};
use watchpile_server::api::Entry;

/// Por onde se pega uma obra para mudá-la de lugar. Quem sabe se a ordem é da pessoa é
/// a tela.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Grab {
    #[default]
    Never,
    /// Pela alça da linha.
    Handle,
    /// Pela carta inteira, enquanto o menu dela deixar isso ligado.
    Card(bool),
}

/// O que o GPUI carrega durante o arrasto. O gesto mesmo mora na lista.
pub struct Carried;

/// Onde cada obra fica no conteúdo da lista, e a rolagem dele.
#[derive(Clone)]
pub struct Slots {
    columns: usize,
    step: Size<Pixels>,
    item: Size<Pixels>,
    scroll: ScrollHandle,
    /// Quando quem rola é a página inteira, onde a lista começa nela.
    page: Option<Point<Pixels>>,
    /// O que cobre as duas pontas do que rola.
    covered: Range<Pixels>,
}

impl Slots {
    pub fn new(columns: usize, item: Size<Pixels>, gap: f32, scroll: ScrollHandle) -> Self {
        Self {
            columns,
            step: size(item.width + px(gap), item.height + px(gap)),
            item,
            scroll,
            page: None,
            // O vão da última fileira passa do fim da lista.
            covered: px(0.)..px(gap),
        }
    }

    /// A lista é um pedaço de uma página, que tem o topo coberto.
    pub fn in_page(self, start: Point<Pixels>, covered: Pixels) -> Self {
        Self {
            page: Some(start),
            covered: covered..px(0.),
            ..self
        }
    }

    /// Uma fileira só, que anda para o lado.
    pub fn strip(item: Size<Pixels>, gap: f32, scroll: ScrollHandle) -> Self {
        Self {
            covered: px(0.)..px(0.),
            ..Self::new(usize::MAX, item, gap, scroll)
        }
    }

    fn is_strip(&self) -> bool {
        self.columns == usize::MAX
    }

    fn at(&self, index: usize) -> Point<Pixels> {
        let (column, row) = (index % self.columns, index / self.columns);
        point(self.step.width * column, self.step.height * row)
    }

    /// O lugar mais perto de onde a obra está.
    fn nearest(&self, at: Point<Pixels>, count: usize) -> usize {
        let steps = |along: Pixels, step: Pixels| (along.max(px(0.)) / step).round() as usize;
        let column = steps(at.x, self.step.width).min(self.columns - 1);
        let row = if self.is_strip() {
            0
        } else {
            steps(at.y, self.step.height) * self.columns
        };
        (row + column).min(count.saturating_sub(1))
    }

    /// Onde o canto da obra pode estar: dentro da lista, e do pedaço dela que aparece.
    fn hold_in(&self, at: Point<Pixels>, count: usize) -> Point<Pixels> {
        let last = count.saturating_sub(1);
        let end = point(
            self.at(last.min(self.columns - 1)).x,
            self.at(last / self.columns * self.columns.min(last + 1)).y,
        );
        let seen = self.seen();
        let from = seen.origin - self.origin();
        let seen = seen.size;
        let within = |at: Pixels, from: Pixels, seen: Pixels, item: Pixels, end: Pixels| {
            at.min(from + seen - item).min(end).max(from).max(px(0.))
        };
        point(
            within(at.x, from.x, seen.width, self.item.width, end.x),
            within(at.y, from.y, seen.height, self.item.height, end.y),
        )
    }

    /// O que aparece do que rola.
    fn seen(&self) -> Bounds<Pixels> {
        let mut seen = self.scroll.bounds();
        seen.origin.y += self.covered.start;
        seen.size.height -= self.covered.start + self.covered.end;
        seen
    }

    fn start(&self) -> Point<Pixels> {
        self.page.unwrap_or_default()
    }

    /// O canto da lista, na janela.
    fn origin(&self) -> Point<Pixels> {
        self.scroll.bounds().origin + self.scroll.offset() + self.start()
    }

    /// Anda com a lista enquanto o ponteiro está na borda.
    fn pull(&self, by: Pixels) {
        let now = self.scroll.offset();
        if self.is_strip() {
            return self.scroll_to(now - point(by / 3., px(0.)));
        }
        if let Some(start) = self.page {
            // Com o começo da lista à vista, não há o que buscar mais acima.
            if by > px(0.) || start.y + now.y < self.covered.start {
                self.scroll_to(now - point(px(0.), by));
            }
            return;
        }
        // O passo é o de uma página, e uma lista de widget é bem menor.
        self.scroll_to(now - point(px(0.), by / 3.));
    }

    fn scroll_to(&self, at: Point<Pixels>) {
        let most = self.scroll.max_offset();
        let at = point(at.x.clamp(-most.x, px(0.)), at.y.clamp(-most.y, px(0.)));
        self.scroll.set_offset(at);
    }

    /// Rola só o que falta para a obra aparecer inteira.
    fn reveal(&self, index: usize) {
        let (at, seen) = (self.at(index) + self.start(), self.seen().size);
        let (now, top) = (self.scroll.offset(), self.covered.start);
        let nudge = |now: Pixels, at: Pixels, item: Pixels, seen: Pixels| {
            now.min(seen - at - item).max(-at)
        };
        self.scroll_to(point(
            nudge(now.x, at.x, self.item.width, seen.width),
            nudge(now.y - top, at.y, self.item.height, seen.height) + top,
        ));
    }
}

struct Carry {
    id: i64,
    from: usize,
    /// Onde o ponteiro a pegou, em relação ao canto dela.
    grabbed: Point<Pixels>,
    pointer: Point<Pixels>,
    /// O canto dela, no conteúdo da lista.
    held: Point<Pixels>,
    #[expect(dead_code)]
    escape: Subscription,
}

#[derive(Default)]
pub struct Order {
    pub grab: Grab,
    pub slots: Option<Slots>,
    /// Onde o botão do mouse desceu.
    pub pressed: Point<Pixels>,
    carry: Option<Carry>,
    /// A lista que anda quando o ponteiro chega na borda.
    pull: AutoScroll,
    /// Quando uma obra mudou de lugar pela última vez.
    placed: Option<Instant>,
}

/// Onde desenhar uma obra, em relação ao lugar dela.
#[derive(Clone, Copy, Default)]
pub struct Shift {
    pub by: Point<Pixels>,
    /// Ela está na mão, e o lugar fica vazio.
    pub away: bool,
}

impl Order {
    pub fn carrying(&self) -> bool {
        self.carry.is_some()
    }

    /// As vizinhas deslizam para o lugar novo.
    pub fn shift(&self, id: i64, index: usize, window: &mut Window, cx: &mut App) -> Shift {
        let Some(slots) = self.slots.as_ref().filter(|_| self.grab != Grab::Never) else {
            return Shift::default();
        };
        let (slot, now) = (slots.at(index), cx.background_executor().now());
        let held = self.carry.as_ref().filter(|carry| carry.id == id);
        let moving = self.carry.is_some() || self.placed.is_some_and(|at| now - at < CHROME);
        let pace = if moving && held.is_none() {
            CHROME
        } else {
            Duration::ZERO
        };
        let at = transition(
            ElementId::from(("slot", id as usize)),
            held.map_or(slot, |carry| carry.held),
            Transition::new(pace).ease(chrome_ease()),
            window,
            cx,
        );
        Shift {
            by: at - slot,
            away: held.is_some(),
        }
    }
}

impl Shelf {
    fn index(&self, id: i64) -> Option<usize> {
        self.entries
            .iter()
            .flatten()
            .position(|entry| entry.id == id)
    }

    fn place(&mut self, from: usize, to: usize) {
        if let Some(entries) = self.entries.as_mut().filter(|_| from != to) {
            let entry = entries.remove(from);
            entries.insert(to.min(entries.len()), entry);
        }
    }

    pub fn grab_by(&mut self, grab: Grab, cx: &mut Context<Self>) {
        self.let_go(cx);
        self.order.grab = grab;
        cx.notify();
    }

    pub fn pick_up(&mut self, id: i64, cx: &mut Context<Self>) {
        let (Some(from), Some(slots)) = (self.index(id), &self.order.slots) else {
            return;
        };
        let (held, pointer) = (slots.at(from), self.order.pressed);
        let grabbed = pointer - slots.origin() - held;
        let shelf = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_active_drag(window);
                cx.stop_propagation();
                shelf.update(cx, |this, cx| this.let_go(cx)).ok();
            }
        });
        self.open = None;
        self.order.carry = Some(Carry {
            id,
            from,
            grabbed,
            pointer,
            held,
            escape,
        });
        cx.notify();
    }

    pub fn carry_to(&mut self, to: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(carry), Some(slots)) = (&mut self.order.carry, &self.order.slots) else {
            return;
        };
        carry.pointer = to;
        let seen = slots.seen();
        let pull = if slots.is_strip() {
            let turned = Bounds::new(
                point(seen.origin.y, seen.origin.x),
                size(seen.size.height, seen.size.width),
            );
            AutoScroll::compute_delta(to.x, turned)
        } else {
            AutoScroll::compute_delta(to.y, seen)
        };
        self.follow(cx);
        cx.set_active_drag_cursor_style(CursorStyle::ClosedHand, window);
        self.order.pull.set(pull, cx, |by, this: &mut Self, cx| {
            if let Some(slots) = &this.order.slots {
                slots.pull(by);
            }
            this.follow(cx);
        });
    }

    /// Abre o lugar mais perto do ponteiro. A lista pode ter rolado sem ele andar.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let count = self.len();
        let (Some(carry), Some(slots)) = (&mut self.order.carry, &self.order.slots) else {
            return;
        };
        carry.held = slots.hold_in(carry.pointer - slots.origin() - carry.grabbed, count);
        let (id, to) = (carry.id, slots.nearest(carry.held, count));
        if let Some(from) = self.index(id) {
            self.place(from, to);
        }
        cx.notify();
    }

    /// Desiste: ela volta para onde estava.
    pub fn let_go(&mut self, cx: &mut Context<Self>) {
        if let Some(carry) = self.end_carry(cx)
            && let Some(at) = self.index(carry.id)
        {
            self.place(at, carry.from);
        }
    }

    fn end_carry(&mut self, cx: &mut Context<Self>) -> Option<Carry> {
        let carry = self.order.carry.take()?;
        self.order.pull.stop();
        self.order.placed = Some(cx.background_executor().now());
        cx.notify();
        Some(carry)
    }

    pub fn put_down(&mut self, cx: &mut Context<Self>) {
        if let Some(carry) = self.end_carry(cx)
            && self.index(carry.id).is_some_and(|at| at != carry.from)
        {
            self.tell(carry.id, cx);
        }
    }

    fn tell(&self, id: i64, cx: &mut Context<Self>) {
        if let Some(at) = self.index(id) {
            let before = at.checked_sub(1);
            let after = before.and_then(|at| Some(self.entries.as_ref()?.get(at)?.id));
            cx.emit(Event::Placed { id, after });
        }
    }

    /// Um passo para o lado que a seta aponta. Fora da lista não há passo.
    pub fn step(&mut self, id: i64, key: &str, cx: &mut Context<Self>) -> bool {
        let (Some(from), Some(slots)) = (self.index(id), &self.order.slots) else {
            return false;
        };
        let by = match key {
            "left" if slots.columns > 1 => -1,
            "right" if slots.columns > 1 => 1,
            "up" if !slots.is_strip() => -(slots.columns as isize),
            "down" if !slots.is_strip() => slots.columns as isize,
            _ => return false,
        };
        let to = from.checked_add_signed(by).filter(|to| *to < self.len());
        if let Some(to) = to.filter(|_| self.order.carry.is_none()) {
            slots.reveal(to);
            self.place(from, to);
            self.order.placed = Some(cx.background_executor().now());
            self.tell(id, cx);
            cx.notify();
        }
        true
    }

    /// A obra na mão, e onde ela está em relação a quem a desenha: a página rola com ela
    /// dentro, e uma lista a põe por cima do que rola.
    pub fn in_hand(&self) -> Option<(&Entry, Point<Pixels>)> {
        let (carry, slots) = (self.order.carry.as_ref()?, self.order.slots.as_ref()?);
        let rolled = if slots.page.is_some() {
            Point::default()
        } else {
            slots.scroll.offset()
        };
        Some((self.entry(carry.id)?, carry.held + rolled))
    }
}

#[cfg(test)]
mod tests {
    use super::Slots;
    use core::prelude::v1::test;
    use gpui_kit::{ScrollHandle, point, px, size};

    #[test]
    fn a_title_goes_to_the_nearest_slot() {
        let grid = Slots::new(3, size(px(140.), px(200.)), 16., ScrollHandle::new());
        assert_eq!(grid.at(4), point(px(156.), px(216.)));
        for (x, y, slot) in [
            (0., 0., 0),
            (80., 100., 1),
            (300., 120., 5),
            (300., 900., 6),
        ] {
            assert_eq!(grid.nearest(point(px(x), px(y)), 7), slot, "{x} {y}");
        }
        let strip = Slots::strip(size(px(133.), px(200.)), 16., ScrollHandle::new());
        assert_eq!(strip.at(4), point(px(596.), px(0.)));
        assert_eq!(strip.nearest(point(px(600.), px(400.)), 9), 4);
        assert_eq!(strip.nearest(point(px(9000.), px(0.)), 9), 8);
        let list = Slots::new(1, size(px(400.), px(56.)), 16., ScrollHandle::new());
        assert_eq!(list.at(3), point(px(0.), px(216.)));
        assert_eq!(list.nearest(point(px(90.), px(110.)), 9), 2);
    }
}
