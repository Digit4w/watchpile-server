//! O que se faz com uma obra sem abrir a tela dela: o progresso exato, num
//! painel, e o menu `⋯`.
use super::entry::{EntryView, STATUSES};
use super::piles::PilePicker;
use super::shelf::{Event, Shelf};
use crate::assets::icon;
use crate::copy::{entry as copy, library};
use crate::theme::ActivePalette as _;
use crate::widgets::{Action, chip, hint, menu_back, menu_item, menu_separator, pressable};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::Entry;

pub const WIDTH: Pixels = px(256.);

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Tracking,
    Menu,
    Piles,
    /// Apagar a obra leva o histórico junto, então pergunta antes.
    Confirm,
}

/// O painel aberto. Só existe um por vez na tela.
pub struct Open {
    pub id: i64,
    pub panel: Panel,
    /// O campo do progresso, enquanto o painel dele está aberto.
    target: Option<(Entity<InputState>, Subscription)>,
    piles: Option<Entity<PilePicker>>,
}

/// O campo pede onde a pessoa está. O servidor recebe quanto falta até lá, e
/// `None` é não haver o que gravar.
pub fn progress_delta(typed: &str, progress: i64, total: Option<i64>) -> Option<i64> {
    let target: i64 = typed.trim().parse().ok()?;
    let fits = target >= 0 && total.is_none_or(|total| target <= total);
    (fits && target != progress).then(|| target - progress)
}

impl Shelf {
    pub fn opened(&self, id: i64) -> Option<Panel> {
        self.open
            .as_ref()
            .filter(|open| open.id == id)
            .map(|open| open.panel)
    }

    fn show(&mut self, id: i64, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .entry(id)
            .filter(|_| panel == Panel::Tracking)
            .map(|entry| entry.progress.to_string())
            .map(|progress| {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(progress));
                let changed = cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.save_target(id, cx);
                    }
                    cx.notify();
                });
                (input, changed)
            });
        let piles = (panel == Panel::Piles)
            .then(|| cx.new(|cx| PilePicker::menu(self.client.clone(), id, window, cx)));
        self.close_piles(cx);
        self.open = Some(Open {
            id,
            panel,
            target,
            piles,
        });
        cx.notify();
    }

    /// O que se marcou no painel de pilhas já está gravado, e é ao sair dele que a tela
    /// se refaz.
    fn close_piles(&mut self, cx: &mut Context<Self>) {
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.panel == Panel::Piles)
        {
            cx.emit(Event::Piled);
        }
    }

    pub fn entry(&self, id: i64) -> Option<&Entry> {
        self.entries.iter().flatten().find(|entry| entry.id == id)
    }

    fn pick(&mut self, id: i64, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            Pick::Open => self.visit(id, cx),
            Pick::Edit => self.edit(id, window, cx),
            Pick::Piles => self.show(id, Panel::Piles, window, cx),
            Pick::Refresh => self.refresh(id, cx),
            Pick::Remove => self.show(id, Panel::Confirm, window, cx),
        }
    }

    fn panel(shelf: &Entity<Self>, id: i64, panel: Option<Panel>, cx: &App) -> Div {
        let this = shelf.read(cx);
        let owner = shelf.clone();
        let back = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            owner.update(cx, |this, cx| this.show(id, Panel::Menu, window, cx));
        };
        let owner = shelf.clone();
        match panel {
            Some(Panel::Confirm) => confirm(
                this.saving.contains(&id),
                back,
                move |_, _, cx| owner.update(cx, |this, cx| this.remove(id, cx)),
                cx,
            ),
            Some(Panel::Piles) => {
                let picker = this.open.as_ref().and_then(|open| open.piles.clone());
                piles(picker, back, cx)
            }
            _ => div().children(this.entry(id).map(|entry| {
                let pick = move |pick, window: &mut Window, cx: &mut App| {
                    owner.update(cx, |this, cx| this.pick(id, pick, window, cx));
                };
                menu(entry, this.refreshing.contains(&id), true, pick, cx)
            })),
        }
    }

    fn target_delta(&self, id: i64, cx: &App) -> Option<i64> {
        let entry = self.entry(id)?;
        let (input, _) = self.open.as_ref()?.target.as_ref()?;
        progress_delta(&input.read(cx).value(), entry.progress, entry.total)
    }

    fn save_target(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(delta) = self.target_delta(id, cx) {
            self.save(id, cx, move |client| client.add_progress(id, delta));
        }
    }
}

