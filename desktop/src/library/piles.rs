//! Em quais pilhas a obra está. Cada clique já grava, menos na folha de
//! acrescentar: ali a obra ainda não existe, e a escolha vai junto com ela.
use crate::assets::icon;
use crate::client::{Client, Result};
use crate::copy::{error, piles as copy};
use crate::theme::{ActivePalette as _, RADIUS_SM};
use crate::widgets::{Pressable, chip, menu_separator, pressable};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::Pile;

/// Com menos pilhas que isto, a lista se lê inteira sem procurar.
const SEARCH_FROM: usize = 5;
/// Três linhas e meia, e quatro e meia: a linha cortada diz que há mais. Juntos, os
/// dois grupos cabem na menor janela.
const SAVED_HEIGHT: Pixels = px(168.);
const REST_HEIGHT: Pixels = px(216.);

pub struct PilePicker {
    client: Client,
    /// `None` enquanto a obra não existe.
    entry: Option<i64>,
    /// Um campo com o botão que abre o painel, ou só o painel, dentro do menu.
    field: bool,
    /// `None` até a resposta.
    piles: Option<Vec<Pile>>,
    /// As pilhas em que a obra está.
    inside: Vec<i64>,
    /// As que já tinham a obra quando o painel abriu. O grupo não muda com o
    /// clique: a linha sairia de baixo do mouse.
    saved: Vec<i64>,
    search: Entity<InputState>,
    /// O nome da pilha nova, no menu.
    name: Entity<InputState>,
    naming: bool,
    open: bool,
    busy: bool,
    failed: Option<&'static str>,
    _subscriptions: [Subscription; 2],
}

fn group(id: &'static str, height: Pixels, rows: Vec<Pressable>) -> impl IntoElement {
    div()
        .id(id)
        .max_h(height)
        .overflow_y_scroll()
        .children(rows)
}

impl PilePicker {
    pub fn menu(client: Client, entry: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(client, Some(entry), false, window, cx)
    }

    pub fn field(
        client: Client,
        entry: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(client, entry, true, window, cx)
    }

