//! O que se muda num widget, e a pergunta antes de tirá-lo da Home.
use super::edit::OFFERED;
use super::widget::Tile;
use crate::assets::icon;
use crate::copy::{entry, home as copy, library};
use crate::library::entry::STATUSES;
use crate::theme::{ActivePalette as _, chrome_motion};
use crate::widgets::{Pressable, alert, chip, confirm};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};
use watchpile_server::api::Filter;

const LIMITS: [i64; 4] = [3, 5, 10, 20];
const NAME_LENGTH: usize = 60;

pub enum Panel {
    Settings(Entity<InputState>, #[expect(dead_code)] Subscription),
    Remove,
}

/// Liga ou desliga um valor. Sem nenhum, o filtro deixa de existir.
fn toggled<T: Clone + PartialEq>(current: Option<Vec<T>>, value: &T) -> Option<Vec<T>> {
    let mut values = current.unwrap_or_default();
    if values.contains(value) {
        values.retain(|held| held != value);
    } else {
        values.push(value.clone());
    }
    (!values.is_empty()).then_some(values)
}

impl Tile {
    fn filter(&self) -> Filter {
        serde_json::from_value(self.widget.filter.clone()).unwrap_or_default()
    }

    pub fn edit(&mut self, on: bool, cx: &mut Context<Self>) {
        self.editing = on;
        if on {
            self.stop_reordering(cx);
        } else {
            self.close(cx);
        }
        cx.notify();
    }