/// Abre e fecha um painel de uma obra.
fn toggle(
    shelf: Entity<Shelf>,
    id: i64,
    panel: Panel,
) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    move |open, window, cx| {
        shelf.update(cx, |this, cx| {
            if *open {
                this.show(id, panel, window, cx);
            } else if this.opened(id).is_some() {
                this.close_piles(cx);
                this.close_panel(cx);
            }
        });
    }
}

impl EntryView<'_> {
    /// O progresso exato e o status, no mesmo painel.
    pub fn tracking(&self, trigger: Button, cx: &mut Context<Shelf>) -> impl IntoElement {
        let id = self.entry.id;
        let shelf = cx.entity();
        let content = shelf.clone();
        Popover::new(self.key("tracking-panel"))
            .anchor(Anchor::TopCenter)
            .trigger(trigger.accessibility_label(copy::EDIT_TRACKING))
            .open(self.open == Some(Panel::Tracking))
            .on_open_change(toggle(shelf, id, Panel::Tracking))
            .w(WIDTH)
            .p_3()
            .content(move |_, _, cx| div().children(tracking(&content, id, cx)))
    }

    pub fn menu(
        &self,
        trigger: Button,
        anchor: Anchor,
        cx: &mut Context<Shelf>,
    ) -> impl IntoElement {
        let id = self.entry.id;
        let shelf = cx.entity();
        let content = shelf.clone();
        let panel = self.open.filter(|panel| *panel != Panel::Tracking);
        Popover::new(self.key("actions-panel"))
            .anchor(anchor)
            .trigger(trigger.accessibility_label(copy::MORE_ACTIONS))
            .open(panel.is_some())
            .on_open_change(toggle(shelf, id, Panel::Menu))
            .w(WIDTH)
            .p_1()
            .content(move |_, _, cx| Shelf::panel(&content, id, panel, cx))
    }
}

