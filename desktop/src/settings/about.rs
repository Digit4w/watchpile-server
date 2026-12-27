//! De quem hospeda para quem hospeda: a versão, a licença e onde o dado mora.
use super::{Event, Panel, Section, fact, header, signed_out};
use crate::client::Client;
use crate::copy::settings::about as copy;
use gpui_kit::*;

pub struct About {
    client: Client,
    version: Option<String>,
}

impl About {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            version: None,
        }
    }
}

impl EventEmitter<Event> for About {}

impl Panel for About {
    fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.version() });
        cx.spawn(async move |this, cx| {
            let version = asking.await;
            this.update(cx, |this, cx| {
                match version {
                    Ok(version) => this.version = Some(version),
                    Err(failure) => signed_out(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for About {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let version = self.version.clone().unwrap_or(copy::WAITING.to_owned());
        div()
            .child(header(Section::About, copy::BODY, cx))
            .child(fact(
                copy::VERSION,
                version,
                Some(copy::VERSION_BODY),
                true,
                cx,
            ))
            .child(fact(
                copy::LICENSE,
                "AGPL-3.0",
                Some(copy::LICENSE_BODY),
                false,
                cx,
            ))
            .child(fact(copy::DATA, "SQLite", Some(copy::DATA_BODY), false, cx))
    }
}
