//! Se saiu versão nova. Baixar e trocar o app por ela ainda se faz por fora.
use super::{
    Event, Panel, Section, divided, fact, header, row, signed_out, status, toggle, unreadable,
};
use crate::client::{Client, Result};
use crate::copy::settings::updates as copy;
use crate::copy::since;
use crate::theme::ActivePalette as _;
use crate::widgets::field_error;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use watchpile_server::api;

pub struct Updates {
    client: Client,
    known: Option<api::Updates>,
    checking: bool,
    /// O que se acabou de escolher, enquanto o servidor não respondeu.
    wanted: Option<bool>,
    /// Uma escrita espera a anterior: a última escolha é a que fica.
    saving: Task<()>,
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

impl Updates {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            known: None,
            checking: false,
            wanted: None,
            saving: Task::ready(()),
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
                cx.emit(Event::Checked);
            }
            Err(failure) => {
                self.failed = Some(failed);
                signed_out(&failure, cx);
            }
        }
        cx.notify();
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
            .children(news.then(|| {
                div()
                    .mt_3()
                    .text_color(palette.muted)
                    .child(copy::BY_HAND)
                    .children(known.latest_url.clone().map(|url| {
                        div().mt_3().flex().child(
                            Button::new("release")
                                .outline()
                                .label(copy::RELEASE)
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        )
                    }))
            }));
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
                    Ok(known) => this.known = Some(known),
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
                "canInstall": false, "installHint": null, "download": {},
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
