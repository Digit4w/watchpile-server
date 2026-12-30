//! Trocar este app pela versão nova que o servidor baixou. Cada sistema termina de um
//! jeito, e em todos o app fecha: ele não pode estar aberto enquanto é trocado.
use anyhow::{Context as _, Result, bail};
use gpui_kit::App;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use watchpile_server::api::Installer;

/// Fechar o app, e abrir este arquivo no lugar dele quando há um.
pub struct Close(Option<PathBuf>);

/// Vazio quando não há o que trocar, que é o app rodando direto do código no Linux.
pub fn for_this_system(close: UnboundedSender<Close>) -> Option<Installer> {
    if cfg!(windows) {
        return Some(Installer::new(
            "Watchpile will close, install the new version and open again.",
            move |file| {
                // Sem perguntas (`/P`), e abrindo o app no fim (`/R`). A pasta em que o
                // instalador roda não pode ser a que ele vai trocar.
                Command::new(file)
                    .args(["/P", "/R"])
                    .current_dir(file.parent().context("the installer has no folder")?)
                    .spawn()?;
                Ok(close.send(Close(None))?)
            },
        ));
    }
    if cfg!(target_os = "macos") {
        return Some(Installer::new(
            "The disk image will open and Watchpile will close. Drag the new one to Applications to finish.",
            move |file| {
                if !Command::new("open").arg(file).status()?.success() {
                    bail!("the disk image did not open");
                }
                Ok(close.send(Close(None))?)
            },
        ));
    }
    // Quem abre um AppImage diz ao app onde ele está.
    let app = PathBuf::from(std::env::var_os("APPIMAGE")?);
    Some(Installer::new(
        "Watchpile will close and open again in the new version.",
        move |file| {
            replace(&app, file)?;
            Ok(close.send(Close(Some(app.clone())))?)
        },
    ))
}

/// Põe o arquivo novo no lugar do app. Não se escreve por cima de um programa aberto,
/// e um renomear não pega na metade.
fn replace(app: &Path, new: &Path) -> Result<()> {
    let mut name = app.file_name().context("no app to replace")?.to_owned();
    name.push(".new");
    let beside = app.with_file_name(name);
    let put = || -> std::io::Result<()> {
        std::fs::copy(new, &beside)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&beside, app)
    };
    put()
        .inspect_err(|_| {
            std::fs::remove_file(&beside).ok();
        })
        .with_context(|| format!("cannot replace {}", app.display()))
}

/// Fecha o app quando o servidor de dentro dele pede.
pub fn close_when_asked(mut asked: UnboundedReceiver<Close>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let Some(Close(then)) = asked.recv().await else {
            return;
        };
        // A resposta de quem pediu sai deste mesmo processo.
        let answered = cx.background_executor().timer(Duration::from_millis(500));
        answered.await;
        cx.update(|cx| match then {
            Some(app) => {
                cx.set_restart_path(app);
                cx.restart();
            }
            None => cx.quit(),
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::replace;

    #[test]
    fn the_new_app_takes_the_place_of_the_old_one() {
        let dir = std::env::temp_dir().join(format!("watchpile-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (app, new) = (dir.join("Watchpile.AppImage"), dir.join("downloaded"));
        std::fs::write(&app, "old").unwrap();
        // Sem o que copiar, fica o que havia.
        assert!(replace(&app, &new).is_err());
        assert_eq!(std::fs::read(&app).unwrap(), b"old");
        std::fs::write(&new, "new").unwrap();
        replace(&app, &new).unwrap();
        assert_eq!(std::fs::read(&app).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = app.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
