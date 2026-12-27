//! A ordem que a pessoa dá às obras da pilha. Só na ordenação manual: nas outras, a ordem
//! que está na tela não é a que se guarda.
use super::{EntrySort, Event, PADDING, PilePage};
use crate::copy::home as copy;
use crate::library::carry::{Carried, Grab, Slots};
use crate::prefs::ViewMode;
use gpui_kit::component::button::Button;
use gpui_kit::*;

impl PilePage {
    /// Por onde se pega uma obra: a linha tem onde pôr a alça, e a carta só vira uma
    /// quando o menu dela pede.
    pub fn set_grab(&self, cx: &mut Context<Self>) {
        let grab = match (self.sort, self.view.is_list()) {
            (EntrySort::Manual, true) => Grab::Handle,
            (EntrySort::Manual, false) => Grab::Card(false),
            _ => Grab::Never,
        };
        self.shelf.update(cx, |shelf, cx| shelf.grab_by(grab, cx));
    }

    pub fn has_handles(&self, cx: &App) -> bool {
        self.shelf.read(cx).order.grab == Grab::Handle
    }

    /// O que encerra o modo em que as cartas mudam de lugar.
    pub fn reordered(&self, cx: &mut Context<Self>) -> Option<Button> {
        (self.shelf.read(cx).order.grab == Grab::Card(true)).then(|| {
            Button::new("reordered")
                .outline()
                .h(px(36.))
                .label(copy::REORDERED)
                .on_click(cx.listener(|this, _, _, cx| this.set_grab(cx)))
        })
    }

    /// Diz à lista onde fica cada obra na página, que é quem rola.
    pub fn lay_out(&self, columns: usize, item: Size<Pixels>, gap: f32, cx: &mut Context<Self>) {
        let start = point(px(PADDING), self.rows_top.get());
        let covered = if self.stuck() {
            self.controls_height()
        } else {
            px(0.)
        };
        let slots = Slots::new(columns, item, gap, self.scroll.clone()).in_page(start, covered);
        self.shelf.update(cx, |shelf, cx| {
            if shelf.order.carrying() && !cx.has_active_drag() {
                // O GPUI pode ter largado o arrasto sem avisar.
                shelf.let_go(cx);
            }
            shelf.order.slots = Some(slots);
        });
    }

    /// A obra que está na mão, por cima das linhas.
    pub fn carried(
        &self,
        item: Size<Pixels>,
        card: Size<Pixels>,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let view = self.view;
        self.shelf.update(cx, |shelf, cx| {
            shelf.carried(item, cx, |entry, cx| match view {
                ViewMode::List | ViewMode::CompactList => entry.row(view, width, cx),
                _ => entry.card(card, false, cx),
            })
        })
    }

    pub fn put_down(&self, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.put_down(cx));
    }

    pub fn carry_to(
        &mut self,
        event: &DragMoveEvent<Carried>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shelf.update(cx, |shelf, cx| {
            shelf.carry_to(event.event.position, window, cx);
        });
    }

    /// A obra já está no lugar novo na tela, e agora vai para lá no servidor.
    pub fn place(&mut self, id: i64, after: Option<i64>, cx: &mut Context<Self>) {
        // Com um recorte ligado, a vizinha é a que está à vista, e as escondidas entre as
        // duas ficam depois.
        self.order.retain(|held| *held != id);
        let at = after.and_then(|after| self.order.iter().position(|held| *held == after));
        self.order.insert(at.map_or(0, |at| at + 1), id);
        // Uma leitura que já saiu traria a ordem de antes.
        self.loading = Task::ready(());
        self.placing += 1;
        let before = std::mem::replace(&mut self.placed, Task::ready(()));
        let (client, pile) = (self.client.clone(), self.id());
        self.placed = cx.spawn(async move |this, cx| {
            before.await;
            let writing = cx.background_spawn(async move { client.place_in_pile(pile, id, after) });
            // Recusada ou não, a releitura traz o que o servidor tem.
            writing.await.ok();
            this.update(cx, |this, cx| {
                this.placing -= 1;
                this.load(cx);
                // O mosaico da pilha é feito das primeiras.
                cx.emit(Event::Edited);
            })
            .ok();
        });
    }
}
