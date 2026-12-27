use crate::{app::Watchpile, backend::Backend, client::Client, theme};
// O `*` do kit traz um `test` que esconderia este.
use core::prelude::v1::test;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};

/// Pasta que some no fim do teste.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("watchpile-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn start(dir: &Path) -> Backend {
    let database = dir.join("watchpile.db");
    Backend::start_with(|name| match name {
        "WATCHPILE_DB_PATH" => database.to_str().map(str::to_owned),
        "LOG_LEVEL" => Some("silent".to_owned()),
        _ => None,
    })
    .unwrap()
}

fn open(backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let client = Client::new(&backend.origin(), &backend.data_dir);
    let window = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let view = cx.new(|cx| Watchpile::new(client, window, cx));
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    window.into()
}

fn update(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    act: impl FnOnce(&mut Window, &mut App),
) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        act(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn fill(username: &str, password: &str, window: &mut Window, cx: &mut App) {
    for (id, text) in [("username", username), ("password", password)] {
        window.click(id, cx);
        window.press("secondary-a", cx);
        window.input(text, cx);
    }
}

#[gpui_kit::test]
fn keeps_the_first_account_signed_in_until_it_logs_out(cx: &mut TestAppContext) {
    let dir = TempDir::new("account");
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
    });

    let backend = start(&dir.0);
    let window = open(&backend, cx);
    update(window, cx, |window, cx| {
        assert!(window.try_find("nav-library").is_none());
        // Curta demais para ser aceita: em vez de enviar, volta para o campo.
        fill("ana", "curta", window, cx);
        window.click("username", cx);
        window.press("enter", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("password").focused(), Some(true));
        assert!(window.try_find("error").is_none());
        fill("ana", "senha-inventada", window, cx);
        window.press("enter", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find("nav-library").visible());
    });
    backend.close().unwrap();

    // Fechar e abrir o app não pede a senha de novo.
    let backend = start(&dir.0);
    let window = open(&backend, cx);
    update(window, cx, |window, cx| {
        assert!(window.find("nav-library").visible());
        window.click("account", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    assert!(!dir.0.join("session").exists());
    update(window, cx, |window, cx| {
        assert!(window.try_find("nav-library").is_none());
        fill("ana", "senha-errada", window, cx);
        window.press("enter", cx);
    });
    update(window, cx, |window, cx| {
        let error = window.find("error");
        assert_eq!(error.label(), Some(crate::copy::login::INVALID));
        fill("ana", "senha-inventada", window, cx);
        window.press("enter", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find("nav-library").visible());
    });
    backend.close().unwrap();
}

#[test]
fn says_why_the_server_did_not_start() {
    let dir = TempDir::new("broken");
    let database = dir.0.join("watchpile.db");
    std::fs::write(&database, "not a database at all, just some text").unwrap();
    let error = Backend::start_with(|name| {
        (name == "WATCHPILE_DB_PATH").then(|| database.to_str().unwrap().to_owned())
    })
    .err()
    .unwrap();
    assert!(format!("{error:#}").contains("database"), "{error:#}");
}

#[cfg(unix)]
#[gpui_kit::test]
fn nobody_else_reads_the_session(_: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = TempDir::new("session");
    let backend = start(&dir.0);
    let client = Client::new(&backend.origin(), &backend.data_dir);
    client
        .create_admin(&watchpile_server::api::Credentials {
            username: "ana".into(),
            password: "senha-inventada".into(),
        })
        .ok()
        .unwrap();
    let mode = std::fs::metadata(dir.0.join("session"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    backend.close().unwrap();
}
