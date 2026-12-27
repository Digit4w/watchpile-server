//! A biblioteca num arquivo que este mesmo servidor lê de volta.
use super::{Event, Panel, Section, described, header, row, signed_out, status};
use crate::client::{Client, Filters};
use crate::copy::settings::export as copy;
use crate::widgets::field_error;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::path::PathBuf;
use watchpile_server::api::Sort;

enum Saving {
    Idle,
    Running,
    /// Onde o arquivo ficou.
    Done(PathBuf),
    Failed(&'static str),
}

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
                Ok((name, content)) => {
                    let folder = dirs::download_dir()
                        .or_else(dirs::home_dir)
                        .unwrap_or_default();
                    let choosing = cx.update(|cx| cx.prompt_for_new_path(&folder, Some(&name)));
                    match choosing.await {
                        Ok(Ok(Some(path))) => {
                            let to = path.clone();
                            let writing =
                                cx.background_spawn(async move { std::fs::write(to, content) });
                            match writing.await {
                                Ok(()) => Saving::Done(path),
                                Err(_) => Saving::Failed(copy::NOT_WRITTEN),
                            }
                        }
                        Ok(Err(_)) => Saving::Failed(copy::NO_PICKER),
                        // Desistiu de escolher.
                        Ok(Ok(None)) | Err(_) => Saving::Idle,
                    }
                }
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
        if !matches!(self.saving, Saving::Running) {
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
            .children(match &self.saving {
                Saving::Done(path) => Some(
                    status("exported", copy::saved(&path.display().to_string()), cx)
                        .into_any_element(),
                ),
                Saving::Failed(why) => Some(
                    div()
                        .mt_2()
                        .child(field_error("not-exported", *why, cx))
                        .into_any_element(),
                ),
                Saving::Idle | Saving::Running => None,
            });
        let save = Button::new("export")
            .outline()
            .label(copy::SAVE)
            .disabled(matches!(self.saving, Saving::Running))
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        div()
            .child(header(Section::Export, copy::BODY, cx))
            .child(row(about, save))
    }
}
