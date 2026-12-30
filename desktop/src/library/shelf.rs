//! As obras que uma tela mostra, e tudo o que se faz com uma sem sair dela. Quem as
//! escolhe e arruma é a tela.
use super::actions::Open;
use super::carry::{Order, Shift};
use super::entry::EntryView;
use super::fit::Grid;
use crate::art::Covers;
use crate::client::{Client, Result};
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;
use std::slice::from_ref;
use std::sync::Arc;
use watchpile_server::api::{Entry, MediaType};

/// Os tipos de mídia da instalação, e quais esta pessoa escondeu.
#[derive(Default)]
pub struct Vocabulary {
    types: Vec<MediaType>,
    hidden: Vec<String>,
}

impl Vocabulary {
    pub fn load(client: &Client) -> Result<Self> {
        Ok(Self {
            types: client.media_types()?,
            hidden: client.visibility()?.hidden,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    pub fn info(&self, slug: &str) -> Option<&MediaType> {
        self.types.iter().find(|info| info.slug == slug)
    }

    /// Os tipos que esta pessoa vê. O que já está escolhido fica, mesmo escondido.
    pub fn offered(&self, chosen: &[String]) -> Vec<MediaType> {
        self.types
            .iter()
            .filter(|info| !self.hidden.contains(&info.slug) || chosen.contains(&info.slug))
            .cloned()
            .collect()
    }
}

pub enum Event {
    /// Alguém quer ver a obra. Vão junto os tipos que ela pode ter.
    Open(Box<Entry>, Vec<MediaType>),
    Changed {
        entry: Box<Entry>,
        /// O tipo ou o status mudou, e com ele os recortes em que a obra cabe.
        moved: bool,
    },
    /// As pilhas de uma obra podem ter mudado.
    Piled,
    /// A capa desta obra mudou.
    Cover(i64),
    Removed(i64),
    /// A obra saiu da pilha que está na tela.
    Left(i64),
    /// A obra ficou logo depois desta, ou no começo.
    Placed {
        id: i64,
        after: Option<i64>,
    },
    /// Uma escrita falhou: o que está na tela pode não ser o que o servidor tem.
    Stale,
}

pub struct Shelf {
    pub client: Client,
    covers: Entity<Covers>,
    pub vocabulary: Arc<Vocabulary>,
    /// `None` até a primeira resposta.
    pub entries: Option<Vec<Entry>>,
    /// As obras com uma escrita no ar.
    pub saving: HashSet<i64>,
    /// As que estão sendo relidas no provedor, o que leva segundos.
    pub refreshing: HashSet<i64>,
    pub open: Option<Open>,
    pub order: Order,
    /// A pilha de onde estas obras vêm, e da qual uma delas pode sair.
    pub pile: Option<i64>,
    _covers: Subscription,
}

impl EventEmitter<Event> for Shelf {}

impl Shelf {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let covers = cx.new(|_| Covers::new(client.clone()));
        Self {
            client,
            _covers: cx.observe(&covers, |_, _, cx| cx.notify()),
            covers,
            vocabulary: Arc::default(),
            entries: None,
            saving: HashSet::new(),
            refreshing: HashSet::new(),
            open: None,
            order: Order::default(),
            pile: None,
        }
    }

    /// Troca a lista inteira. O painel da obra que saiu dela não tem mais de quem falar.
    pub fn show_all(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        // A ordem que chega é a que vale, e não há para onde devolver a obra na mão.
        self.let_go(cx);
        self.entries = Some(entries);
        if self
            .open
            .as_ref()
            .is_some_and(|open| self.entry(open.id).is_none())
        {
            self.open = None;
        }
        cx.notify();
    }

    pub fn len(&self) -> usize {
        self.entries.as_ref().map_or(0, Vec::len)
    }

    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        cx.notify();
    }

    /// Grava uma obra e troca a linha dela no lugar: a ordem só se refaz quando
    /// alguém pede outra lista.
    pub fn save(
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
                    Ok(saved) => this.keep(saved, cx),
                    Err(_) => cx.emit(Event::Stale),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// O que esta tela gravou, e que as outras ainda não sabem.
    pub fn keep(&mut self, saved: Entry, cx: &mut Context<Self>) {
        let held = self.entry(saved.id);
        let moved = held.is_none_or(|held| {
            (held.status, &held.media_type) != (saved.status, &saved.media_type)
        });
        let entry = Box::new(saved.clone());
        cx.emit(Event::Changed { entry, moved });
        self.replace(saved, cx);
    }

    pub fn replace(&mut self, saved: Entry, cx: &mut Context<Self>) {
        let mut entries = self.entries.iter_mut().flatten();
        if let Some(entry) = entries.find(|entry| entry.id == saved.id) {
            *entry = saved;
            cx.notify();
        }
    }

    pub fn visit(&mut self, id: i64, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(entry) = self.entry(id) {
            let types = self.vocabulary.offered(from_ref(&entry.media_type));
            cx.emit(Event::Open(Box::new(entry.clone()), types));
        }
        cx.notify();
    }

    /// A capa mudou no servidor.
    pub fn forget_cover(&mut self, id: i64, cx: &mut Context<Self>) {
        self.covers.update(cx, |covers, cx| covers.forget(id, cx));
    }

    /// Provedor fora do ar não muda a obra: ela fica como estava.
    pub fn refresh(&mut self, id: i64, cx: &mut Context<Self>) {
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
                    this.keep(fresh, cx);
                    this.forget_cover(id, cx);
                    cx.emit(Event::Cover(id));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Apaga a obra.
    pub fn remove(&mut self, id: i64, cx: &mut Context<Self>) {
        self.take_out(id, Event::Removed(id), cx, move |client| client.remove(id));
    }

    /// Tira a obra da pilha que está na tela. Ela fica na biblioteca.
    pub fn leave(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(pile) = self.pile {
            self.take_out(id, Event::Left(id), cx, move |client| {
                client.set_in_pile(id, pile, false)
            });
        }
    }

    /// Tira a obra da lista sem pedir a lista de novo: o resto não se mexe.
    fn take_out(
        &mut self,
        id: i64,
        done: Event,
        cx: &mut Context<Self>,
        write: impl FnOnce(Client) -> Result<()> + Send + 'static,
    ) {
        if !self.saving.insert(id) {
            return;
        }
        let client = self.client.clone();
        let writing = cx.background_spawn(async move { write(client) });
        cx.spawn(async move |this, cx| {
            let written = writing.await;
            this.update(cx, |this, cx| {
                this.saving.remove(&id);
                if written.is_err() {
                    return cx.emit(Event::Stale);
                }
                this.forget(id, cx);
                cx.emit(done);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// A obra deixou de existir.
    pub fn forget(&mut self, id: i64, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(entries) = &mut self.entries {
            entries.retain(|entry| entry.id != id);
        }
        cx.notify();
    }

    /// Solta as capas: nenhuma obra está à vista.
    pub fn rest(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.hold(0..0, None, window, cx);
    }

    /// O mesmo, para quem sai da frente fora de um desenho.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        self.close_panel(cx);
        self.covers.update(cx, |covers, cx| covers.release(cx));
    }

    /// Passa a segurar as capas destas obras, e só delas. Sem tamanho, nenhuma.
    fn hold(
        &self,
        visible: Range<usize>,
        cover: Option<Size<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.entries.as_deref().unwrap_or_default();
        let art = entries[visible]
            .iter()
            .filter(|_| cover.is_some())
            .filter_map(|entry| Some((entry.id, entry.art.as_deref()?)));
        self.covers.update(cx, |covers, cx| {
            covers.hold(art, cover.unwrap_or_default(), window, cx);
        });
    }

    fn view<'a>(&'a self, entry: &'a Entry, shift: Shift, cx: &App) -> EntryView<'a> {
        EntryView {
            grab: self.order.grab,
            shift,
            entry,
            image: self.covers.read(cx).image(entry.id),
            media_type: self.vocabulary.info(&entry.media_type),
            saving: self.saving.contains(&entry.id),
            open: self.opened(entry.id),
        }
    }

    /// As linhas pedidas de uma lista virtual, com `columns` obras em cada uma.
    fn rows(
        &self,
        rows: Range<usize>,
        columns: usize,
        cover: Option<Size<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        mut draw: impl FnMut(&[EntryView], &mut Context<Self>) -> Div,
    ) -> Vec<Div> {
        let last = (rows.end * columns).min(self.len());
        let visible = (rows.start * columns).min(last)..last;
        // A lista mede a primeira linha sozinha antes de pintar o que se vê, e só o
        // segundo pedido diz o que está na tela.
        let measuring = rows == (0..1) && self.len() > columns;
        if !measuring {
            self.hold(visible.clone(), cover, window, cx);
        }
        let entries = self.entries.as_deref().unwrap_or_default();
        let views: Vec<_> = visible
            .map(|index| {
                let entry = &entries[index];
                let shift = self.order.shift(entry.id, index, window, cx);
                self.view(entry, shift, cx)
            })
            .collect();
        views.chunks(columns).map(|row| draw(row, cx)).collect()
    }

    /// As cartas de uma fita, uma ao lado da outra.
    pub fn strip(
        &self,
        visible: Range<usize>,
        card: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        self.hold(visible.clone(), Some(card), window, cx);
        let entries = self.entries.as_deref().unwrap_or_default();
        visible
            .map(|index| {
                let entry = &entries[index];
                let shift = self.order.shift(entry.id, index, window, cx);
                let view = self.view(entry, shift, cx);
                view.slot(card, cx, |view, cx| view.card(card, false, cx))
            })
            .collect()
    }

    /// Uma obra por linha.
    pub fn lines(
        &self,
        rows: Range<usize>,
        cover: Option<Size<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        draw: impl Fn(&EntryView, &mut Context<Self>) -> Div,
    ) -> Vec<Div> {
        self.rows(rows, 1, cover, window, cx, |row, cx| draw(&row[0], cx))
    }

    /// Fileiras de cartas.
    pub fn cards(
        &self,
        rows: Range<usize>,
        grid: Grid,
        small: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let cover = Some(grid.card);
        self.rows(rows, grid.columns, cover, window, cx, |row, cx| {
            div()
                .flex()
                .pb(px(grid.gap))
                .gap(px(grid.gap))
                .children(row.iter().map(|entry| {
                    let slot = size(px(grid.slot), grid.card.height);
                    entry
                        .slot(slot, cx, |entry, cx| entry.card(grid.card, small, cx))
                        .flex_none()
                }))
        })
    }

    /// A obra que está na mão, por cima da lista.
    pub fn carried(
        &self,
        slot: Size<Pixels>,
        cx: &mut Context<Self>,
        draw: impl FnOnce(&EntryView, &mut Context<Self>) -> AnyElement,
    ) -> Option<Div> {
        let (entry, at) = self.in_hand()?;
        let view = self.view(entry, Shift::default(), cx);
        let held = view.slot(slot, cx, draw);
        Some(held.absolute().left(at.x).top(at.y).opacity(0.7))
    }
}
