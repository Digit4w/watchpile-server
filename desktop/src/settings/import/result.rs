//! Como terminou o último import: os números, e o que não se pôde ler.
use super::super::{PROSE, divided, fact};
use super::{Import, Piece, copy};
use crate::copy::{number, since};
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::fine_print;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{ImportJob, ImportStatus};

/// O que aconteceu com as obras. O que não aconteceu com nenhuma não se diz, a não ser
/// que nada tenha entrado.
fn facts(job: &ImportJob, source: &str) -> Vec<(&'static str, i64, Option<&'static str>)> {
    if job.status == "failed" {
        return Vec::new();
    }
    let others = [
        (copy::SKIPPED, job.skipped, copy::SKIPPED_BODY),
        (copy::UPDATED, job.updated, copy::UPDATED_BODY),
        (copy::UNMATCHED, job.unmatched, copy::unmatched(source)),
    ];
    let others = others
        .into_iter()
        .filter(|(_, count, _)| *count > 0)
        .map(|(label, count, body)| (label, count, Some(body)));
    std::iter::once((copy::ADDED, job.added, None))
        .chain(others)
        .collect()
}

/// O que não se pôde ler, na ordem do arquivo: é por ela que se procura a linha.
fn problems(job: &ImportJob) -> Vec<String> {
    let mut problems: Vec<_> = job.problems.iter().collect();
    problems.sort_by_key(|problem| problem.row.unwrap_or(usize::MAX));
    problems.into_iter().map(copy::problem).collect()
}

impl Import {
    pub(super) fn result(&self, status: &ImportStatus, cx: &mut Context<Self>) -> Option<Div> {
        // Enquanto outro roda, quem fala é ele.
        if status.running.is_some() {
            return None;
        }
        let job = status.latest.as_ref()?;
        let source = job.source.as_deref()?;
        let name = copy::source(source);
        let palette = cx.palette();
        let failed = job.status == "failed";
        let title: SharedString = if failed {
            copy::failed(name).into()
        } else {
            copy::LAST.into()
        };
        let ended = job.finished_at.as_deref().unwrap_or(&job.started_at);
        let facts: Vec<_> = facts(job, source)
            .into_iter()
            .enumerate()
            .map(|(index, (label, count, body))| fact(label, number(count), body, index == 0, cx))
            .collect();
        let problems = problems(job);
        let shown = problems.len() as i64;
        let list = div()
            .id("problems")
            .role(Role::List)
            .aria_label(copy::unread(job.problem_count))
            .max_h(px(256.))
            .overflow_y_scroll()
            .px_3()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(palette.line)
            .text_size(px(14.))
            .text_color(palette.muted)
            .children(problems.into_iter().enumerate().map(|(index, problem)| {
                div()
                    .id(("problem", index))
                    .role(Role::ListItem)
                    .aria_label(problem.clone())
                    .py_2()
                    .when(index > 0, |this| {
                        this.border_t_1().border_color(palette.line)
                    })
                    .child(problem)
                    .test_support()
            }));
        let clear = Button::new("clear-history")
            .ghost()
            .small()
            .label(copy::CLEAR)
            .disabled(self.asking.is_some())
            .on_click(cx.listener(|this, _, _, cx| {
                this.ask(Piece::Result, cx, |client| client.clear_import_history());
            }));
        Some(
            divided(div(), cx)
                .pt_6()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .id("import-result")
                                .role(Role::Heading)
                                .aria_label(title.clone())
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title)
                                .test_support(),
                        )
                        .child(fine_print(format!("{name} · {}", since(ended)), cx)),
                )
                .when(failed, |this| {
                    let why = copy::why(job.error_kind.as_deref().unwrap_or_default());
                    this.child(
                        div()
                            .id("import-why")
                            .role(Role::Label)
                            .aria_label(why)
                            .max_w(PROSE)
                            .text_size(px(14.))
                            .text_color(palette.muted)
                            .child(why)
                            .test_support(),
                    )
                })
                .when(!facts.is_empty(), |this| this.child(div().children(facts)))
                .when(shown > 0, |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(palette.muted)
                                    .child(copy::unread(job.problem_count)),
                            )
                            .child(list)
                            .when(job.problem_count > shown, |this| {
                                let rest = copy::first(shown, job.problem_count);
                                this.child(super::super::status("problems-cut", rest, cx))
                            }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(fine_print(copy::KEPT, cx))
                        .child(clear),
                )
                .children(self.error(&Piece::Result, cx)),
        )
    }
}
