//! O desenho da tela de uma obra: a coluna da capa e do que a pessoa registra, e
//! ao lado o que a obra é.
use super::{Notes, Panel, Title};
use crate::assets::icon;
use crate::client::is_web;
use crate::copy::{ago, entry as shared, number, piles, title as copy};
use crate::library::PADDING;
use crate::library::actions::{WIDTH, confirm, menu, piles as piles_panel};
use crate::library::entry::{cover, date, status_menu, type_icon};
use crate::theme::{ActivePalette as _, RADIUS_LG, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Pressable, notice, pressable};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::Details;

pub const COVER: Size<Pixels> = size(px(200.), px(300.));

fn heading(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(11.))
        .text_color(cx.palette().faint)
        .child(label.into())
}

fn block(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(cx.palette().line)
}

/// Uma caixa da coluna. À direita do rótulo vai o estado dela, se houver.
fn rail(label: impl Into<SharedString>, extra: Option<AnyElement>, cx: &App) -> Div {
    block(cx).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .pt_2p5()
            .pb_1()
            .child(heading(label, cx))
            .children(extra),
    )
}

fn facts(label: &'static str, rows: Vec<(String, String)>, cx: &App) -> Option<Div> {
    let palette = cx.palette();
    (!rows.is_empty()).then(|| {
        rail(label, None, cx)
            .pb_2()
            .text_size(px(12.))
            .children(rows.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .child(div().flex_none().text_color(palette.faint).child(label))
                    .child(div().min_w_0().truncate().child(value))
            }))
    })
}

/// Uma parte da página, com o que resume ela à direita do nome.
pub fn section(title: impl Into<SharedString>, aside: Option<String>, cx: &App) -> Div {
    let title = title.into();
    div().flex().flex_col().gap_3().child(
        div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .children(aside.map(|aside| {
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(cx.palette().faint)
                    .child(aside)
            })),
    )
}

/// Um número que se edita no lugar em que se lê, na largura do que está escrito.
fn number_field(
    id: &'static str,
    input: &Entity<InputState>,
    label: impl Into<SharedString>,
    text_size: f32,
    align: TextAlign,
    cx: &App,
) -> Div {
    let digits = input.read(cx).value().chars().count().clamp(1, 6) as f32;
    // Um algarismo tem uns 0,62 do corpo, e sobra o lugar do cursor.
    let width = digits * text_size * 0.62 + 6.;
    div().w(px(width)).flex_none().child(
        Input::new(input)
            .id(id)
            .aria_label(label)
            .appearance(false)
            .px_0()
            .text_size(px(text_size))
            .text_align(align)
            .font_weight(FontWeight::MEDIUM),
    )
}

