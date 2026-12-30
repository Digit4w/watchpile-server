//! Os trabalhos em andamento. Um import são dois passos na mesma peça, cada um com o seu
//! número: trazer as obras, e buscar a arte delas.
use super::super::{described, divided, row};
use super::sources::tile;
use super::{Import, Piece, copy};
use crate::assets::icon;
use crate::copy::since;
use crate::theme::{ActivePalette as _, RADIUS_LG};
use crate::widgets::fine_print;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{ImportJob, ImportStatus};

enum Step {
    Done,
    /// Quanto já foi, quando já se sabe quanto há.
    Now(Option<String>),
    Next,
    Stopped(String),
}

fn progress(job: &ImportJob) -> Option<String> {
    job.total.map(|total| copy::progress(job.processed, total))
}

fn step(id: &'static str, label: &'static str, step: Step, cx: &App) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let circle = |color| div().size_1p5().rounded_full().bg(color).into_any_element();
    let (mark, tone) = match &step {
        Step::Done => (
            icon("icons/check.svg", 16., palette.muted).into_any_element(),
            palette.muted,
        ),
        Step::Now(_) => (circle(palette.ink), palette.ink),
        Step::Next => (circle(palette.line), palette.faint),
        Step::Stopped(_) => (
            icon("icons/triangle-alert.svg", 15., palette.warning).into_any_element(),
            palette.ink,
        ),
    };
    let current = matches!(step, Step::Now(_) | Step::Stopped(_));
    let counts = matches!(step, Step::Now(_));
    let (said, color) = match step {
        Step::Done => (Some(copy::DONE.to_owned()), palette.faint),
        Step::Now(progress) => (progress, palette.ink),
        Step::Next => (Some(copy::NEXT.to_owned()), palette.faint),
        Step::Stopped(at) => (Some(at), palette.warning),
    };
    let whole = match &said {
        Some(said) => format!("{label}, {said}"),
        None => label.to_owned(),
    };
    div()
        .id(id)
        .role(Role::ListItem)
        .aria_label(whole)
        .flex()
        .items_center()
        .gap_3()
        .text_size(px(14.))
        .child(
            div()
                .size_4()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(mark),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(tone)
                .when(current, |this| this.font_weight(FontWeight::MEDIUM))
                .child(label),
        )
        .children(said.map(|said| {
            div()
                .flex_none()
                .text_color(color)
                .when(counts, |this| {
                    this.font_family(cx.theme().mono_font_family.clone())
                })
                .child(said)
        }))
        .test_support()
}

impl Import {
    /// O que está vindo de uma fonte. A busca de arte que se pediu à parte não tem fonte,
    /// e se acompanha onde foi pedida.
    pub(super) fn work(&self, status: &ImportStatus, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let importing = status.running.as_ref().map(|job| (job, false, status.mine));
        let fetching = status.enriching.as_ref().map(|job| (job, true, true));
        [importing, fetching]
            .into_iter()
            .flatten()
            .filter_map(|(job, fetching, mine)| {
                let source = job.source.as_deref()?;
                Some(self.card(job, source, fetching, mine, cx))
            })
            .collect()
    }

