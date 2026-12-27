//! O que se faz com uma obra sem abrir a tela dela: o progresso exato, num
//! painel, e o menu `⋯`.
use super::Library;
use super::entry::{EntryView, STATUSES};
use super::piles::PilePicker;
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

const WIDTH: Pixels = px(256.);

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
fn progress_delta(typed: &str, progress: i64, total: Option<i64>) -> Option<i64> {
    let target: i64 = typed.trim().parse().ok()?;
    let fits = target >= 0 && total.is_none_or(|total| target <= total);
    (fits && target != progress).then(|| target - progress)
}

impl Library {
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
            .then(|| cx.new(|cx| PilePicker::new(self.client.clone(), Some(id), window, cx)));
        self.open = Some(Open {
            id,
            panel,
            target,
            piles,
        });
        cx.notify();
    }

    pub fn entry(&self, id: i64) -> Option<&Entry> {
        self.entries.iter().flatten().find(|entry| entry.id == id)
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
    library: Entity<Library>,
    id: i64,
    panel: Panel,
) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    move |open, window, cx| {
        library.update(cx, |this, cx| {
            if *open {
                this.show(id, panel, window, cx);
            } else if this.opened(id).is_some() {
                this.open = None;
                cx.notify();
            }
        });
    }
}

impl EntryView<'_> {
    /// O progresso exato e o status, no mesmo painel.
    pub fn tracking(&self, trigger: Button, cx: &mut Context<Library>) -> impl IntoElement {
        let id = self.entry.id;
        let library = cx.entity();
        let content = library.clone();
        Popover::new(self.key("tracking-panel"))
            .anchor(Anchor::TopCenter)
            .trigger(trigger.accessibility_label(copy::EDIT_TRACKING))
            .open(self.open == Some(Panel::Tracking))
            .on_open_change(toggle(library, id, Panel::Tracking))
            .w(WIDTH)
            .p_3()
            .content(move |_, _, cx| div().children(tracking(&content, id, cx)))
    }

    pub fn menu(
        &self,
        trigger: Button,
        anchor: Anchor,
        cx: &mut Context<Library>,
    ) -> impl IntoElement {
        let id = self.entry.id;
        let library = cx.entity();
        let content = library.clone();
        let panel = self.open.filter(|panel| *panel != Panel::Tracking);
        Popover::new(self.key("actions-panel"))
            .anchor(anchor)
            .trigger(trigger.accessibility_label(copy::MORE_ACTIONS))
            .open(panel.is_some())
            .on_open_change(toggle(library, id, Panel::Menu))
            .w(WIDTH)
            .p_1()
            .content(move |_, _, cx| match panel {
                Some(Panel::Confirm) => confirm(&content, id, cx).into_any_element(),
                Some(Panel::Piles) => piles(&content, id, cx).into_any_element(),
                _ => menu(&content, id, cx).into_any_element(),
            })
    }
}

fn tracking(library: &Entity<Library>, id: i64, cx: &App) -> Option<impl IntoElement + use<>> {
    let palette = cx.palette();
    let this = library.read(cx);
    let entry = this.entry(id)?;
    let (input, _) = this.open.as_ref()?.target.as_ref()?;
    let busy = this.saving.contains(&id);
    let ready = !busy && this.target_delta(id, cx).is_some();
    let total = entry.total.map_or("?".into(), |total| total.to_string());
    let label = |text| div().text_color(palette.muted).child(text);
    let save = library.clone();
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
                                let (on, library) = (entry.status == status, library.clone());
                                let label = copy::status(status);
                                chip(("set-status", status as usize), label, on, !busy, cx)
                                    .px_2()
                                    .py_1()
                                    .when(!on && !busy, |this| {
                                        this.on_click(move |_, _, cx| {
                                            library.update(cx, |this, cx| {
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

fn menu(library: &Entity<Library>, id: i64, cx: &App) -> impl IntoElement + use<> {
    let this = library.read(cx);
    // Só tem capa a obra ligada a um provedor, e é dele que se relê.
    let linked = this.entry(id).is_some_and(|entry| entry.art.is_some());
    let refreshing = this.refreshing.contains(&id);
    let action = if linked && !refreshing {
        Action::Ready
    } else {
        Action::Unavailable
    };
    let label = if refreshing {
        copy::REFRESHING
    } else {
        copy::REFRESH
    };
    let [edit, stack, refresh, remove] = [(); 4].map(|()| library.clone());
    div()
        .child(
            menu_item("edit", "icons/pencil.svg", copy::EDIT, Action::Ready, cx).on_click(
                move |_, window, cx| edit.update(cx, |this, cx| this.edit(id, window, cx)),
            ),
        )
        .child(
            menu_item(
                "add-to-pile",
                "pile-add.svg",
                copy::ADD_TO_PILE,
                Action::Ready,
                cx,
            )
            .child(div().flex_1())
            .child(icon("icons/chevron-right.svg", 12., cx.palette().muted))
            .on_click(move |_, window, cx| {
                stack.update(cx, |this, cx| this.show(id, Panel::Piles, window, cx));
            }),
        )
        .child(
            menu_item("refresh", "icons/refresh-cw.svg", label, action, cx)
                .when(!linked, |this| {
                    this.tooltip(hint(copy::REFRESH_UNAVAILABLE))
                })
                // O menu fica: a resposta ao clique é o próprio item.
                .when(action == Action::Ready, |this| {
                    this.on_click(move |_, _, cx| {
                        refresh.update(cx, |this, cx| this.refresh(id, cx));
                    })
                }),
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
            .on_click(move |_, window, cx| {
                remove.update(cx, |this, cx| this.show(id, Panel::Confirm, window, cx));
            }),
        )
}

fn piles(library: &Entity<Library>, id: i64, cx: &App) -> impl IntoElement + use<> {
    let picker = library.read(cx).open.as_ref();
    let picker = picker.and_then(|open| open.piles.clone());
    let back = library.clone();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(menu_back(cx).on_click(move |_, window, cx| {
            back.update(cx, |this, cx| this.show(id, Panel::Menu, window, cx));
        }))
        .children(picker)
}

fn confirm(library: &Entity<Library>, id: i64, cx: &App) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let busy = library.read(cx).saving.contains(&id);
    let (cancel, remove) = (library.clone(), library.clone());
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
                        .on_click(move |_, window, cx| {
                            cancel.update(cx, |this, cx| this.show(id, Panel::Menu, window, cx));
                        }),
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
                                .on_click(move |_, _, cx| {
                                    remove.update(cx, |this, cx| this.remove(id, cx));
                                })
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