    fn configure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.widget.title.clone().unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(name)
                .placeholder(copy::NAME_PLACEHOLDER)
                .validate(|text, _| text.encode_utf16().count() <= NAME_LENGTH)
        });
        let listening = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.save_name(cx);
            }
        });
        self.unsaved = false;
        self.panel = Some(Panel::Settings(input, listening));
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.save_name(cx);
        self.panel = None;
        cx.notify();
    }

    fn save_name(&mut self, cx: &mut Context<Self>) {
        let Some(Panel::Settings(input, _)) = &self.panel else {
            return;
        };
        let typed = input.read(cx).value().trim().to_owned();
        let name = (!typed.is_empty()).then_some(typed);
        if name != self.name {
            self.name.clone_from(&name);
            self.change(json!({ "title": name }), cx);
        }
    }

    /// Uma gravação espera a anterior: a resposta traz o widget inteiro, e a mais velha
    /// não pode chegar por último.
    fn change(&mut self, change: Value, cx: &mut Context<Self>) {
        self.saving += 1;
        self.unsaved = false;
        let before = std::mem::replace(&mut self.writing, Task::ready(()));
        let (client, id) = (self.client.clone(), self.widget.id);
        self.writing = cx.spawn(async move |this, cx| {
            before.await;
            let writing = cx.background_spawn(async move { client.change_widget(id, change) });
            let changed = writing.await;
            this.update(cx, |this, cx| {
                this.saving -= 1;
                match changed {
                    Ok(mut widget) => {
                        // O lugar é da Home, e pode ter mudado enquanto isto gravava.
                        let at = &this.widget;
                        (widget.x, widget.y, widget.w, widget.h) = (at.x, at.y, at.w, at.h);
                        this.become_widget(widget, cx);
                    }
                    Err(_) => {
                        this.name.clone_from(&this.widget.title);
                        this.unsaved = true;
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Ele some enquanto o servidor apaga, e volta se o servidor recusar.
    fn remove(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        self.unsaved = false;
        self.leaving = true;
        let (client, id) = (self.client.clone(), self.widget.id);
        let removing = cx.background_spawn(async move { client.remove_widget(id) });
        let gone = cx.background_executor().timer(chrome_motion().duration);
        cx.spawn(async move |this, cx| {
            let removed = removing.await;
            if removed.is_ok() {
                gone.await;
            }
            this.update(cx, |this, cx| {
                if removed.is_ok() {
                    let gone = cx.entity_id();
                    this.home.update(cx, |home, cx| home.lose(gone, cx)).ok();
                    return;
                }
                this.leaving = false;
                this.unsaved = true;
                this.panel = Some(Panel::Remove);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Os botões do cabeçalho, enquanto a Home se arruma.
    pub fn controls(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let button = |id, glyph, label: &'static str, color| {
            Button::new(id)
                .ghost()
                .size(px(24.))
                .p_0()
                .accessibility_label(label)
                .child(icon(glyph, 14., color))
        };
        let configuring = matches!(self.panel, Some(Panel::Settings(..)));
        let removing = matches!(self.panel, Some(Panel::Remove));
        let tint = |on, color| if on { color } else { palette.faint };
        let (tile, content) = (cx.entity(), cx.entity());
        let settings = Popover::new("settings")
            .anchor(Anchor::TopRight)
            .trigger(button(
                "configure",
                "icons/sliders-horizontal.svg",
                copy::CONFIGURE,
                tint(configuring, palette.ink),
            ))
            .open(configuring)
            .on_open_change(move |open, window, cx| {
                tile.update(cx, |this, cx| match (open, &this.panel) {
                    (true, _) => this.configure(window, cx),
                    (false, Some(Panel::Settings(..))) => this.close(cx),
                    _ => {}
                });
            })
            .w(px(288.))
            .p_0()
            .content(move |_, window, cx| settings(&content, window, cx));
        let (tile, content) = (cx.entity(), cx.entity());
        let remove = Popover::new("removal")
            .anchor(Anchor::TopRight)
            .trigger(button(
                "remove-widget",
                "icons/trash.svg",
                copy::REMOVE,
                tint(removing, palette.danger),
            ))
            .open(removing)
            .on_open_change(move |open, _, cx| {
                tile.update(cx, |this, cx| {
                    if *open {
                        this.close(cx);
                        this.unsaved = false;
                        this.panel = Some(Panel::Remove);
                    } else if matches!(this.panel, Some(Panel::Remove)) {
                        this.panel = None;
                    }
                    cx.notify();
                });
            })
            .w(px(256.))
            .p_1()
            .content(move |_, _, cx| {
                let (stay, leave) = (content.clone(), content.clone());
                confirm(
                    &copy::REMOVING,
                    false,
                    move |_, _, cx| stay.update(cx, |this, cx| this.close(cx)),
                    move |_, _, cx| leave.update(cx, |this, cx| this.remove(cx)),
                    cx,
                )
                .when(content.read(cx).unsaved, |this| {
                    this.child(alert("not-removed", copy::NOT_REMOVED, cx))
                })
            });
        div()
            .flex()
            .flex_none()
            .gap_1()
            .child(settings)
            .child(remove)
    }
}

fn settings(tile: &Entity<Tile>, window: &Window, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let this = tile.read(cx);
    let widget = &this.widget;
    let filter = this.filter();
    let ready = this.saving == 0;
    let option = |id: ElementId, label: String, on: bool, change: Value| -> Pressable {
        let tile = tile.clone();
        chip(id, label, on, ready, cx)
            .max_w_full()
            .px_2()
            .py_1()
            .when(ready, |this| {
                this.on_click(move |_, _, cx| {
                    tile.update(cx, |this, cx| this.change(change.clone(), cx));
                })
            })
    };
    let kinds = OFFERED.map(|kind| {
        let on = widget.r#type == kind;
        let change = json!({ "type": kind });
        option(
            ("kind", kind as usize).into(),
            copy::kind(kind).into(),
            on,
            change,
        )
    });
    let piles = this.piles.iter().map(|pile| {
        let picked = toggled(Some(widget.pile_ids.clone()), &pile.id).unwrap_or_default();
        option(
            ("source", pile.id as usize).into(),
            pile.name.clone(),
            widget.pile_ids.contains(&pile.id),
            json!({ "pileIds": picked }),
        )
    });
    let chosen = filter.media_type.clone().unwrap_or_default();
    let types = this.shelf.read(cx).vocabulary.offered(&chosen);
    let types = types.into_iter().map(|info| {
        let next = Filter {
            media_type: toggled(filter.media_type.clone(), &info.slug),
            status: filter.status.clone(),
        };
        option(
            SharedString::from(format!("type-{}", info.slug)).into(),
            info.resolved.name,
            chosen.contains(&info.slug),
            json!({ "filter": next }),
        )
    });
    let statuses = STATUSES.map(|status| {
        let next = Filter {
            media_type: filter.media_type.clone(),
            status: toggled(filter.status.clone(), &status),
        };
        option(
            ("status", status as usize).into(),
            entry::status(status).into(),
            filter.status.iter().flatten().any(|held| *held == status),
            json!({ "filter": next }),
        )
    });
    // Um teto que veio de outro lugar também aparece.
    let other = widget.item_count.filter(|count| !LIMITS.contains(count));
    let limits = [None].into_iter().chain(LIMITS.map(Some));
    let limits = limits.chain(other.map(Some)).map(|limit| {
        let label = limit.map_or(copy::NO_LIMIT.to_owned(), |limit| limit.to_string());
        option(
            ("limit", limit.unwrap_or(0) as usize).into(),
            label,
            widget.item_count == limit,
            json!({ "itemCount": limit }),
        )
    });
    let label = |text| div().flex_none().text_color(palette.muted).child(text);
    let group = |text, options: Vec<Pressable>| {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(label(text))
            .child(div().flex().flex_wrap().gap_1().children(options))
    };
    let name = match &this.panel {
        Some(Panel::Settings(input, _)) => Some(input),
        _ => None,
    };
    // As pilhas não têm teto, e o painel tem.
    let tallest = (window.viewport_size().height * 0.7).min(px(448.));
    div()
        .id("settings-content")
        .max_h(tallest)
        .overflow_y_scroll()
        .p_3()
        .flex()
        .flex_col()
        .gap_4()
        .text_size(px(12.))
        .child(
            div()
                .text_color(palette.faint)
                .font_weight(FontWeight::MEDIUM)
                .child(copy::CONFIGURE.to_uppercase()),
        )
        .children(name.map(|input| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(label(copy::NAME))
                .child(
                    div().w(px(160.)).child(
                        Input::new(input)
                            .id("widget-name")
                            .aria_label(copy::NAME)
                            .small(),
                    ),
                )
        }))
        .child(group(copy::TYPE, kinds.into()))
        .child(
            group(copy::SOURCE, piles.collect()).when(widget.pile_ids.is_empty(), |this| {
                this.child(div().text_color(palette.faint).child(copy::SOURCE_HINT))
            }),
        )
        .child(group(library::MEDIA_TYPE, types.collect()))
        .child(group(library::STATUS, statuses.into()))
        .child(group(copy::LIMIT, limits.collect()))
        .when(this.unsaved, |this| {
            this.child(alert("unsaved", copy::UNSAVED, cx))
        })
}

#[cfg(test)]
mod tests {
    use super::toggled;
    use core::prelude::v1::test;

    #[test]
    fn a_filter_without_values_stops_existing() {
        assert_eq!(toggled(None, &1), Some(vec![1]));
        assert_eq!(toggled(Some(vec![1]), &2), Some(vec![1, 2]));
        assert_eq!(toggled(Some(vec![1, 2]), &1), Some(vec![2]));
        assert_eq!(toggled(Some(vec![2]), &2), None);
    }
}
