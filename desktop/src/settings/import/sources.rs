//! De onde a biblioteca vem: a regra que vale para todas as fontes, e uma caixa para
//! cada uma.
use super::{Import, Piece, copy};
use crate::assets::icon;
use crate::client::Failure;
use crate::copy::settings::open;
use crate::settings::{Event, Section};
use crate::theme::{ActivePalette as _, DISABLED, RADIUS_LG, RADIUS_MD};
use crate::widgets::{chip, field_error, fine_print};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{CSV_MAX_BYTES, ImportMode, ImportStatus};

/// O símbolo de uma fonte. O contrato do MyAnimeList só libera a marca dele para dar
/// crédito, então ele fica na inicial.
pub(super) fn tile(slug: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let tile = div()
        .size_10()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_MD)
        .bg(palette.raised)
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.faint);
    match slug {
        "csv" => tile.child(icon("brand.svg", 22., palette.accent)),
        "anilist" => tile.child(img("anilist.svg").size(px(22.))),
        _ => tile.children(copy::source(slug).get(..1).map(str::to_owned)),
    }
}

/// A moldura de uma fonte: a marca, o nome, e o que ela pede.
fn frame(slug: &'static str, available: bool, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .p_4()
        .flex()
        .flex_col()
        .gap_4()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(palette.line)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .when(!available, |this| this.opacity(DISABLED))
                .child(tile(slug, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(copy::source(slug)),
                        )
                        .child(fine_print(copy::from(slug), cx)),
                ),
        )
}

/// O pé da caixa: embaixo de tudo, para os botões de caixas vizinhas se alinharem.
fn foot(button: Button) -> Div {
    div().mt_auto().flex().justify_end().child(button)
}

impl Import {
    pub(super) fn start(&self, status: &ImportStatus, cx: &mut Context<Self>) -> Div {
        let busy = status.running.is_some();
        // O serviço é uma marca a reconhecer. O arquivo é nosso, e ocupa a fileira.
        let profiles = self.profiles.iter().map(|profile| {
            let slug = profile.slug;
            let known = status.sources.iter().find(|source| source.slug == slug);
            let available = known.is_some_and(|source| source.available);
            let frame = frame(slug, available, cx).flex_1().min_w(px(260.));
            if !available {
                let settle = Button::new("open-providers")
                    .outline()
                    .label(open(Section::Providers))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::Show(Section::Providers))));
                return frame
                    .child(fine_print(copy::NO_KEY, cx).text_color(cx.palette().muted))
                    .child(foot(settle));
            }
            let empty = profile.username.read(cx).value().trim().is_empty();
            frame
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            Input::new(&profile.username)
                                .id(SharedString::from(format!("{slug}-username")))
                                .aria_label(copy::username(copy::source(slug))),
                        )
                        .child(fine_print(copy::PUBLIC, cx))
                        .children(self.error(&Piece::Source(slug), cx)),
                )
                .child(foot(
                    Button::new(slug)
                        .primary()
                        .label(copy::START)
                        .disabled(busy || empty || self.asking.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| this.bring_profile(slug, cx))),
                ))
        });
        let profiles: Vec<_> = profiles.collect();
        let mut form = div().flex().flex_col().gap_4().child(self.rule(cx));
        if busy {
            let why = if status.mine {
                copy::BUSY_MINE
            } else {
                copy::BUSY_THEIRS
            };
            form = form.child(
                div()
                    .id("import-busy")
                    .role(Role::Status)
                    .aria_label(why)
                    .text_size(px(14.))
                    .text_color(cx.palette().muted)
                    .child(why)
                    .test_support(),
            );
        }
        form.child(div().flex().flex_wrap().gap_4().children(profiles))
            .child(self.csv(busy, cx))
    }

    /// O que fazer com o que a pessoa já tem. Vale para qualquer fonte, e por isso se diz
    /// uma vez, antes delas.
    fn rule(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let modes = [
            ("skip", copy::SKIP, ImportMode::Skip),
            ("overwrite", copy::OVERWRITE, ImportMode::Overwrite),
        ]
        .map(|(id, label, mode)| {
            chip(id, label, self.mode == mode, true, cx)
                .h_8()
                .px_3()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.mode = mode;
                    cx.notify();
                }))
        });
        let hint = if self.mode == ImportMode::Skip {
            copy::SKIP_HINT
        } else {
            copy::OVERWRITE_HINT
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(copy::ALREADY_THERE),
            )
            .child(div().flex().gap_2().children(modes))
            .child(super::super::status("import-rule", hint, cx))
    }

    fn csv(&self, busy: bool, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let chosen = self.file.as_ref().map(|path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        });
        let ready = chosen.is_some();
        let name: SharedString = chosen.unwrap_or(copy::NO_FILE.to_owned()).into();
        let pick = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                Button::new("pick-csv")
                    .outline()
                    .label(copy::CHOOSE)
                    .on_click(cx.listener(|this, _, _, cx| this.pick(cx))),
            )
            .child(
                div()
                    .id("csv-name")
                    .role(Role::Label)
                    .aria_label(name.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(if ready { palette.muted } else { palette.faint })
                    .child(name)
                    .test_support(),
            );
        frame("csv", true, cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(pick)
                    .child(fine_print(copy::COLUMNS, cx))
                    .when(self.no_picker, |this| {
                        this.child(field_error("no-picker", copy::NO_PICKER, cx))
                    })
                    .children(self.error(&Piece::Source("csv"), cx)),
            )
            .child(foot(
                Button::new("import-csv")
                    .primary()
                    .label(copy::START)
                    .disabled(busy || !ready || self.asking.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.bring_file(cx))),
            ))
    }

    fn pick(&mut self, cx: &mut Context<Self>) {
        let asking = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.no_picker = false;
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok(Ok(Some(paths))) => {
                        this.file = paths.into_iter().next();
                        this.failed = None;
                    }
                    Ok(Err(_)) => this.no_picker = true,
                    // Desistiu de escolher.
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn bring_file(&mut self, cx: &mut Context<Self>) {
        let (Some(path), None) = (self.file.clone(), self.running()) else {
            return;
        };
        let mode = self.mode;
        self.ask(Piece::Source("csv"), cx, move |client| {
            // Quem escolhe um filme por engano não o lê inteiro para ouvir que não serve.
            if std::fs::metadata(&path)?.len() > CSV_MAX_BYTES as u64 {
                return Err(Failure::Refused(413));
            }
            client.import_csv(std::fs::read(&path)?, mode)
        });
    }

    pub(super) fn bring_profile(&mut self, slug: &'static str, cx: &mut Context<Self>) {
        let found = self.profiles.iter().find(|profile| profile.slug == slug);
        let username = found.map(|profile| profile.username.read(cx).value());
        let username = username.unwrap_or_default().trim().to_owned();
        if username.is_empty() || self.running().is_some() {
            return;
        }
        let mode = self.mode;
        self.ask(Piece::Source(slug), cx, move |client| {
            client.import_profile(slug, &username, mode)
        });
    }
}
