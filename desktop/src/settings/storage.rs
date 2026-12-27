//! O que o servidor guardou porque pode buscar de novo. São dois caches, e nenhum deles
//! faz falta: por isso esvaziar não pergunta nada.
use super::{
    Event, Panel, Section, described, divided, header, row, signed_out, status, unreadable,
};
use crate::client::{Cache, Client};
use crate::copy::settings::storage as copy;
use crate::widgets::{field_error, fine_print};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api;

pub struct Storage {
    client: Client,
    usage: Option<api::Storage>,
    clearing: Option<Cache>,
    /// O último que se esvaziou, e quanto saiu.
    cleared: Option<(Cache, i64)>,
    failed: bool,
    broken: bool,
}

impl Storage {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            usage: None,
            clearing: None,
            cleared: None,
            failed: false,
            broken: false,
        }
    }

    fn measure(&self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.storage() });
        cx.spawn(async move |this, cx| {
            let usage = asking.await;
            this.update(cx, |this, cx| {
                match usage {
                    Ok(usage) => this.usage = Some(usage),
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
    }

    fn clear(&mut self, cache: Cache, cx: &mut Context<Self>) {
        self.clearing = Some(cache);
        (self.cleared, self.failed) = (None, false);
        let client = self.client.clone();
        let clearing = cx.background_spawn(async move { client.clear_cache(cache) });
        cx.spawn(async move |this, cx| {
            let freed = clearing.await;
            this.update(cx, |this, cx| {
                this.clearing = None;
                match freed {
                    Ok(bytes) => this.cleared = Some((cache, bytes)),
                    Err(failure) => {
                        this.failed = true;
                        signed_out(&failure, cx);
                    }
                }
                this.measure(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn cache(&self, cache: Cache, usage: &api::Storage, cx: &mut Context<Self>) -> Div {
        let (id, button, freed) = match cache {
            Cache::Answers => ("answers", "clear-answers", "answers-freed"),
            Cache::Art => ("art", "clear-art", "art-freed"),
        };
        let (empty, held) = match cache {
            Cache::Answers => {
                let usage = &usage.provider_cache;
                (
                    usage.responses == 0,
                    copy::answers(usage.responses, usage.bytes),
                )
            }
            Cache::Art => {
                let usage = &usage.art_cache;
                (
                    usage.files == 0,
                    copy::art(usage.files, usage.bytes, usage.limit_bytes),
                )
            }
        };
        let (title, body) = copy::cache(cache);
        let about = described(title, body, cx)
            .child(status(id, held, cx))
            .children(
                self.cleared
                    .filter(|(cleared, _)| *cleared == cache)
                    .map(|(_, bytes)| status(freed, copy::freed(bytes), cx)),
            );
        let label = if self.clearing == Some(cache) {
            copy::CLEARING
        } else {
            copy::CLEAR
        };
        let clear = Button::new(button)
            .outline()
            .label(label)
            .disabled(empty || self.clearing.is_some())
            .on_click(cx.listener(move |this, _, _, cx| this.clear(cache, cx)));
        row(about, clear)
    }
}

impl EventEmitter<Event> for Storage {}

impl Panel for Storage {
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.cleared, self.failed, self.broken) = (None, false, false);
        self.measure(cx);
        cx.notify();
    }
}

impl Render for Storage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Storage, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(usage) = &self.usage else {
            return page;
        };
        page.child(self.cache(Cache::Answers, usage, cx).pb_4())
            .child(divided(self.cache(Cache::Art, usage, cx), cx).py_4())
            .child(fine_print(copy::KEPT, cx))
            .when(self.failed, |this| {
                this.child(
                    div()
                        .mt_2()
                        .child(field_error("not-cleared", copy::FAILED, cx)),
                )
            })
    }
}