fn tracking(shelf: &Entity<Shelf>, id: i64, cx: &App) -> Option<impl IntoElement + use<>> {
    let palette = cx.palette();
    let this = shelf.read(cx);
    let entry = this.entry(id)?;
    let (input, _) = this.open.as_ref()?.target.as_ref()?;
    let busy = this.saving.contains(&id);
    let ready = !busy && this.target_delta(id, cx).is_some();
    let total = entry.total.map_or("?".into(), |total| total.to_string());
    let label = |text| div().text_color(palette.muted).child(text);
    let save = shelf.clone();
    Some(
        div()
            .flex()
            .flex_col()
            .gap_4()
            .text_size(px(12.))
            .child(
                div()
                    .truncate()
                    .text_color(palette.faint)
                    .child(entry.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label(copy::PROGRESS))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div().w(px(80.)).child(
                                    Input::new(input)
                                        .id("target")
                                        .aria_label(copy::PROGRESS)
                                        .small()
                                        .disabled(busy),
                                ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(palette.faint)
                                    .child(format!("{} {total}", copy::OF)),
                            )
                            .child(
                                Button::new("save-target")
                                    .primary()
                                    .small()
                                    .label(copy::SAVE)
                                    .disabled(!ready)
                                    .on_click(move |_, _, cx| {
                                        save.update(cx, |this, cx| this.save_target(id, cx));
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label(library::STATUS))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .children(STATUSES.map(|status| {
                                let (on, shelf) = (entry.status == status, shelf.clone());
                                let label = copy::status(status);
                                chip(("set-status", status as usize), label, on, !busy, cx)
                                    .px_2()
                                    .py_1()
                                    .when(!on && !busy, |this| {
                                        this.on_click(move |_, _, cx| {
                                            shelf.update(cx, |this, cx| {
                                                this.save(id, cx, move |client| {
                                                    client.set_status(id, status)
                                                });
                                            });
                                        })
                                    })
                            })),
                    ),
            ),
    )
}

/// O que o menu de uma obra oferece. É o mesmo em toda tela.
#[derive(Clone, Copy, PartialEq)]
pub enum Pick {
    Open,
    Edit,
    Piles,
    Refresh,
    Remove,
}

/// Quem é dono do menu decide o que cada escolha faz.
pub fn menu(
    entry: &Entry,
    refreshing: bool,
    // Na tela da própria obra não há para onde ir.
    opens: bool,
    pick: impl Fn(Pick, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    // Só tem capa a obra ligada a um provedor, e é dele que se relê.
    let linked = entry.art.is_some();
    let refresh = if linked && !refreshing {
        Action::Ready
    } else {
        Action::Unavailable
    };
    let label = if refreshing {
        copy::REFRESHING
    } else {
        copy::REFRESH
    };
    let on = |value: Pick| {
        let pick = pick.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| pick(value, window, cx)
    };
    let ready = Action::Ready;
    div()
        .when(opens, |this| {
            this.child(
                menu_item("open", "icons/external-link.svg", copy::OPEN, ready, cx)
                    .on_click(on(Pick::Open)),
            )
            .child(menu_separator(cx))
        })
        .child(
            menu_item("edit", "icons/pencil.svg", copy::EDIT, ready, cx).on_click(on(Pick::Edit)),
        )
        .child(
            menu_item("add-to-pile", "pile-add.svg", copy::ADD_TO_PILE, ready, cx)
                .child(div().flex_1())
                .child(icon("icons/chevron-right.svg", 12., cx.palette().muted))
                .on_click(on(Pick::Piles)),
        )
        .child(
            menu_item("refresh", "icons/refresh-cw.svg", label, refresh, cx)
                .when(!linked, |this| {
                    this.tooltip(hint(copy::REFRESH_UNAVAILABLE))
                })
                // O menu fica: a resposta ao clique é o próprio item.
                .when(refresh == ready, |this| this.on_click(on(Pick::Refresh))),
        )
        .child(menu_separator(cx))
        .child(
            menu_item(
                "remove",
                "icons/trash.svg",
                copy::REMOVE,
                Action::Destructive,
                cx,
            )
            .on_click(on(Pick::Remove)),
        )
}

pub fn piles(
    picker: Option<Entity<PilePicker>>,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(menu_back(cx).on_click(back))
        .children(picker)
}

pub fn confirm(
    busy: bool,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(copy::REMOVE_TITLE),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(copy::REMOVE_BODY),
        )
        .child(
            div()
                .mt_2()
                .flex()
                .justify_end()
                .gap_2()
                .text_size(px(12.))
                .child(
                    pressable("cancel", copy::CANCEL, true, cx)
                        .px_2p5()
                        .py_1p5()
                        .text_color(palette.muted)
                        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                        .child(copy::CANCEL)
                        .on_click(cancel),
                )
                .child(
                    pressable("confirm-remove", copy::REMOVE_CONFIRM, !busy, cx)
                        .px_2p5()
                        .py_1p5()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.danger)
                        .bg(palette.danger.opacity(0.1))
                        .child(copy::REMOVE_CONFIRM)
                        .when(!busy, |this| {
                            this.hover(|style| style.bg(palette.danger.opacity(0.2)))
                                .on_click(remove)
                        }),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::progress_delta;
    use core::prelude::v1::test;

    #[test]
    fn writes_only_a_target_that_moves_and_fits() {
        assert_eq!(progress_delta("12", 5, Some(24)), Some(7));
        assert_eq!(progress_delta(" 3 ", 5, None), Some(-2));
        assert_eq!(progress_delta("0", 5, Some(24)), Some(-5));
        for typed in ["", "5", "-1", "25", "2.5", "12abc"] {
            assert_eq!(progress_delta(typed, 5, Some(24)), None, "{typed}");
        }
    }
}