    fn card(
        &self,
        job: &ImportJob,
        source: &str,
        fetching: bool,
        mine: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let stopped = !job.is_running();
        let (reading, artwork) = match (fetching, stopped) {
            (false, _) => (Step::Now(progress(job)), Step::Next),
            (true, false) => (Step::Done, Step::Now(progress(job))),
            (true, true) => {
                let at = copy::stopped_at(job.processed, job.total.unwrap_or_default());
                (Step::Done, Step::Stopped(at))
            }
        };
        let body = match (stopped, mine) {
            (true, _) => copy::STOPPED_BODY,
            (false, true) => copy::WORK_BODY,
            (false, false) => copy::BUSY_THEIRS,
        };
        let id = job.id;
        let busy = self.asking.is_some();
        let actions = if stopped {
            vec![
                Button::new("continue-artwork")
                    .primary()
                    .label(copy::CONTINUE)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ask(Piece::Work(id), cx, |client| client.fill_missing());
                    })),
                Button::new("dismiss-work")
                    .outline()
                    .label(copy::DISMISS)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ask(Piece::Work(id), cx, move |client| client.dismiss_job(id));
                    })),
            ]
        } else {
            vec![self.stop_button("stop-work", Piece::Work(id), job, cx)]
        };
        // Podem ser dois: outro import enquanto a arte do anterior ainda vem.
        div()
            .id(("job", id as usize))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(if stopped {
                palette.warning.opacity(0.4)
            } else {
                palette.line
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(tile(source, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(copy::bringing(copy::source(source))),
                            )
                            .child(fine_print(since(&job.started_at), cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(step("reading", copy::READING, reading, cx))
                    .child(divided(div(), cx).pt_3().child(step(
                        "artwork",
                        copy::ARTWORK,
                        artwork,
                        cx,
                    ))),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(body),
            )
            .children(self.error(&Piece::Work(id), cx))
            .when(mine, |this| {
                this.child(div().flex().justify_end().gap_2().children(actions))
            })
    }

    fn stop_button(
        &self,
        id: &'static str,
        piece: Piece,
        job: &ImportJob,
        cx: &mut Context<Self>,
    ) -> Button {
        let stopping = job.cancel_requested_at.is_some();
        let job = job.id;
        Button::new(id)
            .outline()
            .label(if stopping { copy::STOPPING } else { copy::STOP })
            .disabled(stopping || self.asking.is_some())
            .on_click(cx.listener(move |this, _, _, cx| this.stop(piece.clone(), job, cx)))
    }

    /// Quanto já foi, e como parar, no lugar do botão que começou.
    fn run(
        &self,
        (count, stop): (&'static str, &'static str),
        piece: Piece,
        job: &ImportJob,
        cx: &mut Context<Self>,
    ) -> Div {
        let said: SharedString = progress(job).unwrap_or(copy::STARTING.to_owned()).into();
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .id(count)
                    .role(Role::Status)
                    .aria_label(said.clone())
                    .text_size(px(14.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(said)
                    .test_support(),
            )
            .child(self.stop_button(stop, piece, job, cx))
    }

    pub(super) fn fill(&self, status: &ImportStatus, cx: &mut Context<Self>) -> Div {
        let fetching = status.enriching.as_ref().filter(|job| job.is_running());
        let action = match fetching {
            Some(job) if job.source.is_none() => {
                self.run(("filling", "stop-filling"), Piece::Fill, job, cx)
            }
            _ => div().child(
                Button::new("fill")
                    .outline()
                    .label(copy::fill(status.pending))
                    .disabled(status.pending == 0 || fetching.is_some() || self.asking.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ask(Piece::Fill, cx, |client| client.fill_missing());
                    })),
            ),
        };
        divided(row(described(copy::FILL, copy::FILL_BODY, cx), action), cx)
            .pt_6()
            .map(|this| self.explained(this, copy::FILL_NOTE, &Piece::Fill, cx))
    }

    pub(super) fn refresh(&self, status: &ImportStatus, cx: &mut Context<Self>) -> Div {
        let last = status.refreshing.as_ref();
        let action = match last.filter(|job| job.is_running()) {
            Some(job) => self.run(("refreshing", "stop-refreshing"), Piece::Refresh, job, cx),
            None => div().child(
                Button::new("refresh")
                    .outline()
                    .label(copy::REFRESH_START)
                    .disabled(self.asking.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ask(Piece::Refresh, cx, |client| client.refresh_library());
                    })),
            ),
        };
        let ended = last.filter(|job| !job.is_running()).map(|job| {
            if job.status == "done" {
                copy::refreshed(job.updated)
            } else {
                copy::stopped_at(job.processed, job.total.unwrap_or_default())
            }
        });
        let about = described(copy::REFRESH, copy::REFRESH_BODY, cx)
            .children(ended.map(|ended| super::super::status("refreshed", ended, cx)));
        divided(row(about, action), cx)
            .pt_6()
            .map(|this| self.explained(this, copy::REFRESH_NOTE, &Piece::Refresh, cx))
    }

    /// Uma linha com a letra miúda dela embaixo, e o que deu errado.
    fn explained(&self, line: Div, note: &'static str, piece: &Piece, cx: &App) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(line)
            .child(fine_print(note, cx))
            .children(self.error(piece, cx))
    }
}
