//! A folha que põe obras da biblioteca nesta pilha.
use crate::art::Covers;
use crate::assets::icon;
use crate::client::{Client, Failure, Filters, Result};
use crate::copy::add_titles as copy;
use crate::copy::error;
use crate::library::entry::{cover, type_icon};
use crate::library::shelf::Vocabulary;
use crate::theme::{ActivePalette as _, DISABLED, RADIUS_MD, RADIUS_SM};
use crate::widgets::{field_error, pressable};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use watchpile_server::api::{Entry, Sort};

const WIDTH: Pixels = px(384.);
const ROW: Pixels = px(56.);
const COVER: Size<Pixels> = size(px(36.), px(48.));

/// O que há na pilha mudou, ou pode ter mudado.
pub struct Changed;

pub struct AddTitles {
    client: Client,
    pile: i64,
    vocabulary: Arc<Vocabulary>,
    /// A biblioteca inteira. `None` até a resposta.
    library: Option<Vec<Entry>>,
    /// As que casam com a busca, pelo lugar na biblioteca. Pôr uma na pilha não mexe
    /// aqui: ela ganha a marca onde está.
    shown: Vec<usize>,
    inside: HashSet<i64>,
    saving: HashSet<i64>,
    term: Entity<InputState>,
    covers: Entity<Covers>,
    /// Não deu para ler a biblioteca.
    failed: bool,
    /// Não deu para pôr uma obra.
    refused: bool,
    scroll: UniformListScrollHandle,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Changed> for AddTitles {}

impl AddTitles {
    pub fn open(
        client: Client,
        pile: i64,
        vocabulary: Arc<Vocabulary>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let this = cx.new(|cx| Self::new(client, pile, vocabulary, window, cx));
        let (sheet, term) = (this.clone(), this.read(cx).term.clone());
        window.open_sheet(cx, move |panel, _, cx| {
            panel
                .size(WIDTH)
                .resizable(false)
                .bg(cx.palette().card)
                .title(copy::TITLE)
                .child(sheet.clone())
                .footer(
                    Button::new("done-adding")
                        .outline()
                        .w_full()
                        .label(copy::DONE)
                        .on_click(|_, window, cx| window.close_sheet(cx)),
                )
        });
        term.update(cx, |input, cx| input.focus(window, cx));
        this
    }

