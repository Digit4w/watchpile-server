//! O Watchpile para desktop: a janela e o servidor num programa só. Como ele
//! cresce, e o que falta, estão no `README.md` ao lado.

// Sem o console preto atrás da janela no Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod assets;
mod backend;
mod client;
mod copy;
mod home;
mod installer;
mod library;
mod login;
mod notifications;
mod page_rows;
mod piles;
mod prefs;
mod search;
mod settings;
mod setup;
mod shell;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use app::{Broken, Watchpile};
use backend::Backend;
use client::Client;
use copy::app as text;
use gpui_kit::component::input;
use gpui_kit::*;

actions!(watchpile, [Quit]);

fn main() {
    let (close, asked) = tokio::sync::mpsc::unbounded_channel();
    let backend = Backend::start(installer::for_this_system(close));
    let client = match &backend {
        Ok(backend) => Ok(Client::new(&backend.origin(), &backend.data_dir)),
        Err(error) => Err(format!("{error:#}")),
    };

    let application = gpui_kit::application().with_assets(assets::Assets);
    // No macOS o app continua aberto sem janela, e o ícone do Dock traz outra.
    application.on_reopen({
        let client = client.clone();
        move |cx| {
            if cx.windows().is_empty() {
                open_window(client.clone(), cx);
            }
        }
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        menus(cx);
        installer::close_when_asked(asked, cx);
        cx.on_window_closed(|cx, _| {
            if cfg!(not(target_os = "macos")) && cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let mut backend = backend.ok();
        cx.on_app_quit(move |_| {
            if let Some(Err(error)) = backend.take().map(Backend::close) {
                eprintln!("the database did not close: {error:#}");
            }
            async {}
        })
        .detach();
        open_window(client, cx);
    });
}

fn open_window(client: std::result::Result<Client, String>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(800.)), cx)),
        window_min_size: Some(size(px(800.), px(560.))),
        titlebar: Some(TitlebarOptions {
            title: Some(text::NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    match client {
        Ok(client) => gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Watchpile::new(client, window, cx))
        })
        .detach_and_log_err(cx),
        Err(reason) => gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Broken(reason)))
            .detach_and_log_err(cx),
    }
}

/// Só o macOS tem barra de menus fora da janela, e é dela que saem as teclas.
fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    if cfg!(not(target_os = "macos")) {
        return;
    }
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([
        Menu::new(text::NAME).items([MenuItem::action(text::QUIT, Quit)]),
        Menu::new(text::EDIT).items([
            MenuItem::os_action(text::UNDO, input::Undo, OsAction::Undo),
            MenuItem::os_action(text::REDO, input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(text::CUT, input::Cut, OsAction::Cut),
            MenuItem::os_action(text::COPY, input::Copy, OsAction::Copy),
            MenuItem::os_action(text::PASTE, input::Paste, OsAction::Paste),
            MenuItem::os_action(text::SELECT_ALL, input::SelectAll, OsAction::SelectAll),
        ]),
    ]);
}
