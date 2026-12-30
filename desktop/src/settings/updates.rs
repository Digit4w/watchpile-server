//! Se saiu versão nova, e baixar e trocar este app por ela.
use super::{
    Event, Panel, Section, divided, fact, header, row, signed_out, status, toggle, unreadable,
};
use crate::client::{Client, Result, is_web};
use crate::copy::settings::updates as copy;
use crate::copy::since;
use crate::theme::ActivePalette as _;
use crate::widgets::field_error;
use gpui_kit::base::{Progress, ProgressIndicator, ProgressTrack};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;
use std::time::Duration;
use watchpile_server::api::{self, Download, DownloadState};

/// De quanto em quanto tempo se pergunta quanto do instalador já veio.
const EVERY: Duration = Duration::from_millis(700);

pub struct Updates {
    client: Client,
    known: Option<api::Updates>,
    checking: bool,
    starting: bool,
    installing: bool,
    /// O que se acabou de escolher, enquanto o servidor não respondeu.
    wanted: Option<bool>,
    /// Uma escrita espera a anterior: a última escolha é a que fica.
    saving: Task<()>,
    /// Largar a tarefa para de acompanhar o download.
    watching: Task<()>,
    failed: Option<&'static str>,
    broken: bool,
}

/// O que se pode afirmar da versão instalada.
fn verdict(known: &api::Updates) -> String {
    match &known.latest {
        _ if !known.enabled => copy::OFF.to_owned(),
        Some(version) if known.update_available => copy::available(version),
        Some(_) => copy::NEWEST.to_owned(),
        None if known.checked_at.is_some() => copy::UNANSWERED.to_owned(),
        None => copy::NEVER.to_owned(),
    }
}

/// A barra e o quanto já veio. Sem tamanho conhecido a barra não inventa porcentagem.
fn download_progress(download: &Download, cx: &App) -> Div {
    let palette = cx.palette();
    let received = download.received.unwrap_or(0);
    let total = download.total.filter(|&total| total > 0);
    let (bar, text) = match total {
        Some(total) => {
            let pct = ((received as f64 / total as f64) * 100.).clamp(0., 100.) as f32;
            let bar = Progress::new("download-bar")
                .accessibility_label(copy::DOWNLOADING)
                .value(pct)
                .child(
                    ProgressTrack::new()
                        .h(px(6.))
                        .w_full()
                        .max_w(px(360.))
                        .rounded_full()
                        .bg(palette.raised)
                        .overflow_hidden()
                        .child(
                            ProgressIndicator::new()
                                .h_full()
                                .w(relative(pct / 100.))
                                .bg(palette.ink),
                        ),
                );
            (bar, copy::progress(received, total))
        }
        None => {
            let bar = Progress::new("download-bar")
                .accessibility_label(copy::DOWNLOADING)
                .indeterminate(true)
                .child(
                    ProgressTrack::new()
                        .h(px(6.))
                        .w_full()
                        .max_w(px(360.))
                        .rounded_full()
                        .bg(palette.raised)
                        .overflow_hidden()
                        .child(
                            ProgressIndicator::new()
                                .h_full()
                                .w_full()
                                .bg(palette.ink.opacity(0.45)),
                        ),
                );
            (bar, copy::progress_unknown(received))
        }
    };
    div()
        .mt_3()
        .flex()
        .flex_col()
        .gap_1()
        .child(bar)
        .child(status("download-progress", text, cx))
}

fn release_button(url: Option<&str>, label: &'static str) -> Option<Button> {
    let url = url.filter(|url| is_web(url))?.to_owned();
    Some(
        Button::new("release")
            .outline()
            .label(label)
            .on_click(move |_, _, cx| cx.open_url(&url)),
    )
}

