//! Guardar num lugar que a pessoa escolhe o que o servidor deu para baixar.
use super::status;
use crate::client::Download;
use crate::copy::settings::saving as copy;
use crate::widgets::field_error;
use gpui_kit::*;
use std::path::PathBuf;

#[derive(Default)]
pub enum Saving {
    #[default]
    Idle,
    Running,
    /// Onde o arquivo ficou.
    Done(PathBuf),
    Failed(&'static str),
}

impl Saving {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    /// Como terminou, embaixo do que a linha diz.
    pub fn told(&self, done: &'static str, failed: &'static str, cx: &App) -> Option<AnyElement> {
        match self {
            Self::Done(path) => {
                let text = copy::saved(&path.display().to_string());
                Some(status(done, text, cx).into_any_element())
            }
            Self::Failed(why) => Some(
                div()
                    .mt_2()
                    .child(field_error(failed, *why, cx))
                    .into_any_element(),
            ),
            Self::Idle | Self::Running => None,
        }
    }
}

/// O nome é o que o servidor deu, e a pessoa pode trocar.
pub async fn keep((name, content): Download, cx: &mut AsyncApp) -> Saving {
    let folder = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default();
    let choosing = cx.update(|cx| cx.prompt_for_new_path(&folder, Some(&name)));
    match choosing.await {
        Ok(Ok(Some(path))) => {
            let to = path.clone();
            let writing = cx.background_spawn(async move { std::fs::write(to, content) });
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
