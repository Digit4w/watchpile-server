//! O desenho da tela de uma obra: a coluna da capa e do que a pessoa registra, e
//! ao lado o que a obra é.
use super::parts::{
    COVER, Header, back, columns, facts, header, known, links, page, rail, score_box, scores, small,
};
use super::{Notes, PREVIEW_COVER, Panel, Preview, Title};
use crate::assets::icon;
use crate::copy::{entry as shared, piles, title as copy, title::sources};
use crate::library::PADDING;
use crate::library::actions::{Offers, WIDTH, menu, piles as piles_panel};
use crate::library::entry::{cover, date, status_menu};
use crate::theme::{ActivePalette as _, RADIUS_LG, RADIUS_MD};
use crate::widgets::{confirm, notice, pressable};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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
            let room = self.total(cx).is_none_or(|total| progress < total);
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
        let info = self.info().filter(|_| self.counts(cx))?;
        let label = copy::progress(info.resolved.progress_unit.as_deref());
        let total = self
            .total(cx)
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

    fn column(&self, cx: &mut Context<Self>) -> Div {
        let details = self.catalog().read(cx).details.as_ref();
        let known = details.and_then(|details| known(details, self.info(), cx));
        let links = details.and_then(|details| links(details, cx));
        let activity = self.history.as_ref().and_then(|history| {
            let (started, last) = (history.started_at.as_ref()?, history.last_at.as_ref()?);
            let mut rows = vec![(copy::STARTED.to_owned(), date(started))];
            if last != started {
                rows.push((copy::LAST_ACTIVITY.to_owned(), date(last)));
            }
            Some(rows)
        });
        let covers = self.covers.read(cx);
        let borrowed = || covers.image(PREVIEW_COVER);
        let own = || covers.image(self.entry.id);
        // Enquanto o outro provedor não responde, a capa da obra fica.
        let image = if self.preview.is_some() && details.is_some() {
            borrowed()
        } else {
            own().or_else(borrowed)
        };
        div()
            .child(cover(&self.entry.title, image, COVER, RADIUS_LG, 30., cx))
            .child(self.status(cx))
            .children(self.progress(cx))
            .children(self.time(cx))
            .child(
                rail(piles::LABEL, None, cx).child(div().px_3().pb_2p5().child(self.piles.clone())),
            )
            .child(self.notes(cx))
            .children(known)
            .child(self.sources.clone())
            .children(links)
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
                &shared::REMOVING,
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
                menu(&this.entry, this.refreshing, Offers::default(), pick, cx)
            }
        }
    }

    fn score(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let below = if self.entry.rating.is_none() {
            small(copy::SCORE_HINT, cx).into_any_element()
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
        let field = number_field(
            "score",
            &self.rating,
            copy::YOUR_SCORE,
            20.,
            TextAlign::Left,
            cx,
        );
        let value = div()
            .flex()
            .items_center()
            .gap_1()
            .child(field)
            .child(small(copy::OUT_OF_TEN, cx));
        let yours = score_box(copy::YOUR_SCORE, value, Some(below), cx);
        scores(yours, self.catalog().read(cx).details.as_ref(), cx)
    }

    /// Decide a prévia sem sair do lugar em que se está na página.
    fn bar(&self, preview: &Preview, cx: &Context<Self>) -> Div {
        let palette = cx.palette();
        let catalog = preview.heard.catalog.read(cx);
        let title = sources::previewing(&preview.link.provider.name);
        let status = if preview.failed {
            sources::USE_FAILED
        } else if catalog.waiting {
            sources::PREVIEW_LOADING
        } else if catalog.failure.is_some() {
            sources::PREVIEW_FAILED
        } else {
            sources::PREVIEW_KEEPS
        };
        let words = div()
            .id("preview")
            .role(Role::Status)
            .aria_label(format!("{title}. {status}"))
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(small(status, cx).truncate())
            .test_support();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_6()
            .flex()
            .justify_center()
            .child(
                div()
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(RADIUS_MD)
                    .border_1()
                    .border_color(palette.line)
                    .bg(palette.card)
                    .shadow_lg()
                    .child(words)
                    .child(div().w(px(1.)).h_8().flex_none().bg(palette.line))
                    .child(
                        Button::new("cancel-preview")
                            .ghost()
                            .small()
                            .label(sources::CANCEL)
                            .disabled(preview.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_preview(cx))),
                    )
                    // Provedor fora do ar agora não impede de escolhê-lo.
                    .child(
                        Button::new("use-preview")
                            .primary()
                            .small()
                            .label(sources::USE)
                            .disabled(preview.saving)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.use_preview(window, cx);
                            })),
                    ),
            )
    }

    fn about(&self, cx: &mut Context<Self>) -> Div {
        let actions = self.actions(cx).into_any_element();
        let catalog = self.catalog().read(cx);
        let header = header(
            Header {
                title: self.entry.title.clone(),
                info: self.info(),
                details: catalog.details.as_ref(),
                slow: catalog.slow,
                settled: !catalog.waiting,
                actions: Some(actions),
            },
            cx,
        );
        div()
            .children(header)
            .child(self.score(cx))
            .child(self.catalog().clone())
    }
}

impl Render for Title {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.gone {
            return div()
                .px(px(PADDING))
                .pt_4()
                .child(
                    notice(copy::GONE, copy::GONE_BODY, cx.palette().line, cx).child(
                        Button::new("to-library")
                            .outline()
                            .label(copy::TO_LIBRARY)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(super::Event::Home))),
                    ),
                )
                .into_any_element();
        }
        let previewed = self.preview.as_ref().and_then(|preview| {
            let details = preview.heard.catalog.read(cx).details.as_ref();
            details?.art.clone()
        });
        self.covers.update(cx, |covers, cx| {
            let own = self.entry.art.as_deref();
            let waiting = own.is_some() && covers.image(self.entry.id).is_none();
            let stand_in = self.stand_in.as_deref().filter(|_| waiting);
            let borrowed = previewed.as_deref().or(stand_in);
            let art = [(self.entry.id, own), (PREVIEW_COVER, borrowed)];
            let art = art.into_iter().filter_map(|(key, art)| Some((key, art?)));
            covers.hold(art, COVER, window, cx);
        });
        let back = back(cx).on_click(cx.listener(|this, _, _, cx| this.leave(cx)));
        let bar = self.preview.as_ref().map(|preview| self.bar(preview, cx));
        let content = columns(self.column(cx), self.about(cx))
            // O fim da página ainda se lê por cima da barra.
            .when(bar.is_some(), |this| this.pb(px(72.)));
        page(&self.scroll, back, content)
            .children(bar)
            .into_any_element()
    }
}
