//! A biblioteca num arquivo que este mesmo servidor lê de volta.
use super::saving::{Saving, keep};
use super::{Event, Panel, Section, described, header, row, signed_out, status};
use crate::client::{Client, Filters};
use crate::copy::settings::export as copy;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use watchpile_server::api::Sort;

pub struct Export {
    client: Client,
    titles: Option<usize>,
    saving: Saving,
}

impl Export {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            titles: None,
            saving: Saving::Idle,
        }
    }

    /// Lê o arquivo do servidor, que é quem dá o nome, e pergunta onde guardar.
    fn save(&mut self, cx: &mut Context<Self>) {
        self.saving = Saving::Running;
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.export() });
        cx.spawn(async move |this, cx| {
            let saving = match asking.await {
                Ok(file) => keep(file, cx).await,
                Err(failure) => {
                    this.update(cx, |_, cx| signed_out(&failure, cx)).ok();
                    Saving::Failed(copy::NOT_READ)
                }
            };
            this.update(cx, |this, cx| {
                this.saving = saving;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl EventEmitter<Event> for Export {}

impl Panel for Export {
    fn load(&mut self, cx: &mut Context<Self>) {
        if !self.saving.is_running() {
            self.saving = Saving::Idle;
        }
        let client = self.client.clone();
        let asking = cx
            .background_spawn(async move { client.entries(&Filters::default(), Sort::default()) });
        cx.spawn(async move |this, cx| {
            let entries = asking.await;
            this.update(cx, |this, cx| {
                match entries {
                    Ok(entries) => this.titles = Some(entries.len()),
                    Err(failure) => signed_out(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Export {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let about = described(copy::CSV, copy::CSV_BODY, cx)
            .children(
                self.titles
                    .map(|titles| status("in-library", copy::in_library(titles), cx)),
            )
            .children(self.saving.told("exported", "not-exported", cx));
        let save = Button::new("export")
            .outline()
            .label(copy::SAVE)
            .disabled(self.saving.is_running())
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        div()
            .child(header(Section::Export, copy::BODY, cx))
            .child(row(about, save))
    }
}