impl Title {
    fn back(cx: &mut Context<Self>) -> Pressable {
        let palette = cx.palette();
        pressable("back", copy::BACK, true, cx)
            .h_9()
            .ml(px(-8.))
            .pl_2()
            .pr_3()
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(14.))
            .text_color(palette.muted)
            .hover(|style| style.bg(palette.raised).text_color(palette.ink))
            .child(icon("icons/chevron-left.svg", 16., palette.muted))
            .child(copy::BACK)
            .on_click(cx.listener(|this, _, _, cx| this.leave(cx)))
    }

    fn status(&self, cx: &mut Context<Self>) -> Popover {
        let palette = cx.palette();
        let title = cx.entity();
        let current = self.entry.status;
        let trigger = Button::new("status")
            .primary()
            .w_full()
            .h_11()
            .accessibility_label(shared::status(current))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(shared::status(current))
                    .child(icon("icons/chevron-down.svg", 14., palette.surface)),
            );
        status_menu(
            Popover::new("status-menu")
                .anchor(Anchor::TopCenter)
                .trigger(trigger),
            current,
            move |status, window, cx| {
                title.update(cx, |this, cx| this.set_status(status, window, cx));
            },
        )
    }

    fn step(&self, delta: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let progress = self.entry.progress;
        let (id, glyph, label, enabled) = if delta < 0 {
            ("less", "icons/minus.svg", shared::DECREASE, progress > 0)
        } else {
            let room = self.total().is_none_or(|total| progress < total);
            ("more", "icons/plus.svg", shared::INCREASE, room)
        };
        pressable(id, label, enabled, cx)
            .size_8()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(icon(glyph, 15., palette.muted))
            .when(enabled, |this| {
                this.hover(|style| style.bg(palette.raised))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.advance(delta, window, cx);
                    }))
            })
    }

    fn progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let info = self.info().filter(|_| self.counts())?;
        let label = copy::progress(info.resolved.progress_unit.as_deref());
        let total = self
            .total()
            .map_or("?".to_owned(), |total| total.to_string());
        Some(
            rail(label.clone(), None, cx).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .child(self.step(-1, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_size(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(number_field(
                                "progress",
                                &self.progress,
                                label,
                                16.,
                                TextAlign::Right,
                                cx,
                            ))
                            .child(
                                div()
                                    .text_color(cx.palette().faint)
                                    .child(format!("/ {total}")),
                            ),
                    )
                    .child(self.step(1, cx)),
            ),
        )
    }

    fn time(&self, cx: &App) -> Option<Div> {
        self.info().filter(|info| info.tracks_time)?;
        let unit = |text| {
            div()
                .text_size(px(12.))
                .text_color(cx.palette().faint)
                .child(text)
        };
        let part = |id, input, label| number_field(id, input, label, 16., TextAlign::Right, cx);
        Some(
            rail(copy::TIME_SPENT, None, cx).child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .px_2()
                    .pb_2()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(part("hours", &self.hours, copy::HOURS))
                    .child(unit(copy::HOUR_UNIT))
                    .child(part("minutes", &self.minutes, copy::MINUTES))
                    .child(unit(copy::MINUTE_UNIT)),
            ),
        )
    }

    fn notes(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        if !self.noting {
            return rail(copy::NOTES, None, cx).child(
                pressable("add-note", copy::ADD_NOTE, true, cx)
                    .mx_1p5()
                    .mb_1p5()
                    .px_1p5()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .hover(|style| style.text_color(palette.ink))
                    .child(copy::ADD_NOTE)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.noting = true;
                        this.notes.update(cx, |notes, cx| notes.focus(window, cx));
                        cx.notify();
                    })),
            );
        }
        let empty = self.notes.read(cx).value().is_empty() && self.entry.notes.is_none();
        let (text, color) = match self.notes_state {
            Notes::Saved => (copy::SAVED, palette.faint),
            Notes::Saving => (copy::SAVING, palette.faint),
            Notes::Failed => (copy::NOT_SAVED, palette.danger),
        };
        let mark = (!empty).then(|| {
            div()
                .id("notes-state")
                .role(Role::Status)
                .aria_label(text)
                .flex_none()
                .text_size(px(11.))
                .text_color(color)
                .child(text)
                .test_support()
                .into_any_element()
        });
        rail(copy::NOTES, mark, cx).child(
            div().px_3().pb_2p5().child(
                Textarea::new(&self.notes)
                    .accessibility_id("notes")
                    .aria_label(copy::NOTES)
                    .small(),
            ),
        )
    }

    fn links(details: &Details, cx: &App) -> Option<Div> {
        let mut links = details
            .links
            .iter()
            // O endereço vem do provedor, e quem o abre é o sistema.
            .filter(|link| is_web(&link.url))
            .enumerate()
            .peekable();
        links.peek()?;
        Some(
            rail(copy::LINKS, None, cx)
                .pb_1p5()
                .children(links.map(|(index, link)| {
                    let url = link.url.clone();
                    pressable(("link", index), link.label.clone(), true, cx)
                        .role(Role::Link)
                        .mx_1p5()
                        .px_1p5()
                        .py_1()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .text_size(px(12.))
                        .hover(|style| style.bg(cx.palette().raised))
                        .child(div().min_w_0().truncate().child(link.label.clone()))
                        .child(icon("icons/external-link.svg", 12., cx.palette().faint))
                        .on_click(move |_, _, cx| cx.open_url(&url))
                })),
        )
    }

    fn column(&self, cx: &mut Context<Self>) -> Div {
        let details = self.details.as_ref();
        let known = details.map(|details| {
            let mut rows = vec![
                (copy::FORMAT.to_owned(), details.subtype.clone()),
                (copy::YEAR.to_owned(), details.year.map(|y| y.to_string())),
            ];
            if let Some(label) = &details.unit_group_label {
                // O grupo zero são os especiais, fora da sequência.
                let groups = details.unit_groups.iter().filter(|group| group.number > 0);
                let count = Some(groups.count()).filter(|count| *count > 0);
                rows.push((label.clone(), count.map(|count| count.to_string())));
            }
            let unit = self
                .info()
                .and_then(|info| info.resolved.progress_unit.clone());
            if let Some(unit) = unit {
                let total = details.total.filter(|total| *total > 0);
                rows.push((unit, total.map(number)));
            }
            rows.into_iter()
                .filter_map(|(label, value)| Some((label, value?)))
                .collect::<Vec<_>>()
        });
        let activity = self.history.as_ref().and_then(|history| {
            let (started, last) = (history.started_at.as_ref()?, history.last_at.as_ref()?);
            let mut rows = vec![(copy::STARTED.to_owned(), date(started))];
            if last != started {
                rows.push((copy::LAST_ACTIVITY.to_owned(), date(last)));
            }
            Some(rows)
        });
        let image = self.covers.read(cx).image(self.entry.id);
        div()
            .w(COVER.width)
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .child(cover(&self.entry.title, image, COVER, RADIUS_LG, 30., cx))
            .child(self.status(cx))
            .children(self.progress(cx))
            .children(self.time(cx))
            .child(
                rail(piles::LABEL, None, cx).child(div().px_3().pb_2p5().child(self.piles.clone())),
            )
            .child(self.notes(cx))
            .children(known.and_then(|rows| facts(copy::DETAILS, rows, cx)))
            .children(details.and_then(|details| Self::links(details, cx)))
            .children(activity.and_then(|rows| facts(copy::ACTIVITY, rows, cx)))
    }

    fn actions(&self, cx: &mut Context<Self>) -> Popover {
        let title = cx.entity();
        let content = title.clone();
        let trigger = Button::new("actions")
            .ghost()
            .size(px(36.))
            .p_0()
            .accessibility_label(shared::MORE_ACTIONS)
            .child(icon("icons/ellipsis.svg", 18., cx.palette().muted));
        Popover::new("actions-panel")
            .anchor(Anchor::TopRight)
            .trigger(trigger)
            .open(self.panel.is_some())
            .on_open_change(move |open, window, cx| {
                let panel = open.then_some(Panel::Menu);
                title.update(cx, |this, cx| {
                    if *open || this.panel.is_some() {
                        this.show(panel, window, cx);
                    }
                });
            })
            .w(WIDTH)
            .p_1()
            .content(move |_, _, cx| Self::panel(&content, cx))
    }

    fn panel(title: &Entity<Self>, cx: &App) -> Div {
        let this = title.read(cx);
        let owner = title.clone();
        let back = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            owner.update(cx, |this, cx| this.show(Some(Panel::Menu), window, cx));
        };
        let owner = title.clone();
        match this.panel {
            Some(Panel::Confirm) => confirm(
                this.removing,
                back,
                move |_, _, cx| owner.update(cx, |this, cx| this.remove(cx)),
                cx,
            ),
            Some(Panel::Piles) => piles_panel(this.menu_piles.clone(), back, cx),
            _ => {
                let pick = move |pick, window: &mut Window, cx: &mut App| {
                    owner.update(cx, |this, cx| this.pick(pick, window, cx));
                };
                menu(&this.entry, this.refreshing, false, pick, cx)
            }
        }
    }

    fn score(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let box_ = || block(cx).flex_1().min_w(px(128.)).px_3().py_2().gap_0p5();
        let small = |text: String| {
            div()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(text)
        };
        let value = || {
            div()
                .h_8()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(20.))
                .font_weight(FontWeight::MEDIUM)
        };
        let theirs = self.details.as_ref().and_then(|details| {
            let score = details.score?;
            Some(
                box_()
                    .child(heading(copy::provider_score(&details.provider.name), cx))
                    .child(
                        value()
                            .text_color(palette.muted)
                            .child(format!("{score:.1}"))
                            .child(small(copy::OUT_OF_TEN.into())),
                    )
                    .children(details.votes.map(|votes| small(copy::votes(votes)))),
            )
        });
        let below = if self.entry.rating.is_none() {
            small(copy::SCORE_HINT.into()).into_any_element()
        } else {
            div()
                .flex()
                .child(
                    pressable("clear-score", copy::CLEAR_SCORE, true, cx)
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .hover(|style| style.text_color(palette.ink))
                        .child(copy::CLEAR_SCORE)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_rating(None, window, cx);
                        })),
                )
                .into_any_element()
        };
        div()
            .max_w(px(448.))
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                box_()
                    .child(heading(copy::YOUR_SCORE, cx))
                    .child(
                        value()
                            .child(number_field(
                                "score",
                                &self.rating,
                                copy::YOUR_SCORE,
                                20.,
                                TextAlign::Left,
                                cx,
                            ))
                            .child(small(copy::OUT_OF_TEN.into())),
                    )
                    .child(below),
            )
            .children(theirs)
    }

    fn about(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let details = self.details.as_ref();
        let info = self.info();
        let saved = details.and_then(|details| details.snapshot.as_ref());
        let meta = details.map(|details| {
            let year = details.year.map(|year| year.to_string());
            let parts = [year, Some(copy::from(&details.provider.name))];
            parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
        });
        let synopsis = details.and_then(|details| details.synopsis.clone());
        let missing = (synopsis.is_none() && !self.waiting).then_some(copy::NO_SYNOPSIS);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_8()
            .children(saved.map(|saved| {
                let text = copy::snapshot(&ago(age(&saved.fetched_at)), saved.reason);
                // Acima do que ela ressalva.
                div().flex().child(
                    div()
                        .id("saved-copy")
                        .role(Role::Label)
                        .aria_label(text.clone())
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .px_2()
                        .py_1()
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(palette.line)
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child(icon("icons/rotate-ccw-clock.svg", 12., palette.muted))
                        .child(div().min_w_0().child(text))
                        .test_support(),
                )
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .children(info.map(|info| {
                                div()
                                    .h_6()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2()
                                    .rounded(RADIUS_SM)
                                    .bg(palette.raised)
                                    .text_size(px(12.))
                                    .text_color(palette.muted)
                                    .child(icon(type_icon(Some(info)), 12., palette.muted))
                                    .child(info.resolved.name.clone())
                            }))
                            .children(meta.map(|meta| {
                                div()
                                    .text_size(px(14.))
                                    .text_color(palette.faint)
                                    .child(meta)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .id("title-name")
                                    .role(Role::Heading)
                                    .aria_label(self.entry.title.clone())
                                    .min_w_0()
                                    .text_size(px(24.))
                                    .line_height(px(30.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(self.entry.title.clone())
                                    .test_support(),
                            )
                            .child(div().flex_none().child(self.actions(cx))),
                    )
                    .children(synopsis.map(|text| {
                        div()
                            .max_w(px(768.))
                            .text_size(px(14.))
                            .line_height(px(23.))
                            .text_color(palette.muted)
                            .child(text)
                    }))
                    .children(missing.map(|text| {
                        div()
                            .text_size(px(14.))
                            .italic()
                            .text_color(palette.faint)
                            .child(text)
                    })),
            )
            .child(self.score(cx))
            .children(self.groups(window, cx))
            .children(self.units(window, cx))
    }
}

/// Há quantos segundos.
fn age(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|then| (chrono::Utc::now() - then.to_utc()).num_seconds())
        .unwrap_or_default()
}

impl Render for Title {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div()
            .id("title")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(PADDING))
            .pt_4()
            .pb_8()
            .flex()
            .flex_col()
            .gap_4();
        if self.gone {
            return page
                .child(
                    notice(copy::GONE, copy::GONE_BODY, cx.palette().line, cx).child(
                        Button::new("to-library")
                            .outline()
                            .label(copy::TO_LIBRARY)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(super::Event::Closed))),
                    ),
                )
                .into_any_element();
        }
        self.covers.update(cx, |covers, cx| {
            let art = self.entry.art.as_deref();
            covers.hold(art.map(|art| (self.entry.id, art)), COVER, window, cx);
        });
        div()
            .relative()
            .size_full()
            .child(
                page.child(div().flex().flex_none().child(Self::back(cx)))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap_8()
                            .child(self.column(cx))
                            .child(self.about(window, cx)),
                    ),
            )
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}