impl Updates {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            known: None,
            checking: false,
            starting: false,
            installing: false,
            wanted: None,
            saving: Task::ready(()),
            watching: Task::ready(()),
            failed: None,
            broken: false,
        }
    }

    /// O que voltou de uma escrita. Se ela falhou, fica o que já se sabia.
    fn settle(
        &mut self,
        answer: Result<api::Updates>,
        failed: &'static str,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(known) => {
                self.known = Some(known);
                self.watch(cx);
                cx.emit(Event::Checked);
            }
            Err(failure) => {
                self.failed = Some(failed);
                signed_out(&failure, cx);
            }
        }
        cx.notify();
    }

    /// Acompanha o download enquanto o servidor ainda baixa.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let downloading = self
            .known
            .as_ref()
            .is_some_and(|known| known.download.state == DownloadState::Downloading);
        if !downloading {
            self.watching = Task::ready(());
            return;
        }
        let client = self.client.clone();
        self.watching = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                let client = client.clone();
                let asking = cx.background_spawn(async move { client.updates() });
                let answer = asking.await;
                let more = this.update(cx, |this, cx| match answer {
                    Ok(known) => {
                        let more = known.download.state == DownloadState::Downloading;
                        this.known = Some(known);
                        cx.notify();
                        more
                    }
                    Err(failure) => {
                        signed_out(&failure, cx);
                        false
                    }
                });
                if !more.unwrap_or_default() {
                    return;
                }
            }
        });
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        (self.checking, self.failed) = (true, None);
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.check_updates() });
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.checking = false;
                this.settle(answer, copy::NOT_CHECKED, cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        if self.starting {
            return;
        }
        (self.starting, self.failed) = (true, None);
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.download_update() });
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.starting = false;
                this.settle(answer, copy::NOT_DOWNLOADED, cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        if self.installing {
            return;
        }
        (self.installing, self.failed) = (true, None);
        let client = self.client.clone();
        let applying = cx.background_spawn(async move { client.install_update() });
        cx.spawn(async move |this, cx| {
            let answer = applying.await;
            if let Err(failure) = answer {
                let refreshed = this
                    .read_with(cx, |this, _| this.client.clone())
                    .ok()
                    .map(|client| cx.background_spawn(async move { client.updates() }));
                let latest = match refreshed {
                    Some(task) => task.await.ok(),
                    None => None,
                };
                this.update(cx, |this, cx| {
                    this.installing = false;
                    this.failed = Some(copy::NOT_INSTALLED);
                    if let Some(known) = latest {
                        this.known = Some(known);
                        this.watch(cx);
                    }
                    signed_out(&failure, cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn set_daily(&mut self, on: bool, cx: &mut Context<Self>) {
        (self.wanted, self.failed) = (Some(on), None);
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        let client = self.client.clone();
        self.saving = cx.spawn(async move |this, cx| {
            before.await;
            let saving = cx.background_spawn(async move { client.set_update_check(on) });
            let answer = saving.await;
            this.update(cx, |this, cx| {
                if this.wanted == Some(on) {
                    this.wanted = None;
                }
                this.settle(answer, copy::NOT_SAVED, cx);
            })
            .ok();
        });
        cx.notify();
    }

    fn update_actions(&self, known: &api::Updates, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let url = known.latest_url.as_deref();
        if !known.can_install {
            return div()
                .mt_3()
                .text_color(palette.muted)
                .child(copy::BY_HAND)
                .children(
                    release_button(url, copy::RELEASE)
                        .map(|button| div().mt_3().flex().child(button)),
                );
        }
        let hint = known
            .install_hint
            .as_deref()
            .filter(|hint| !hint.is_empty())
            .map(|hint| status("install-hint", hint.to_owned(), cx));
        match known.download.state {
            DownloadState::Idle => div()
                .mt_3()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("download-update")
                                .primary()
                                .label(if self.starting {
                                    copy::DOWNLOADING
                                } else {
                                    copy::DOWNLOAD
                                })
                                .disabled(self.starting)
                                .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                        )
                        .children(release_button(url, copy::NOTES)),
                )
                .children(hint),
            DownloadState::Downloading => div()
                .child(download_progress(&known.download, cx))
                .children(
                    release_button(url, copy::NOTES)
                        .map(|button| div().mt_3().flex().child(button)),
                ),
            DownloadState::Ready => div()
                .mt_3()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("install-update")
                                .primary()
                                .label(if self.installing {
                                    copy::INSTALLING
                                } else {
                                    copy::INSTALL
                                })
                                .disabled(self.installing)
                                .on_click(cx.listener(|this, _, _, cx| this.install(cx))),
                        )
                        .children(release_button(url, copy::NOTES)),
                )
                .children(hint),
            DownloadState::Failed => div()
                .mt_3()
                .child(field_error(
                    "download-error",
                    copy::failed(known.download.reason),
                    cx,
                ))
                .child(
                    div()
                        .mt_3()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("download-update")
                                .outline()
                                .label(if self.starting {
                                    copy::DOWNLOADING
                                } else {
                                    copy::RETRY
                                })
                                .disabled(self.starting)
                                .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                        )
                        .children(release_button(url, copy::RELEASE)),
                ),
        }
    }

    fn newest(&self, known: &api::Updates, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let news = known.enabled && known.update_available;
        let when = known.checked_at.as_deref().map(since);
        let said = div()
            .text_size(px(14.))
            .child(
                div()
                    .id("verdict")
                    .role(Role::Status)
                    .aria_label(verdict(known))
                    .text_color(if news { palette.ink } else { palette.muted })
                    .child(verdict(known))
                    .test_support(),
            )
            .children(when.map(|when| status("checked", copy::checked(&when), cx)))
            .children(news.then(|| self.update_actions(known, cx)));
        let label = if self.checking {
            copy::CHECKING
        } else {
            copy::CHECK_NOW
        };
        let check = Button::new("check-updates")
            .outline()
            .label(label)
            .disabled(self.checking || !known.enabled)
            .on_click(cx.listener(|this, _, _, cx| this.check(cx)));
        row(said, check)
    }
}

impl EventEmitter<Event> for Updates {}

impl Panel for Updates {
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.broken, self.failed) = (false, None);
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.updates() });
        cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok(known) => {
                        this.known = Some(known);
                        this.watch(cx);
                    }
                    Err(failure) => {
                        this.broken = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl Render for Updates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Updates, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(known) = &self.known else {
            return page;
        };
        let daily = toggle(
            "daily-check",
            copy::DAILY,
            Some(copy::DAILY_BODY),
            self.wanted.unwrap_or(known.enabled),
            cx,
            cx.listener(|this, on: &bool, _, cx| this.set_daily(*on, cx)),
        );
        page.child(fact(copy::INSTALLED, known.current.clone(), None, true, cx))
            .child(divided(self.newest(known, cx), cx).py_4())
            .child(divided(daily, cx).py_4())
            .children(
                self.failed
                    .map(|failed| field_error("updates-error", failed, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{api, copy, verdict};
    use serde_json::json;

    #[test]
    fn claims_only_what_a_check_found_out() {
        let says = |enabled, latest: Option<&str>, checked: Option<&str>, news| {
            let known: api::Updates = serde_json::from_value(json!({
                "current": "0.3.0", "enabled": enabled, "latest": latest,
                "latestUrl": null, "checkedAt": checked, "updateAvailable": news,
                "canInstall": false, "installHint": null, "download": {
                    "state": "idle", "version": null, "received": null,
                    "total": null, "reason": null
                },
            }))
            .unwrap();
            verdict(&known)
        };
        let day = Some("2026-01-01T00:00:00.000Z");
        assert_eq!(says(true, None, None, false), copy::NEVER);
        assert_eq!(says(true, None, day, false), copy::UNANSWERED);
        assert_eq!(says(true, Some("v0.3.0"), day, false), copy::NEWEST);
        assert_eq!(says(false, None, day, false), copy::OFF);
        let news = says(true, Some("v9.0.0"), day, true);
        assert_eq!(news, "Watchpile v9.0.0 is available.");
    }
}