    fn new(
        client: Client,
        pile: i64,
        vocabulary: Arc<Vocabulary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let term = cx.new(|cx| InputState::new(window, cx).placeholder(copy::SEARCH));
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.subscribe(&term, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    this.narrow(cx);
                }
            }),
            cx.on_release(|this, cx| this.covers.update(cx, |covers, cx| covers.release(cx))),
        ];
        let mut this = Self {
            client,
            pile,
            vocabulary,
            library: None,
            shown: Vec::new(),
            inside: HashSet::new(),
            saving: HashSet::new(),
            term,
            covers,
            failed: false,
            refused: false,
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.failed = false;
        let (client, pile) = (self.client.clone(), self.pile);
        let asking = cx.background_spawn(async move {
            let library = client.entries(&Filters::default(), Sort::default())?;
            Ok((library, client.pile_entries(pile)?))
        });
        cx.spawn(async move |this, cx| {
            let answer: Result<_> = asking.await;
            this.update(cx, |this, cx| match answer {
                Ok((library, inside)) => {
                    this.library = Some(library);
                    this.inside = inside.iter().map(|entry| entry.id).collect();
                    this.narrow(cx);
                }
                Err(_) => {
                    this.failed = true;
                    // A página ao lado sabe dizer se foi a sessão ou a pilha que acabou.
                    cx.emit(Changed);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn narrow(&mut self, cx: &mut Context<Self>) {
        let term = self.term.read(cx).value().trim().to_lowercase();
        let library = self.library.iter().flatten().enumerate();
        self.shown = library
            .filter(|(_, entry)| entry.title.to_lowercase().contains(&term))
            .map(|(index, _)| index)
            .collect();
        cx.notify();
    }

    fn add(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.saving.insert(id) {
            return;
        }
        self.refused = false;
        let (client, pile) = (self.client.clone(), self.pile);
        let adding = cx.background_spawn(async move { client.set_in_pile(id, pile, true) });
        cx.spawn(async move |this, cx| {
            let added = adding.await;
            this.update(cx, |this, cx| {
                this.saving.remove(&id);
                match added {
                    // Já estava: outra janela a pôs enquanto esta folha ficou aberta.
                    Ok(()) | Err(Failure::Refused(409)) => {
                        this.inside.insert(id);
                    }
                    Err(_) => this.refused = true,
                }
                cx.emit(Changed);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn row(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let id = entry.id;
        let info = self.vocabulary.info(&entry.media_type);
        let image = self.covers.read(cx).image(id);
        let end = if self.inside.contains(&id) {
            // Estado, e não um botão apagado, que convidaria a um clique.
            div()
                .id(("added", id as usize))
                .role(Role::Label)
                .aria_label(copy::added(&entry.title))
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(icon("icons/check.svg", 14., palette.faint))
                .child(copy::ADDED)
                .test_support()
                .into_any_element()
        } else {
            let ready = !self.saving.contains(&id);
            pressable(("add", id as usize), copy::add(&entry.title), ready, cx)
                .size_8()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(palette.line)
                .child(icon("icons/plus.svg", 14., palette.muted))
                .when(ready, |this| {
                    this.hover(|style| style.bg(palette.line))
                        .on_click(cx.listener(move |this, _, _, cx| this.add(id, cx)))
                })
                .when(!ready, |this| this.opacity(DISABLED))
                .into_any_element()
        };
        div()
            .w_full()
            .h(ROW)
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(RADIUS_MD)
            .hover(|style| style.bg(palette.raised))
            .child(cover(&entry.title, image, COVER, RADIUS_SM, 12., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .child(entry.title.clone()),
            )
            .child(icon(type_icon(info), 16., palette.faint).flex_none())
            .child(end)
    }

    fn rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let library = self.library.as_deref().unwrap_or_default();
        let visible: Vec<_> = self.shown[rows.clone()]
            .iter()
            .map(|index| &library[*index])
            .collect();
        // A lista mede a primeira linha sozinha antes de pintar o que se vê.
        if rows != (0..1) || self.shown.len() == 1 {
            self.covers.update(cx, |covers, cx| {
                let art = visible
                    .iter()
                    .filter_map(|entry| Some((entry.id, entry.art.as_deref()?)));
                covers.hold(art, COVER, window, cx);
            });
        }
        visible
            .into_iter()
            .map(|entry| self.row(entry, cx))
            .collect()
    }

    fn list(&self, cx: &mut Context<Self>) -> Div {
        let space = div().relative().flex_1().min_h_0();
        if self.failed {
            return space
                .flex()
                .flex_col()
                .items_start()
                .gap_3()
                .child(field_error("library-error", error::BODY, cx))
                .child(
                    Button::new("retry-library")
                        .outline()
                        .label(error::RETRY)
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                );
        }
        if self.library.is_none() {
            return space;
        }
        if self.shown.is_empty() {
            return space.child(
                div()
                    .id("no-titles")
                    .role(Role::Status)
                    .aria_label(copy::EMPTY)
                    .py_6()
                    .text_center()
                    .text_size(px(14.))
                    .text_color(cx.palette().faint)
                    .child(copy::EMPTY)
                    .test_support(),
            );
        }
        // A linha vai até a borda da coluna quando o mouse passa.
        space
            .mx(px(-8.))
            .child(
                uniform_list("library-titles", self.shown.len(), cx.processor(Self::rows))
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
            .vertical_scrollbar(&self.scroll)
    }
}

impl Render for AddTitles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shown.is_empty() {
            self.covers.update(cx, |covers, cx| {
                covers.hold([], COVER, window, cx);
            });
        }
        let palette = cx.palette();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(copy::HINT),
            )
            .child(
                Input::new(&self.term)
                    .id("library-search")
                    .aria_label(copy::SEARCH)
                    .cleanable(true)
                    .prefix(icon("icons/search.svg", 15., palette.faint)),
            )
            .when(self.refused, |this| {
                this.child(field_error("add-error", copy::FAILED, cx))
            })
            .child(self.list(cx))
    }
}