    fn new(
        client: Client,
        entry: Option<i64>,
        field: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = if field {
            copy::FIND_OR_CREATE
        } else {
            copy::FIND
        };
        let [search, name] = [placeholder, copy::NEW_NAME]
            .map(|text| cx.new(|cx| InputState::new(window, cx).placeholder(text)));
        let subscriptions = [&search, &name].map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.create(window, cx);
                }
                cx.notify();
            })
        });
        let mut this = Self {
            client,
            entry,
            field,
            piles: None,
            inside: Vec::new(),
            saved: Vec::new(),
            search,
            name,
            naming: false,
            open: false,
            busy: false,
            failed: None,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    /// As pilhas escolhidas para a obra que vai nascer.
    pub fn picked(&self) -> &[i64] {
        &self.inside
    }

    pub fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.entry;
        self.ask(
            window,
            cx,
            move |client| {
                let inside = entry.map_or(Ok(Vec::new()), |id| client.piles_of(id))?;
                Ok((client.piles()?, inside))
            },
            |this, answer, _, _| match answer {
                Ok((piles, inside)) => {
                    this.piles = Some(piles);
                    this.inside = inside.iter().map(|pile| pile.id).collect();
                    this.saved = this.inside.clone();
                }
                Err(_) => this.failed = Some(error::TITLE),
            },
        );
    }

    /// Uma ida ao servidor por vez.
    fn ask<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        request: impl FnOnce(Client) -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.busy = true;
        self.failed = None;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { request(client) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = asking.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                then(this, answer, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn toggle(&mut self, pile: i64, window: &mut Window, cx: &mut Context<Self>) {
        let member = !self.inside.contains(&pile);
        let Some(entry) = self.entry else {
            self.mark(pile, member);
            return cx.notify();
        };
        if self.busy {
            return;
        }
        self.ask(
            window,
            cx,
            move |client| client.set_in_pile(entry, pile, member),
            move |this, answer, _, _| match answer {
                Ok(()) => this.mark(pile, member),
                Err(_) => this.failed = Some(error::TITLE),
            },
        );
    }

    fn mark(&mut self, pile: i64, member: bool) {
        self.inside.retain(|id| *id != pile);
        if member {
            self.inside.push(pile);
        }
    }

    /// Onde se escreve o nome da pilha nova. No campo, o que se procura é o nome.
    fn new_name(&self) -> &Entity<InputState> {
        if self.field { &self.search } else { &self.name }
    }

    /// O nome da pilha que dá para criar agora.
    fn creatable(&self, cx: &App) -> Option<String> {
        let name = self.new_name().read(cx).value().trim().to_owned();
        let taken = self.field
            && self
                .piles
                .iter()
                .flatten()
                .any(|pile| pile.name.to_lowercase() == name.to_lowercase());
        (!self.busy && self.piles.is_some() && !name.is_empty() && !taken).then_some(name)
    }

    /// Cria a pilha e já põe a obra nela.
    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.creatable(cx) else {
            return;
        };
        let entry = self.entry;
        self.ask(
            window,
            cx,
            move |client| {
                let pile = client.create_pile(&name)?;
                let member = entry.is_none_or(|id| client.set_in_pile(id, pile.id, true).is_ok());
                Ok((pile, member))
            },
            |this, answer, window, cx| match answer {
                Ok((pile, member)) => {
                    this.mark(pile.id, member);
                    this.saved.push(pile.id);
                    this.piles.get_or_insert_default().insert(0, pile);
                    this.naming = false;
                    this.open = false;
                    let typed = this.new_name().clone();
                    typed.update(cx, |input, cx| input.set_value("", window, cx));
                    this.failed = (!member).then_some(error::TITLE);
                }
                Err(_) => this.failed = Some(copy::CREATE_FAILED),
            },
        );
    }

    fn row(&self, pile: &Pile, cx: &mut Context<Self>) -> Pressable {
        let palette = cx.palette();
        let (id, inside) = (pile.id, self.inside.contains(&pile.id));
        let enabled = !self.busy || self.entry.is_none();
        let (glyph, tint) = if inside {
            ("icons/check.svg", palette.surface)
        } else {
            ("icons/plus.svg", palette.faint)
        };
        pressable(("pile", id as usize), pile.name.clone(), enabled, cx)
            .aria_toggled(inside.into())
            .w_full()
            .flex()
            .items_center()
            .gap_2p5()
            .p_2()
            .when(enabled, |this| {
                this.hover(|style| style.bg(palette.raised))
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle(id, window, cx)))
            })
            .child(
                div()
                    .size_8()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS_SM)
                    .bg(palette.raised)
                    .child(icon("pile.svg", 14., palette.faint)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .child(pile.name.clone()),
            )
            .child(
                div()
                    .size_5()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if inside { palette.ink } else { palette.line })
                    .when(inside, |this| this.bg(palette.ink))
                    .child(icon(glyph, 12., tint)),
            )
    }

    /// O painel: as pilhas em que a obra está em cima, e as outras embaixo.
    fn panel(&mut self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let line = |text: &'static str| {
            div()
                .px_2()
                .py_1()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(text)
        };
        let creatable = self.creatable(cx);
        let term = self.search.read(cx).value().trim().to_lowercase();
        let piles = self.piles.as_deref().unwrap_or_default();
        let (saved, rest): (Vec<_>, Vec<_>) = piles
            .iter()
            .filter(|pile| pile.name.to_lowercase().contains(&term))
            // No campo, onde a obra já está se lê embaixo do botão.
            .partition(|pile| !self.field && self.saved.contains(&pile.id));
        let (none_saved, none_left) = (saved.is_empty(), rest.is_empty());
        let saved: Vec<_> = saved.into_iter().map(|pile| self.row(pile, cx)).collect();
        let rest: Vec<_> = rest.into_iter().map(|pile| self.row(pile, cx)).collect();
        let editing = !self.field;
        let loaded = self.piles.is_some();
        let search = |id| {
            Input::new(&self.search)
                .id(id)
                .aria_label(if editing {
                    copy::FIND
                } else {
                    copy::FIND_OR_CREATE
                })
                .small()
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .when(editing, |this| {
                this.child(self.heading(cx))
                    .when(self.naming, |this| {
                        this.child(self.naming(creatable.is_some(), cx))
                    })
                    .child(group("saved-piles", SAVED_HEIGHT, saved))
                    .when(loaded && none_saved && term.is_empty(), |this| {
                        this.child(line(if piles.is_empty() {
                            copy::NONE
                        } else {
                            copy::SAVED_NOWHERE
                        }))
                    })
                    .when(!none_left, |this| this.child(menu_separator(cx)))
                    .when(piles.len() >= SEARCH_FROM, |this| {
                        this.child(search("find-pile"))
                    })
                    .when(!piles.is_empty() && none_saved && none_left, |this| {
                        this.child(line(copy::NO_MATCH))
                    })
            })
            .when(!editing, |this| {
                this.child(search("find-pile"))
                    .when(piles.is_empty() && loaded && term.is_empty(), |this| {
                        this.child(line(copy::NONE_YET))
                    })
            })
            .child(group("piles", REST_HEIGHT, rest))
            .when_some(creatable.filter(|_| !editing), |this, name| {
                let label = copy::create(&name);
                this.child(
                    pressable("create-pile", label.clone(), true, cx)
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .text_size(px(14.))
                        .hover(|style| style.bg(palette.raised))
                        .child(icon("icons/plus.svg", 14., palette.ink))
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                )
            })
            .children(self.failed.map(|failed| {
                line(failed)
                    .id("piles-error")
                    .role(Role::Alert)
                    .aria_label(failed)
                    .text_color(palette.danger)
                    .test_support()
            }))
    }

    /// Criar mora ao lado de "Saved in" porque a pilha nova já nasce com a obra.
    fn heading(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        div()
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(12.))
            .text_color(palette.faint)
            .child(copy::SAVED_IN)
            .child(
                pressable("new-pile", copy::NEW, true, cx)
                    .px_1p5()
                    .py_0p5()
                    .text_color(palette.muted)
                    .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                    .child(copy::NEW)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.naming = !this.naming;
                        if this.naming {
                            this.name.update(cx, |name, cx| name.focus(window, cx));
                        }
                        cx.notify();
                    })),
            )
    }

    fn naming(&self, ready: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap_1()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.name)
                        .id("pile-name")
                        .aria_label(copy::NEW_NAME)
                        .small(),
                ),
            )
            .child(
                Button::new("create-pile")
                    .primary()
                    .small()
                    .label(copy::CREATE)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
            )
    }

    /// O botão que abre o painel, e as escolhidas embaixo dele. Em
    /// cima, cada escolha empurraria o painel sob o mouse.
    fn closed(&self, cx: &mut Context<Self>) -> Div {
        let picker = cx.entity();
        let content = picker.clone();
        let chosen = self.inside.iter().filter_map(|id| {
            let pile = self.piles.iter().flatten().find(|pile| pile.id == *id)?;
            Some((pile.id, pile.name.clone()))
        });
        let chosen: Vec<_> = chosen
            .map(|(id, name)| {
                chip(("picked", id as usize), name.clone(), true, true, cx)
                    .aria_label(copy::remove(&name))
                    .h_8()
                    .max_w_full()
                    .px_2p5()
                    .text_size(px(12.))
                    .child(icon("icons/x.svg", 12., cx.palette().surface))
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle(id, window, cx)))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_2()
            .child(
                Popover::new("piles-panel")
                    // Para cima, e sempre: é o último campo da folha.
                    .anchor(Anchor::BottomLeft)
                    .trigger(
                        Button::new("add-to-pile")
                            .outline()
                            .icon(Icon::empty().path("icons/plus.svg"))
                            .label(copy::OPEN),
                    )
                    .open(self.open)
                    .on_open_change(move |open, window, cx| {
                        picker.update(cx, |this, cx| {
                            this.open = *open;
                            let search = this.search.clone();
                            if *open {
                                // O painel pega o foco ao abrir.
                                window.defer(cx, move |window, cx| {
                                    search.update(cx, |search, cx| search.focus(window, cx));
                                });
                            } else {
                                search.update(cx, |search, cx| search.set_value("", window, cx));
                            }
                            cx.notify();
                        });
                    })
                    .w(px(288.))
                    .p_2()
                    .content(move |_, _, cx| content.update(cx, |this, cx| this.panel(cx))),
            )
            .when(!chosen.is_empty(), |this| {
                this.child(div().w_full().flex().flex_wrap().gap_1p5().children(chosen))
            })
    }
}

impl Render for PilePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.field {
            self.closed(cx)
        } else {
            self.panel(cx)
        }
    }
}
