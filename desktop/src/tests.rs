use crate::{app::Watchpile, backend::Backend, client::Client, client::Filters, theme};
// O `*` do kit traz um `test` que esconderia este.
use core::prelude::v1::test;
use gpui_kit::base::Root;
use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
use gpui_kit::*;
use serde_json::json;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use watchpile_server::api::{Credentials, Kind, PileSort, Sort, Status};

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
    let backend = Backend::start_with(|name| match name {
        "WATCHPILE_DB_PATH" => database.to_str().map(str::to_owned),
        "LOG_LEVEL" => Some("silent".to_owned()),
        _ => None,
    })
    .unwrap();
    // Ler o sino pergunta por versão nova na internet.
    rusqlite::Connection::open(database)
        .unwrap()
        .execute("UPDATE settings SET update_check_enabled = 0", [])
        .unwrap();
    backend
}

/// A biblioteca, que é onde a maioria dos testes trabalha. Com sessão, o app abre na
/// Home.
fn open(backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    open_at(size(px(1280.), px(800.)), backend, cx)
}

fn open_at(at: Size<Pixels>, backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open_app(at, backend, cx);
    update(window, cx, |window, cx| window.click("nav-library", cx));
    window
}

fn open_app(at: Size<Pixels>, backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let client = Client::new(&backend.origin(), &backend.data_dir);
    let window = cx.open_window(at, |window, cx| {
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

/// Uma instalação com conta criada, dentro da qual o app já abre.
fn signed_in(dir: &TempDir, cx: &mut TestAppContext) -> (Backend, Client) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
    });
    let backend = start(&dir.0);
    let client = Client::new(&backend.origin(), &backend.data_dir);
    client
        .create_admin(&Credentials {
            username: "ana".into(),
            password: "senha-inventada".into(),
        })
        .unwrap();
    let types = client.media_types().unwrap();
    let keep: Vec<_> = types.into_iter().map(|info| info.slug).collect();
    client.configure("en", &keep).unwrap();
    (backend, client)
}

fn add(client: &Client, media_type: &str, title: &str, total: Option<i64>) -> usize {
    let entry = json!({ "mediaType": media_type, "title": title, "total": total });
    client.add_entry(entry).unwrap().id as usize
}

fn count(window: &Window) -> String {
    window.find("count").label().unwrap_or_default().to_owned()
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
    let window = open_app(size(px(1280.), px(800.)), &backend, cx);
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
    // Fechar no meio não pula o que falta da instalação.
    let window = open_app(size(px(1280.), px(800.)), &backend, cx);
    let types = {
        let client = Client::new(&backend.origin(), &backend.data_dir);
        move || client.media_types().unwrap()
    };
    let all = types().len();
    for index in 0..all {
        update(window, cx, |window, cx| {
            assert!(window.try_find("needs-one").is_none());
            window.click(("keep", index), cx);
        });
    }
    update(window, cx, |window, cx| {
        assert!(window.try_find("needs-one").is_some());
        window.click("finish-setup", cx);
        window.click(("keep", 1usize), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("nav-library").is_none());
        window.click("pt-BR", cx);
        window.click("finish-setup", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find("nav-library").visible());
    });
    let kept = types();
    assert_eq!((all, kept.len()), (6, 1));
    // Sem língua pedida, os nomes vêm na da instalação.
    assert_eq!(kept[0].resolved.name, kept[0].names["pt-BR"].name);
    assert_ne!(kept[0].names["pt-BR"].name, kept[0].names["en"].name);
    backend.close().unwrap();

    // Fechar e abrir o app não pede a senha de novo.
    let backend = start(&dir.0);
    let window = open_app(size(px(1280.), px(800.)), &backend, cx);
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
fn nobody_else_reads_the_session(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = TempDir::new("session");
    let (backend, _) = signed_in(&dir, cx);
    let mode = std::fs::metadata(dir.0.join("session"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn narrows_the_library_and_undoes_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("filters");
    let (backend, client) = signed_in(&dir, cx);
    let frieren = add(&client, "anime", "Frieren", Some(28));
    let berserk = add(&client, "manga", "Berserk", None);
    let window = open(&backend, cx);

    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 titles");
        window.click("chip-manga", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 of 2 titles");
        assert!(window.try_find(("entry", frieren)).is_none());
        assert!(window.find(("entry", berserk)).visible());
        window.click("library-menu", cx);
    });
    // O status se escolhe numa lista que abre no lugar da raiz do menu.
    update(window, cx, |window, cx| window.click("axis-status", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("axis-status").is_none());
        window.click("Completed", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "0 of 2 titles");
        window.click("chip-status", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 of 2 titles");
        window.click("search", cx);
        window.input("nada disso", cx);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "0 of 2 titles");
        window.click("clear-filters", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(count(window), "2 titles");
        assert!(window.find(("entry", frieren)).visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn moves_an_entry_without_reordering_the_list(cx: &mut TestAppContext) {
    let dir = TempDir::new("progress");
    let (backend, client) = signed_in(&dir, cx);
    let short = add(&client, "anime", "Curta", Some(2));
    let movie = add(&client, "movie", "Filme", None);
    let window = open(&backend, cx);

    let mut before = None;
    update(window, cx, |window, cx| {
        before = Some(window.find(("entry", short)).bounds());
        // Filme não tem o que contar, então no lugar do contador está o status.
        assert!(window.try_find(("more", movie)).is_none());
        window.click(("more", short), cx);
    });
    update(window, cx, |window, cx| window.click(("more", short), cx));
    // No total, o `+` não faz mais nada.
    update(window, cx, |window, cx| window.click(("more", short), cx));
    update(window, cx, |window, cx| {
        assert_eq!(Some(window.find(("entry", short)).bounds()), before);
        window.click(("status", movie), cx);
    });
    update(window, cx, |window, cx| window.click("Dropped", cx));
    let entries = client.entries(&Filters::default(), Sort::Title).unwrap();
    assert_eq!(entries[0].progress, 2);
    assert_eq!(entries[1].status, Status::Dropped);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn adds_a_title_and_fixes_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("form");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let window = open(&backend, cx);
    let entries = || client.entries(&Filters::default(), Sort::Title).unwrap();

    update(window, cx, |window, cx| window.click("add-first", cx));
    update(window, cx, |window, cx| {
        // O campo do título já espera a digitação, e vazio não se envia.
        assert_eq!(window.find("entry-title").focused(), Some(true));
        window.press("enter", cx);
    });
    assert!(entries().is_empty());
    update(window, cx, |window, cx| {
        window.input("Berserk", cx);
        window.click("pick-manga", cx);
        window.click(("pick-status", Status::Planned as usize), cx);
        window.click("entry-total", cx);
        // Letra não entra num total.
        window.input("4x2", cx);
    });
    update(window, cx, |window, cx| window.click("save-entry", cx));
    let added = entries().remove(0);
    assert_eq!((added.title.as_str(), added.total), ("Berserk", Some(42)));
    assert_eq!(added.media_type, "manga");
    assert_eq!(added.status, Status::Planned);
    let id = added.id as usize;
    update(window, cx, |window, cx| {
        assert!(window.try_find("entry-title").is_none());
        assert_eq!(count(window), "1 title");
        window.click(("actions", id), cx);
    });

    update(window, cx, |window, cx| window.click("edit", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("edit").is_none());
        assert_eq!(window.find("entry-title").focused(), Some(true));
        // Nada mudou, então não há o que salvar.
        window.click("save-entry", cx);
    });
    update(window, cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("Berserk Deluxe", cx);
        // Filme não conta partes, e o campo do total some.
        window.click("pick-movie", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("entry-total").is_none());
        window.click("entry-title", cx);
        window.press("enter", cx);
    });
    let edited = entries().remove(0);
    assert_eq!(edited.title, "Berserk Deluxe");
    assert_eq!(
        (edited.media_type.as_str(), edited.total),
        ("movie", Some(1))
    );
    assert_eq!(edited.status, Status::Planned);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn a_linked_title_keeps_its_type(cx: &mut TestAppContext) {
    let dir = TempDir::new("linked");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let entry = client
        .add_entry(json!({
            "mediaType": "manga",
            "title": "Berserk",
            "source": { "provider": "kitsu", "externalId": "1" },
        }))
        .unwrap();
    let window = open(&backend, cx);
    update(window, cx, |window, cx| {
        window.click(("actions", entry.id as usize), cx);
    });
    update(window, cx, |window, cx| window.click("edit", cx));
    update(window, cx, |window, _| {
        assert!(window.find("pick-manga").visible());
        assert!(window.try_find("pick-anime").is_none());
        assert!(
            window
                .find("type-locked")
                .label()
                .unwrap()
                .contains("Kitsu")
        );
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn sets_the_exact_progress_from_the_card(cx: &mut TestAppContext) {
    let dir = TempDir::new("exact");
    let (backend, client) = signed_in(&dir, cx);
    let entry = add(&client, "anime", "Frieren", Some(28));
    let window = open(&backend, cx);
    let progress = || client.entries(&Filters::default(), Sort::Title).unwrap()[0].progress;

    update(window, cx, |window, cx| {
        window.click(("tracking", entry), cx)
    });
    update(window, cx, |window, cx| {
        window.click("target", cx);
        window.press("secondary-a", cx);
        window.input("40", cx);
        window.press("enter", cx);
    });
    // Passa do total, então nada foi gravado.
    assert_eq!(progress(), 0);
    update(window, cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("12", cx);
    });
    update(window, cx, |window, cx| window.click("save-target", cx));
    assert_eq!(progress(), 12);
    update(window, cx, |window, cx| {
        window.click(("set-status", Status::Completed as usize), cx);
    });
    let entries = client.entries(&Filters::default(), Sort::Title).unwrap();
    assert_eq!(entries[0].status, Status::Completed);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn removes_an_entry_only_after_confirming(cx: &mut TestAppContext) {
    let dir = TempDir::new("remove");
    let (backend, client) = signed_in(&dir, cx);
    let gone = add(&client, "anime", "Frieren", Some(28));
    let kept = add(&client, "manga", "Berserk", None);
    let window = open(&backend, cx);

    update(window, cx, |window, cx| window.click(("actions", gone), cx));
    // Sem provedor não há o que reler, e o clique não faz nada.
    update(window, cx, |window, cx| window.click("refresh", cx));
    update(window, cx, |window, cx| window.click("remove", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("remove").is_none());
        window.click("cancel", cx);
    });
    assert_eq!(
        client
            .entries(&Filters::default(), Sort::Title)
            .unwrap()
            .len(),
        2
    );
    update(window, cx, |window, cx| window.click("remove", cx));
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    update(window, cx, |window, _| {
        assert_eq!(count(window), "1 title");
        assert!(window.try_find(("entry", gone)).is_none());
        assert!(window.find(("entry", kept)).visible());
        assert!(window.try_find("confirm-remove").is_none());
    });
    let entries = client.entries(&Filters::default(), Sort::Title).unwrap();
    assert_eq!(entries.len(), 1);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn remembers_how_the_library_is_shown(cx: &mut TestAppContext) {
    let dir = TempDir::new("view");
    let (backend, client) = signed_in(&dir, cx);
    // Uma obra só: a primeira linha é a lista inteira.
    let entry = add(&client, "anime", "Frieren", Some(28));
    let window = open(&backend, cx);
    update(window, cx, |window, cx| {
        assert_eq!(window.find(("entry", entry)).bounds().size.height, px(200.));
        window.click("library-menu", cx);
    });
    update(window, cx, |window, cx| window.click("Compact list", cx));
    update(window, cx, |window, _| {
        assert_eq!(window.find(("entry", entry)).bounds().size.height, px(36.));
    });
    let window = open(&backend, cx);
    update(window, cx, |window, _| {
        assert_eq!(window.find(("entry", entry)).bounds().size.height, px(36.));
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn asks_to_sign_in_again_when_the_session_is_gone(cx: &mut TestAppContext) {
    let dir = TempDir::new("expired");
    let (backend, client) = signed_in(&dir, cx);
    let window = open(&backend, cx);
    client.log_out().unwrap();
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "0 titles");
        window.click("chip-anime", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find("username").visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn puts_a_title_in_piles_from_the_menu(cx: &mut TestAppContext) {
    let dir = TempDir::new("piles");
    let (backend, client) = signed_in(&dir, cx);
    let entry = add(&client, "anime", "Frieren", Some(28));
    let [first, second] = ["Conforto", "Longas"].map(|name| client.create_pile(name).unwrap().id);
    client.set_in_pile(entry as i64, first, true).unwrap();
    let window = open(&backend, cx);
    let inside = || {
        let piles = client.piles_of(entry as i64).unwrap();
        piles.into_iter().map(|pile| pile.name).collect::<Vec<_>>()
    };

    update(window, cx, |window, cx| {
        window.click(("actions", entry), cx)
    });
    update(window, cx, |window, cx| window.click("add-to-pile", cx));
    let mut before = None;
    update(window, cx, |window, cx| {
        before = Some(window.find(("pile", second as usize)).bounds());
        window.click(("pile", second as usize), cx);
    });
    assert_eq!(inside(), ["Conforto", "Longas"]);
    update(window, cx, |window, cx| {
        // A linha fica onde estava, para o mouse não acertar a vizinha.
        assert_eq!(
            Some(window.find(("pile", second as usize)).bounds()),
            before
        );
        window.click(("pile", first as usize), cx);
    });
    assert_eq!(inside(), ["Longas"]);

    update(window, cx, |window, cx| window.click("new-pile", cx));
    update(window, cx, |window, cx| {
        assert_eq!(window.find("pile-name").focused(), Some(true));
        window.input("Para o inverno", cx);
    });
    update(window, cx, |window, cx| window.press("enter", cx));
    assert_eq!(inside(), ["Longas", "Para o inverno"]);
    update(window, cx, |window, cx| {
        assert!(window.try_find("pile-name").is_none());
        window.click("menu-back", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find("add-to-pile").visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn creates_finds_and_deletes_piles(cx: &mut TestAppContext) {
    let dir = TempDir::new("pile-list");
    let (backend, client) = signed_in(&dir, cx);
    let entry = add(&client, "anime", "Frieren", Some(28));
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "0 piles");
        window.click("first-pile", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("pile-name").focused(), Some(true));
        window.input("Conforto", cx);
    });
    update(window, cx, |window, cx| window.press("enter", cx));
    let first = client.piles().unwrap()[0].id as usize;
    client
        .set_in_pile(entry as i64, first as i64, true)
        .unwrap();
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 pile");
        assert!(window.try_find("pile-name").is_none());
        window.click("new-pile", cx);
    });
    // O nome da outra não ficou no campo.
    update(window, cx, |window, cx| window.input("Longas", cx));
    update(window, cx, |window, cx| window.click("create-pile", cx));
    let piles = client.piles().unwrap();
    let second = piles.iter().find(|pile| pile.name == "Longas");
    let second = second.unwrap().id as usize;

    // A ordem e o modo se escolhem no mesmo menu, e o modo não mexe no da biblioteca.
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 piles");
        window.click("piles-menu", cx);
    });
    update(window, cx, |window, cx| window.click("Most titles", cx));
    update(window, cx, |window, cx| {
        let left = |id: usize| window.find(("pile", id)).bounds().left();
        assert!(left(first) < left(second));
        window.click("piles-menu", cx);
    });
    update(window, cx, |window, cx| window.click("Compact list", cx));
    update(window, cx, |window, cx| {
        let row = window.find(("pile", first)).bounds();
        assert_eq!(row.size.height, px(36.));
        window.click("nav-library", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find(("entry", entry)).bounds().size.height, px(200.));
        window.click("nav-piles", cx);
    });

    update(window, cx, |window, cx| {
        window.click("search", cx);
        window.input("longas", cx);
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 of 2 piles");
        assert!(window.try_find(("pile", first)).is_none());
        window.click(("actions", second), cx);
    });
    update(window, cx, |window, cx| window.click("delete-pile", cx));
    assert_eq!(client.piles().unwrap().len(), 2);
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "0 of 1 pile");
        window.click("clear-search", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(count(window), "1 pile");
        assert!(window.find(("pile", first)).visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn edits_a_pile_and_frames_its_cover(cx: &mut TestAppContext) {
    let dir = TempDir::new("pile-edit");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let [first, second] =
        ["Conforto", "Longas"].map(|name| client.create_pile(name).unwrap().id as usize);
    let stored = |id: usize| {
        let mut piles = client.pile_tiles("", PileSort::Added).unwrap().into_iter();
        piles.find(|pile| pile.pile.id == id as i64).unwrap().pile
    };
    // Vermelho em cima, azul embaixo.
    let picture = dir.0.join("capa.png");
    image::RgbImage::from_fn(50, 100, |_, y| {
        image::Rgb(if y < 50 { [255, 0, 0] } else { [0, 0, 255] })
    })
    .save(&picture)
    .unwrap();
    let [text, heavy] = ["nota.png", "pesada.png"].map(|name| dir.0.join(name));
    std::fs::write(&text, "não é imagem").unwrap();
    std::fs::write(&heavy, vec![0; 2 * 1024 * 1024 + 1]).unwrap();

    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| window.click("piles-menu", cx));
    update(window, cx, |window, cx| window.click("Name A–Z", cx));
    update(window, cx, |window, cx| {
        window.click(("actions", first), cx);
    });
    update(window, cx, |window, cx| window.click("edit-pile", cx));
    update(window, cx, |window, cx| {
        assert_eq!(window.find("edit-pile-name").focused(), Some(true));
        assert!(window.try_find("remove-cover").is_none());
        window.press("secondary-a", cx);
        window.input("Zebra", cx);
        window.click("remove-completed", cx);
    });

    let pick = |file: &Path, cx: &mut TestAppContext| {
        update(window, cx, |window, cx| window.click("pick-cover", cx));
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.multiple);
            Some(vec![file.to_owned()])
        });
        cx.run_until_parked();
    };
    let error = |cx: &mut TestAppContext| {
        let mut found = None;
        update(window, cx, |window, _| {
            found = window
                .try_find("cover-error")
                .and_then(|error| error.label().map(str::to_owned));
        });
        found
    };
    pick(&text, cx);
    assert_eq!(
        error(cx).as_deref(),
        Some("That file could not be read as an image.")
    );
    pick(&heavy, cx);
    assert!(error(cx).unwrap().contains("too large"));

    pick(&picture, cx);
    assert_eq!(error(cx), None);
    // O quadrado desce com o ponteiro, até o fim da imagem.
    update(window, cx, |window, cx| {
        let from = window.find("frame-cover").bounds().center();
        window.drag(from, from + point(px(0.), px(90.)), cx);
    });
    update(window, cx, |window, cx| window.click("use-cover", cx));
    let pile = stored(first);
    assert!(pile.has_cover);
    // A capa se grava antes do resto, que ainda espera o botão.
    assert_eq!(pile.name, "Conforto");
    let cover = client.art(&format!("/api/piles/{first}/cover")).unwrap();
    let cover = image::load_from_memory(&cover).unwrap().into_rgb8();
    assert_eq!(cover.dimensions(), (50, 50));
    let [red, _, blue] = cover.get_pixel(25, 2).0;
    assert!(red < 60 && blue > 190, "{red} {blue}");

    update(window, cx, |window, cx| {
        assert!(window.try_find("frame-cover").is_none());
        window.click("edit-pile-name", cx);
        window.press("tab", cx);
        window.input("Para dias ruins", cx);
        window.click("save-pile", cx);
    });
    let pile = stored(first);
    assert_eq!(pile.name, "Zebra");
    assert_eq!(pile.description.as_deref(), Some("Para dias ruins"));
    assert!(pile.remove_when_completed && pile.has_cover);
    // Mudou de nome, e não de lugar.
    update(window, cx, |window, cx| {
        assert!(window.try_find("save-pile").is_none());
        let tile = |id: usize| window.find(("pile", id));
        assert_eq!(tile(first).label(), Some("Zebra"));
        assert!(tile(first).bounds().left() < tile(second).bounds().left());
        window.click(("actions", first), cx);
    });

    update(window, cx, |window, cx| window.click("edit-pile", cx));
    update(window, cx, |window, cx| window.click("remove-cover", cx));
    assert!(!stored(first).has_cover);
    update(window, cx, |window, cx| {
        window.click("edit-pile-name", cx);
        window.press("secondary-a", cx);
        window.input(" ", cx);
        window.press("enter", cx);
    });
    // Sem nome não se grava.
    update(window, cx, |window, cx| {
        window.click("cancel-pile", cx);
    });
    assert_eq!(stored(first).name, "Zebra");
    backend.close().unwrap();
}

#[gpui_kit::test]
fn opens_a_pile_and_works_on_what_is_in_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("pile-page");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let pile = client.create_pile("Conforto").unwrap().id;
    let changes = json!({ "removeWhenCompleted": true });
    client.edit_pile(pile, changes).unwrap();
    let monster = add(&client, "manga", "Monster", None);
    let akira = add(&client, "movie", "Akira", None);
    let berserk = add(&client, "manga", "Berserk", None);
    let outside = add(&client, "anime", "Frieren", Some(28));
    for id in [monster, akira, berserk] {
        client.set_in_pile(id as i64, pile, true).unwrap();
    }
    let shown = |window: &Window| {
        let mut shown = [monster, akira, berserk, outside].to_vec();
        shown.retain(|id| window.try_find(("entry", *id)).is_some());
        shown.sort_by_key(|id| {
            let at = window.find(("entry", *id)).bounds().origin;
            (at.y, at.x)
        });
        shown
    };
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        window.click(("open-pile", pile as usize), cx);
    });

    // A ordem que a pessoa deu, até ela pedir outra.
    update(window, cx, |window, cx| {
        assert_eq!(window.find("pile-title").label(), Some("Conforto"));
        assert_eq!(count(window), "3 titles");
        assert_eq!(shown(window), [monster, akira, berserk]);
        window.click("pile-menu", cx);
    });
    update(window, cx, |window, cx| window.click("Title", cx));
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [akira, berserk, monster]);
        window.click("pile-menu", cx);
    });
    update(window, cx, |window, cx| window.click("Compact list", cx));
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [akira, berserk, monster]);
        let row = window.find(("entry", akira)).bounds();
        assert_eq!(row.size.height, px(36.));
        window.click("pile-menu", cx);
    });
    // O filtro se escolhe no menu, e se desfaz na tela.
    update(window, cx, |window, cx| window.click("axis-type", cx));
    update(window, cx, |window, cx| window.click("type-manga", cx));
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [berserk, monster]);
        window.click("search", cx);
        window.input("MONS", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [monster]);
        window.click("chip-type", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("chip-type").is_none());
        window.click("search", cx);
        window.input("zzz", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [0_usize; 0]);
        window.click("clear-filters", cx);
    });

    // Sair da pilha não é sair da biblioteca.
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [akira, berserk, monster]);
        window.click(("actions", berserk), cx);
    });
    update(window, cx, |window, cx| window.click("leave-pile", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 titles");
        assert_eq!(shown(window), [akira, monster]);
        window.click(("open", akira), cx);
    });
    let library = client.entries(&Filters::default(), Sort::Title).unwrap();
    assert_eq!(library.len(), 4);
    // Terminada na tela dela, a obra já não está na pilha quando se volta.
    update(window, cx, |window, cx| {
        assert_eq!(window.find("title-name").label(), Some("Akira"));
        client.set_status(akira as i64, Status::Completed).unwrap();
        window.click("back", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 title");
        assert_eq!(shown(window), [monster]);
        window.click("pile-menu", cx);
    });
    // E terminada aqui, sai daqui mesmo.
    update(window, cx, |window, cx| window.click("Grid", cx));
    client.set_in_pile(outside as i64, pile, true).unwrap();
    client.edit(outside as i64, json!({ "total": 1 })).unwrap();
    update(window, cx, |window, cx| window.click("back", cx));
    update(window, cx, |window, cx| {
        window.click(("open-pile", pile as usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(shown(window), [monster, outside]);
        window.click(("status", outside), cx);
    });
    update(window, cx, |window, cx| window.click("Completed", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 title");
        assert_eq!(shown(window), [monster]);
        window.click("edit", cx);
    });
    update(window, cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("Zebra", cx);
        window.click("save-pile", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("pile-title").label(), Some("Zebra"));
        window.click("pile-actions", cx);
    });
    update(window, cx, |window, cx| window.click("delete-pile", cx));
    assert_eq!(client.piles().unwrap().len(), 1);
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("pile-title").is_none());
        assert_eq!(count(window), "0 piles");
    });
    assert!(client.piles().unwrap().is_empty());
    backend.close().unwrap();
}

#[gpui_kit::test]
fn says_when_a_pile_is_empty_or_gone(cx: &mut TestAppContext) {
    let dir = TempDir::new("pile-gone");
    let (backend, client) = signed_in(&dir, cx);
    let empty = client.create_pile("Vazia").unwrap().id;
    let gone = client.create_pile("Apagada").unwrap().id;
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        window.click(("open-pile", empty as usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "No titles");
        assert!(window.try_find("clear-filters").is_none());
        window.click("search", cx);
        window.input("x", cx);
    });
    // Sem obra nenhuma, limpar a busca não mostraria nada.
    update(window, cx, |window, cx| {
        assert!(window.try_find("clear-filters").is_none());
        window.click("back", cx);
    });
    update(window, cx, |window, cx| {
        client.remove_pile(gone).unwrap();
        window.click(("open-pile", gone as usize), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("pile-title").is_none());
        window.click("to-piles", cx);
    });
    update(window, cx, |window, _| assert_eq!(count(window), "1 pile"));
    backend.close().unwrap();
}

#[gpui_kit::test]
fn reorders_the_titles_of_a_pile(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let dir = TempDir::new("pile-order");
    let (backend, client) = signed_in(&dir, cx);
    let pile = client.create_pile("Fila").unwrap().id;
    let titles: Vec<_> = (0..40)
        .map(|index| add(&client, "anime", &format!("Title {index:02}"), Some(12)))
        .collect();
    for id in &titles {
        client.set_in_pile(*id as i64, pile, true).unwrap();
    }
    let order = || {
        let entries = client.pile_entries(pile).unwrap();
        let ids = entries.into_iter().map(|entry| entry.id as usize);
        ids.collect::<Vec<_>>()
    };
    let mut expected = titles.clone();
    let mut put = |id: usize, at: usize| {
        expected.retain(|held| *held != id);
        expected.insert(at, id);
        expected.clone()
    };
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        window.click(("open-pile", pile as usize), cx);
    });
    let drag = |cx: &mut TestAppContext, from: usize, onto: usize| {
        update(window, cx, |window, cx| {
            let at = |name: &'static str, entry| window.find((name, entry)).bounds();
            let by = at("entry", onto).origin - at("entry", from).origin;
            let grip = at("grip", from).center();
            window.drag(grip, grip + by, cx);
        });
    };
    let view = |cx: &mut TestAppContext, option: &'static str| {
        update(window, cx, |window, cx| window.click("pile-menu", cx));
        update(window, cx, |window, cx| window.click(option, cx));
    };

    // Numa carta, só depois de pedir no menu dela.
    update(window, cx, |window, cx| {
        assert!(window.try_find(("grip", titles[0])).is_none());
        window.click(("actions", titles[0]), cx);
    });
    update(window, cx, |window, cx| window.click("reorder", cx));
    drag(cx, titles[0], titles[2]);
    assert_eq!(order(), put(titles[0], 2));
    update(window, cx, |window, cx| window.click("reordered", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find(("grip", titles[0])).is_none());
    });

    // Numa linha, pela alça.
    view(cx, "Compact list");
    drag(cx, titles[0], titles[1]);
    assert_eq!(order(), put(titles[0], 0));

    // Com a página rolada, a lista começa acima da janela.
    update(window, cx, |window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-700.)));
        window.scroll("pile-title", down, cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find(("entry", titles[0])).is_none());
    });
    drag(cx, titles[22], titles[25]);
    assert_eq!(order(), put(titles[22], 25));

    // As setas fazem o mesmo, com o foco na alça.
    update(window, cx, |window, cx| {
        window.click(("grip", titles[22]), cx);
        window.press("up", cx);
        window.press("up", cx);
    });
    assert_eq!(order(), put(titles[22], 23));

    // Numa ordem que não é a da pessoa, não há o que mudar de lugar.
    view(cx, "Title");
    update(window, cx, |window, _| {
        assert!(window.try_find(("grip", titles[22])).is_none());
    });
}

#[gpui_kit::test]
fn fills_a_pile_from_its_own_page_and_pins_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("pile-fill");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let first = client.create_pile("Conforto").unwrap().id;
    let second = client.create_pile("Longas").unwrap().id;
    let akira = add(&client, "movie", "Akira", None);
    let berserk = add(&client, "manga", "Berserk", None);
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find(("pinned", first as usize)).is_none());
        window.click(("open-pile", first as usize), cx);
    });
    update(window, cx, |window, cx| window.click("add-first", cx));
    let mut before = None;
    update(window, cx, |window, cx| {
        assert_eq!(window.find("library-search").focused(), Some(true));
        before = Some(window.find(("add", berserk)).bounds().top());
        window.click(("add", akira), cx);
    });
    // Ela ganha a marca onde está, e a lista não anda.
    update(window, cx, |window, cx| {
        assert!(window.try_find(("add", akira)).is_none());
        assert!(window.find(("added", akira)).visible());
        assert_eq!(Some(window.find(("add", berserk)).bounds().top()), before);
        window.click("library-search", cx);
        window.input("BERS", cx);
    });
    // Outra janela a pôs, e para quem está aqui dá no mesmo.
    client.set_in_pile(berserk as i64, first, true).unwrap();
    update(window, cx, |window, cx| {
        assert!(window.try_find(("added", akira)).is_none());
        window.click(("add", berserk), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.find(("added", berserk)).visible());
        assert!(window.try_find("add-error").is_none());
        window.click("library-search", cx);
        window.input("zzz", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.find("no-titles").visible());
        window.click("done-adding", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 titles");
        assert!(window.find(("entry", akira)).visible());
        assert!(window.find(("entry", berserk)).visible());
        window.click("pile-actions", cx);
    });

    update(window, cx, |window, cx| window.click("pin", cx));
    let pinned = |id: i64| client.pile(id).unwrap().pile.pinned_at.is_some();
    assert!(pinned(first) && !pinned(second));
    // Fixada, ela se abre de qualquer lugar, até por cima de uma obra.
    update(window, cx, |window, cx| {
        assert_eq!(
            window.find(("pinned", first as usize)).label(),
            Some("Conforto")
        );
        window.click("nav-library", cx);
    });
    update(window, cx, |window, cx| window.click(("open", akira), cx));
    update(window, cx, |window, cx| {
        assert!(window.find("title-name").visible());
        window.click(("pinned", first as usize), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("title-name").is_none());
        assert_eq!(window.find("pile-title").label(), Some("Conforto"));
        window.click("back", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 piles");
        window.click(("pinned", first as usize), cx);
    });
    update(window, cx, |window, cx| window.click("pile-actions", cx));
    update(window, cx, |window, cx| window.click("pin", cx));
    assert!(!pinned(first));
    update(window, cx, |window, cx| {
        assert!(window.try_find(("pinned", first as usize)).is_none());
        window.click("back", cx);
    });
    // Apagada na lista, ela sai da barra também.
    client.edit_pile(second, json!({ "pinned": true })).unwrap();
    update(window, cx, |window, cx| window.click("nav-piles", cx));
    update(window, cx, |window, cx| {
        assert!(window.find(("pinned", second as usize)).visible());
        window.click(("actions", second as usize), cx);
    });
    update(window, cx, |window, cx| window.click("delete-pile", cx));
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find(("pinned", second as usize)).is_none());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn a_new_title_goes_straight_into_its_piles(cx: &mut TestAppContext) {
    let dir = TempDir::new("form-piles");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let [kept, dropped] = ["Conforto", "Longas"].map(|name| client.create_pile(name).unwrap().id);
    let window = open(&backend, cx);

    update(window, cx, |window, cx| window.click("add-first", cx));
    update(window, cx, |window, cx| {
        window.input("Frieren", cx);
        window.click("add-to-pile", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("find-pile").focused(), Some(true));
        window.click(("pile", kept as usize), cx);
        window.click(("pile", dropped as usize), cx);
        window.click("find-pile", cx);
    });
    update(window, cx, |window, cx| {
        // Uma pilha que já existe não se cria de novo.
        window.input("conforto", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("create-pile").is_none());
        window.press("secondary-a", cx);
        window.input("Para o inverno", cx);
    });
    update(window, cx, |window, cx| window.click("create-pile", cx));
    update(window, cx, |window, cx| {
        // Criar escolhe a pilha e fecha o painel. A folha continua.
        assert!(window.try_find("find-pile").is_none());
        window.click(("picked", dropped as usize), cx);
    });
    update(window, cx, |window, cx| window.click("save-entry", cx));
    let entries = client.entries(&Filters::default(), Sort::Title).unwrap();
    let piles = client.piles_of(entries[0].id).unwrap();
    let names: Vec<_> = piles.iter().map(|pile| pile.name.as_str()).collect();
    assert_eq!(names, ["Conforto", "Para o inverno"]);
    backend.close().unwrap();
}

/// Troca o texto de um campo e confirma.
fn retype(id: impl Into<ElementId>, text: &str, window: &mut Window, cx: &mut App) {
    window.click(id, cx);
    window.press("secondary-a", cx);
    window.input(text, cx);
    window.press("enter", cx);
}

#[gpui_kit::test]
fn opens_a_title_and_keeps_what_is_written_there(cx: &mut TestAppContext) {
    let dir = TempDir::new("title");
    let (backend, client) = signed_in(&dir, cx);
    let id = add(&client, "anime", "Frieren", Some(28));
    let entry = || client.entry(id as i64).unwrap();
    let window = open(&backend, cx);
    // Só a janela ativa avisa que o foco saiu de um campo.
    update(window, cx, |window, _| window.activate_window());

    // Um controle da carta não abre a obra que está embaixo dele.
    update(window, cx, |window, cx| {
        window.click(("more", id), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("title-name").is_none());
        window.click(("open", id), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("title-name").label(), Some("Frieren"));
        assert!(window.try_find(("entry", id)).is_none());
        // Anime não registra tempo.
        assert!(window.try_find("hours").is_none());
        window.click("more", cx);
    });
    assert_eq!(entry().progress, 2);
    update(window, cx, |window, cx| {
        retype("progress", "12", window, cx)
    });
    // Sair do campo depois do Enter não soma de novo.
    update(window, cx, |window, cx| retype("score", "8,25", window, cx));
    update(window, cx, |window, cx| {
        assert_eq!((entry().progress, entry().rating), (12, Some(8.3)));
        // Além do total não vale, e o campo volta ao que era.
        retype("progress", "99", window, cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(entry().progress, 12);
        window.click("clear-score", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(entry().rating, None);
        window.click("status", cx);
    });
    update(window, cx, |window, cx| {
        window.click(crate::copy::entry::status(Status::OnHold), cx);
    });
    assert_eq!(entry().status, Status::OnHold);

    // Quem sai antes de a nota se gravar sozinha não a perde.
    update(window, cx, |window, cx| window.click("add-note", cx));
    update(window, cx, |window, cx| window.input("Ver com a Bia", cx));
    update(window, cx, |window, cx| window.click("back", cx));
    assert_eq!(entry().notes.as_deref(), Some("Ver com a Bia"));
    update(window, cx, |window, cx| {
        assert!(window.find(("entry", id)).visible());
        window.click(("open", id), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("notes-state").label(), Some("Saved"));
        window.click("nav-library", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find(("entry", id)).visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn hours_and_minutes_are_saved_together(cx: &mut TestAppContext) {
    let dir = TempDir::new("time");
    let (backend, client) = signed_in(&dir, cx);
    let id = add(&client, "game", "Hades", None);
    let spent = || client.entry(id as i64).unwrap().time_spent;
    let window = open(&backend, cx);
    update(window, cx, |window, cx| {
        // Só a janela ativa avisa que o foco saiu de um campo.
        window.activate_window();
        window.click(("open", id), cx);
    });
    update(window, cx, |window, cx| {
        // Jogo não tem o que contar.
        assert!(window.try_find("progress").is_none());
        window.click("hours", cx);
        window.input("38", cx);
        window.press("tab", cx);
    });
    assert_eq!(spent(), None);
    update(window, cx, |window, cx| {
        window.input("30", cx);
        window.press("tab", cx);
    });
    assert_eq!(spent(), Some(38 * 60 + 30));
    backend.close().unwrap();
}

#[gpui_kit::test]
fn a_title_removed_from_its_own_screen_goes_back_to_the_list(cx: &mut TestAppContext) {
    let dir = TempDir::new("title-gone");
    let (backend, client) = signed_in(&dir, cx);
    let frieren = add(&client, "anime", "Frieren", Some(28));
    let berserk = add(&client, "manga", "Berserk", None);
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click(("open", frieren), cx));
    update(window, cx, |window, cx| window.click("actions", cx));
    update(window, cx, |window, cx| window.click("remove", cx));
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 title");
        assert!(window.try_find(("entry", frieren)).is_none());
        // Apagada noutro lugar com a lista ainda aberta aqui.
        client.remove(berserk as i64).unwrap();
        window.click(("open", berserk), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("title-name").is_none());
        window.click("to-library", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("to-library").is_none());
        assert!(window.try_find(("entry", berserk)).is_none());
    });
    backend.close().unwrap();
}

/// O TMDB, respondendo daqui: o que `answer` disser para cada caminho, e 404 no
/// resto.
fn fake_tmdb(dir: &TempDir, answer: impl Fn(&str) -> Option<serde_json::Value> + Send + 'static) {
    use std::io::{BufRead as _, BufReader, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let request: Vec<_> = lines.take_while(|line| !line.is_empty()).collect();
            let path = request[0].split([' ', '?']).nth(1).unwrap();
            let (status, body) = match answer(path) {
                Some(body) => ("200 OK", body.to_string()),
                None => ("404 Not Found", "{}".to_owned()),
            };
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\n\
                 content-length: {length}\r\nconnection: close\r\n\r\n{body}"
            )
            .unwrap();
        }
    });
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute(
            r#"UPDATE providers SET base_url = ?1, auth = '{"style":"none"}' WHERE slug = 'tmdb'"#,
            [format!("http://{address}")],
        )
        .unwrap();
}

#[gpui_kit::test]
fn marks_episodes_season_by_season(cx: &mut TestAppContext) {
    let dir = TempDir::new("units");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |path| {
        let episodes = |count: i64| {
            let episode = |n| json!({ "episode_number": n, "name": format!("Episode {n}") });
            json!({ "episodes": (1..=count).map(episode).collect::<Vec<_>>() })
        };
        match path {
            "/tv/7" => Some(json!({
                "id": 7,
                "name": "The Show",
                "number_of_episodes": 5,
                "overview": "Two seasons and a special.",
                "seasons": [
                    { "season_number": 0, "name": "Specials", "episode_count": 1 },
                    { "season_number": 1, "name": "Season 1", "episode_count": 3 },
                    { "season_number": 2, "name": "Season 2", "episode_count": 2 },
                ],
            })),
            "/tv/7/season/0" => Some(episodes(1)),
            "/tv/7/season/1" => Some(episodes(3)),
            "/tv/7/season/2" => Some(episodes(2)),
            _ => None,
        }
    });
    let id = client
        .add_entry(json!({
            "mediaType": "tv",
            "title": "The Show",
            "source": { "provider": "tmdb", "externalId": "7" },
        }))
        .unwrap()
        .id;
    let progress = || client.entry(id).unwrap().progress;
    // Alta o bastante para a temporada inteira: só se desenha o que aparece.
    let window = open_at(size(px(1280.), px(1600.)), &backend, cx);
    update(window, cx, |window, cx| {
        window.click(("open", id as usize), cx)
    });
    update(window, cx, |window, cx| {
        // Abre na primeira temporada, e não nos especiais.
        assert!(window.try_find(("mark", 3usize)).is_some());
        window.click(("mark", 2usize), cx);
    });
    assert_eq!(progress(), 2);
    update(window, cx, |window, cx| window.click(("group", 2usize), cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find(("mark", 3usize)).is_none());
        // O primeiro da segunda temporada é o quarto da série.
        window.click(("mark", 1usize), cx);
    });
    assert_eq!(progress(), 4);
    update(window, cx, |window, cx| window.click(("group", 0usize), cx));
    update(window, cx, |window, _| {
        // Especial não entra na conta, então não há o que marcar.
        assert!(window.try_find(("mark", 1usize)).is_none());
        assert!(window.try_find("units-error").is_none());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn goes_from_a_title_to_the_ones_like_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("related");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |path| {
        let show = |id: i64, name: &str, like: &[(i64, &str)]| {
            let like: Vec<_> = like
                .iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect();
            Some(json!({
                "id": id,
                "name": name,
                "number_of_episodes": 24,
                "recommendations": { "results": like },
            }))
        };
        match path {
            "/tv/7" => show(7, "The Show", &[(8, "Another Show"), (9, "A Lost Show")]),
            "/tv/8" => show(8, "Another Show", &[]),
            _ => None,
        }
    });
    let id = client
        .add_entry(json!({
            "mediaType": "tv",
            "title": "The Show",
            "source": { "provider": "tmdb", "externalId": "7" },
        }))
        .unwrap()
        .id;
    let window = open_at(size(px(1280.), px(1600.)), &backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let heading = |window: &Window| window.find("title-name").label().unwrap().to_owned();
    update(window, cx, |window, cx| {
        window.click(("open", id as usize), cx)
    });
    update(window, cx, |window, cx| {
        window.click(("related", 1usize), cx)
    });
    // O que o provedor não tem não oferece adicionar, nem tentar de novo.
    update(window, cx, |window, cx| {
        assert!(window.try_find("title-name").is_none());
        assert!(window.try_find("retry").is_none());
        window.click("back", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "The Show");
        window.click(("related", 0usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "Another Show");
        assert!(window.try_find("open-owned").is_none());
        window.click("add-title", cx);
    });
    update(window, cx, |window, cx| window.click("save-entry", cx));
    // A página da biblioteca toma o lugar da do provedor.
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "Another Show");
        assert!(window.try_find("status").is_some());
        window.click("back", cx);
    });
    let added = client
        .entries(&Filters::default(), Sort::default())
        .unwrap();
    let added = added.iter().find(|entry| entry.id != id).unwrap();
    assert_eq!((added.total, &*added.media_type), (Some(24), "tv"));
    assert!(added.art.is_some());

    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "The Show");
        window.click(("related", 0usize), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("add-title").is_none());
        window.click("open-owned", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("status").is_some());
        window.click("nav-library", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("title-name").is_none());
        assert!(window.try_find(("open", added.id as usize)).is_some());
    });

    // A obra sai da biblioteca por outro lado: de volta à página do provedor, ela
    // oferece adicionar de novo.
    for step in [("open", id as usize), ("related", 0)] {
        update(window, cx, |window, cx| window.click(step, cx));
    }
    update(window, cx, |window, cx| window.click("open-owned", cx));
    client.remove(added.id).unwrap();
    update(window, cx, |window, cx| window.click("back", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("open-owned").is_none());
        assert!(window.try_find("add-title").is_some());
    });
}

/// Um segundo provedor de séries, que responde do mesmo lugar que o TMDB.
fn second_provider(dir: &TempDir) {
    let database = rusqlite::Connection::open(dir.0.join("watchpile.db")).unwrap();
    for (table, key, change) in [
        (
            "providers",
            "slug = 'tmdb'",
            "id = NULL, slug = 'zine', name = 'Zine'",
        ),
        (
            "media_type_providers",
            "provider_slug = 'tmdb' AND media_type_slug = 'tv'",
            "provider_slug = 'zine'",
        ),
    ] {
        database
            .execute_batch(&format!(
                "CREATE TEMP TABLE copied AS SELECT * FROM {table} WHERE {key};
                 UPDATE copied SET {change};
                 INSERT INTO {table} SELECT * FROM copied;
                 DROP TABLE copied;"
            ))
            .unwrap();
    }
}

#[gpui_kit::test]
fn changes_where_a_title_comes_from(cx: &mut TestAppContext) {
    let dir = TempDir::new("sources");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |path| {
        let show = |id: i64, episodes: i64| {
            Some(json!({ "id": id, "name": "The Show", "number_of_episodes": episodes }))
        };
        match path {
            "/tv/7" => show(7, 24),
            "/tv/70" => show(70, 26),
            "/tv/71" => show(71, 12),
            "/search/tv" => Some(json!({ "results": [
                { "id": 71, "name": "The Show, again" },
                { "id": 70, "name": "The Show" },
            ] })),
            _ => None,
        }
    });
    second_provider(&dir);
    let add = |title: &str, provider: &str, external_id: &str| {
        let source = json!({ "provider": provider, "externalId": external_id });
        let entry = json!({ "mediaType": "tv", "title": title, "source": source });
        client.add_entry(entry).unwrap().id
    };
    let other = add("Again", "zine", "71");
    let id = add("The Show", "tmdb", "7");
    let links = || {
        let links = client.links(id).unwrap();
        let links = links.into_iter();
        links
            .map(|link| (link.provider.slug, link.effective))
            .collect::<Vec<_>>()
    };
    let window = open_at(size(px(1280.), px(1200.)), &backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let heading = |window: &Window| window.find("title-name").label().unwrap().to_owned();
    let source = |window: &Window, index: usize| {
        let source = window.find(("source", index));
        source.label().unwrap().to_owned()
    };
    update(window, cx, |window, cx| {
        window.click(("open", id as usize), cx)
    });

    // Quem já é de outra obra leva a ela, em vez de ligar.
    update(window, cx, |window, cx| window.click("link-provider", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("search-status").is_none());
        window.click(("match", 0usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "Again");
        window.click("back", cx);
    });
    assert_eq!(links(), [("tmdb".to_owned(), true)]);

    update(window, cx, |window, cx| window.click("link-provider", cx));
    update(window, cx, |window, cx| {
        window.click(("match", 1usize), cx);
    });
    // Ligar não troca de quem a obra fala.
    assert_eq!(
        links(),
        [("tmdb".to_owned(), true), ("zine".to_owned(), false)]
    );

    // A prévia mostra o outro, e nada se grava até escolher.
    update(window, cx, |window, cx| {
        assert_eq!(source(window, 0), "TMDB, Source");
        assert_eq!(source(window, 1), "Zine");
        window.click(("source", 1usize), cx);
    });
    update(window, cx, |window, cx| window.click("make-source", cx));
    update(window, cx, |window, cx| {
        assert_eq!(source(window, 1), "Zine, Previewing");
        assert!(window.try_find("link-provider").is_none());
        // Mexer no progresso continua valendo.
        window.click("more", cx);
    });
    update(window, cx, |window, cx| window.click("cancel-preview", cx));
    assert_eq!(client.entry(id).unwrap().progress, 1);
    assert!(links()[0].1);

    for step in ["source", "make-source", "use-preview"] {
        update(window, cx, |window, cx| match step {
            "source" => window.click(("source", 1usize), cx),
            step => window.click(step, cx),
        });
    }
    update(window, cx, |window, cx| {
        assert!(window.try_find("preview").is_none());
        assert_eq!(source(window, 1), "Zine, Source");
        window.click(("source", 1usize), cx);
    });
    assert!(links()[1].1);

    // Desvincular pergunta, e a obra volta a falar do que sobrou.
    update(window, cx, |window, cx| window.click("unlink", cx));
    update(window, cx, |window, cx| window.click("confirm-unlink", cx));
    update(window, cx, |window, cx| {
        assert_eq!(source(window, 0), "TMDB, Source");
        assert!(window.try_find(("source", 1usize)).is_none());
        window.click(("source", 0usize), cx);
    });
    update(window, cx, |window, cx| window.click("unlink", cx));
    update(window, cx, |window, cx| window.click("confirm-unlink", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find(("source", 0usize)).is_none());
        assert_eq!(heading(window), "The Show");
    });
    let entry = client.entry(id).unwrap();
    assert_eq!((entry.progress, entry.art), (1, None));
    assert!(client.entry(other).is_ok());
}

#[gpui_kit::test]
fn says_why_a_title_cannot_be_linked(cx: &mut TestAppContext) {
    let dir = TempDir::new("no-sources");
    let (backend, client) = signed_in(&dir, cx);
    // Nada responde à busca, e o TMDB falso diz 404.
    fake_tmdb(&dir, |_| None);
    let id = add(&client, "tv", "The Show", None);
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| window.click(("open", id), cx));
    update(window, cx, |window, cx| window.click("link-provider", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("link-refusal").is_some());
        assert_eq!(told(window, "set-up"), "Open providers");
        window.click("search-again", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("link-refusal").is_some());
    });

    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute("DELETE FROM media_type_providers", [])
        .unwrap();
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click(("open", id), cx));
    update(window, cx, |window, cx| window.click("link-provider", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("link-search").is_none());
        assert!(window.try_find("link-refusal").is_some());
    });

    // O admin sai dali para onde se resolve.
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "set-up"), "Open media types");
        window.click("set-up", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("link-refusal").is_none());
        assert_eq!(window.find("Media types").selected(), Some(true));
    });
}

#[gpui_kit::test]
fn shows_each_widget_with_its_own_slice(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let dir = TempDir::new("home");
    let (backend, client) = signed_in(&dir, cx);
    let frieren = add(&client, "anime", "Frieren", Some(28));
    let berserk = add(&client, "manga", "Berserk", None);
    client.set_status(frieren as i64, Status::Watching).unwrap();
    let pile = client.create_pile("Weekend").unwrap().id;
    client.set_in_pile(berserk as i64, pile, true).unwrap();
    let widget = |widget| client.add_widget(widget).unwrap().id as usize;
    let watching = widget(json!({
        "type": "list", "title": "Now", "filter": { "status": ["watching"] }, "w": 6, "h": 4,
    }));
    let weekend = widget(json!({
        "type": "scroll", "pileIds": [pile], "x": 6, "w": 6, "h": 4,
    }));
    let all = widget(json!({ "type": "grid", "y": 4, "w": 12, "h": 4 }));
    let at = |widget: usize, name: &'static str, entry: usize| {
        [ElementId::from(("widget", widget)), (name, entry).into()]
    };
    let shows = |window: &mut Window, widget, entry| {
        let [widget, entry] = at(widget, "entry", entry);
        window.within(widget).try_find(entry).is_some()
    };

    let window = open_app(size(px(1280.), px(800.)), &backend, cx);
    update(window, cx, |window, cx| {
        let mut name = |widget: usize| {
            let name = window.within(("widget", widget)).find("name");
            name.label().map(str::to_owned)
        };
        assert_eq!(name(watching).as_deref(), Some("Now"));
        assert_eq!(name(weekend).as_deref(), Some("Scroll · Weekend"));
        assert_eq!(name(all).as_deref(), Some("Grid · Whole library"));
        for (widget, titles) in [
            (watching, [true, false]),
            (weekend, [false, true]),
            (all, [true, true]),
        ] {
            let found = [frieren, berserk].map(|entry| shows(window, widget, entry));
            assert_eq!(found, titles);
        }
        let [widget, more] = at(watching, "more", frieren);
        window.within(widget).click(more, cx);
    });
    // O que um widget grava aparece nos outros.
    assert_eq!(client.entry(frieren as i64).unwrap().progress, 1);
    update(window, cx, |window, cx| {
        let [widget, less] = at(all, "less", frieren);
        window.within(widget).click(less, cx);
    });
    assert_eq!(client.entry(frieren as i64).unwrap().progress, 0);

    // O que se fez em outra tela muda o recorte quando se volta.
    update(window, cx, |window, cx| window.click("nav-library", cx));
    client
        .set_status(frieren as i64, Status::Completed)
        .unwrap();
    client.set_status(berserk as i64, Status::Watching).unwrap();
    update(window, cx, |window, cx| window.click("nav-home", cx));
    update(window, cx, |window, cx| {
        assert!(!shows(window, watching, frieren));
        assert!(shows(window, watching, berserk));
        let [widget, open] = at(all, "open", berserk);
        window.within(widget).click(open, cx);
    });
    // E da obra se volta para a Home.
    update(window, cx, |window, cx| {
        assert!(window.try_find(("widget", all)).is_none());
        window.click("back", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.find(("widget", all)).visible());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn arranges_the_home(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let dir = TempDir::new("home-edit");
    let (backend, client) = signed_in(&dir, cx);
    let frieren = add(&client, "anime", "Frieren", Some(28));
    let berserk = add(&client, "manga", "Berserk", None);
    let pile = client.create_pile("Weekend").unwrap().id;
    client.set_in_pile(berserk as i64, pile, true).unwrap();

    let window = open_app(size(px(1280.), px(900.)), &backend, cx);
    // A Home vazia leva direto ao painel.
    update(window, cx, |window, cx| {
        window.click("add-first-widget", cx)
    });
    update(window, cx, |window, cx| {
        window.click(("add", Kind::Grid as usize), cx);
    });
    let [first] = &client.widgets().unwrap()[..] else {
        panic!("one widget");
    };
    assert_eq!((first.r#type, first.w, first.h), (Kind::Grid, 6, 4));
    // O próximo entra embaixo.
    update(window, cx, |window, cx| {
        window.click(("add", Kind::List as usize), cx);
    });
    let widgets = client.widgets().unwrap();
    assert_eq!((widgets[1].r#type, widgets[1].y), (Kind::List, 4));
    let (grid, list) = (widgets[0].id as usize, widgets[1].id as usize);
    let state = |id: usize| {
        let widgets = client.widgets().unwrap();
        widgets.into_iter().find(|widget| widget.id == id as i64)
    };

    update(window, cx, |window, cx| {
        window.within(("widget", grid)).click("configure", cx);
    });
    // Nome e recorte, um atrás do outro: nenhum se perde.
    update(window, cx, |window, cx| {
        window.activate_window();
        window.click("widget-name", cx);
        window.input("Tonight", cx);
    });
    update(window, cx, |window, cx| {
        window.click(("source", pile as usize), cx);
    });
    update(window, cx, |window, cx| {
        window.click(("status", Status::Completed as usize), cx);
    });
    update(window, cx, |window, cx| window.click("type-manga", cx));
    update(window, cx, |window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-500.)));
        window.scroll(("status", Status::Completed as usize), down, cx);
    });
    update(window, cx, |window, cx| {
        window.click(("limit", 5usize), cx);
    });
    let saved = state(grid).unwrap();
    assert_eq!(saved.title.as_deref(), Some("Tonight"));
    assert_eq!(saved.pile_ids, [pile]);
    assert_eq!(saved.item_count, Some(5));
    assert_eq!(
        saved.filter,
        json!({ "status": ["completed"], "mediaType": ["manga"] })
    );
    update(window, cx, |window, cx| {
        assert!(
            window
                .within(("widget", grid))
                .try_find(("entry", berserk))
                .is_none()
        );
        window.click(("status", Status::Completed as usize), cx);
    });
    assert_eq!(
        state(grid).unwrap().filter,
        json!({ "mediaType": ["manga"] })
    );
    update(window, cx, |window, _| {
        let widget = window.within(("widget", grid));
        assert_eq!(widget.find("name").label(), Some("Tonight"));
        assert!(widget.try_find(("entry", berserk)).is_some());
        assert!(widget.try_find(("entry", frieren)).is_none());
    });

    // Sair do modo grava o nome que ficou no campo.
    update(window, cx, |window, cx| {
        window.scroll(
            "type-manga",
            ScrollDelta::Pixels(point(px(0.), px(500.))),
            cx,
        );
    });
    update(window, cx, |window, cx| {
        window.click("widget-name", cx);
        for _ in "Tonight".chars() {
            window.press("backspace", cx);
        }
    });
    update(window, cx, |window, cx| {
        window.click("done-editing", cx);
    });
    assert_eq!(state(grid).unwrap().title, None);
    update(window, cx, |window, cx| {
        assert!(
            window
                .within(("widget", list))
                .try_find("configure")
                .is_none()
        );
        window.click("edit-layout", cx);
    });

    update(window, cx, |window, cx| {
        window.within(("widget", list)).click("remove-widget", cx);
    });
    update(window, cx, |window, cx| window.click("cancel", cx));
    assert!(state(list).is_some());
    update(window, cx, |window, cx| {
        window.within(("widget", list)).click("remove-widget", cx);
    });
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    assert!(state(list).is_none());
    cx.executor().advance_clock(Duration::from_millis(300));
    update(window, cx, |window, _| {
        assert!(window.try_find(("widget", list)).is_none());
        assert!(window.try_find(("widget", grid)).is_some());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn moves_and_resizes_widgets(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let dir = TempDir::new("home-drag");
    let (backend, client) = signed_in(&dir, cx);
    let widget = |widget| client.add_widget(widget).unwrap().id as usize;
    let list = widget(json!({ "type": "list", "w": 12, "h": 4 }));
    let grid = widget(json!({ "type": "grid", "y": 4, "w": 12, "h": 4 }));
    let layout = || {
        let widgets = client.widgets().unwrap();
        let places = widgets.iter().map(|at| [at.x, at.y, at.w, at.h]);
        places.collect::<Vec<_>>()
    };

    // A grade tem 976px: cada coluna, com o vão, ocupa pouco mais de 82.
    let window = open_app(size(px(1280.), px(1000.)), &backend, cx);
    let drag = |cx: &mut TestAppContext, widget, handle: &'static str, by| {
        update(window, cx, |window, cx| {
            let from = window.within(("widget", widget)).find(handle);
            let from = from.bounds().center();
            window.drag(from, from + by, cx);
        });
    };
    update(window, cx, |window, cx| {
        let list = window.within(("widget", list));
        assert!(list.try_find("drag-widget").is_none());
        assert!(list.try_find("resize-right").is_none());
        window.click("edit-layout", cx);
    });

    // Um entra na linha do outro, e os dois a dividem.
    drag(cx, grid, "drag-widget", point(px(400.), px(-288.)));
    assert_eq!(layout(), [[0, 0, 6, 4], [6, 0, 6, 4]]);
    // Trocam de ordem.
    drag(cx, list, "drag-widget", point(px(500.), px(0.)));
    assert_eq!(layout(), [[6, 0, 6, 4], [0, 0, 6, 4]]);
    // Encolher abre espaço, e crescer para a esquerda o ocupa.
    drag(cx, grid, "resize-right", point(px(-165.), px(0.)));
    assert_eq!(layout(), [[6, 0, 6, 4], [0, 0, 4, 4]]);
    drag(cx, list, "resize-left", point(px(-400.), px(150.)));
    assert_eq!(layout(), [[4, 0, 8, 6], [0, 0, 4, 4]]);
    // A altura da grade só para em fileira inteira de cartas.
    drag(cx, grid, "resize-right", point(px(0.), px(150.)));
    assert_eq!(layout()[1], [0, 0, 4, 4]);
    drag(cx, grid, "resize-right", point(px(0.), px(220.)));
    assert_eq!(layout()[1], [0, 0, 4, 7]);

    // Com Esc no meio, nada muda.
    let press = |cx: &mut TestAppContext, by| {
        update(window, cx, |window, cx| {
            let from = window.within(("widget", list)).find("drag-widget");
            let from = from.bounds().center();
            window.pointer_down(from, MouseButton::Left, cx);
            for step in [0.5, 1.] {
                let position = from + by * step;
                let event = MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseMove(event), cx);
                window.render_frame(cx);
            }
        });
    };
    let before = layout();
    press(cx, point(px(-500.), px(0.)));
    update(window, cx, |window, cx| {
        assert!(window.try_find("landing").is_some());
        window.press("escape", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("landing").is_none());
        window.pointer_up(point(px(400.), px(200.)), MouseButton::Left, cx);
    });
    assert_eq!(layout(), before);

    // Do painel para a grade, no lugar em que se solta.
    update(window, cx, |window, cx| window.click("add-widget", cx));
    update(window, cx, |window, cx| {
        let from = window.find(("add", Kind::Scroll as usize)).bounds();
        let to = window.find(("widget", grid)).bounds();
        let onto = point(to.center().x, to.origin.y + px(30.));
        window.drag(from.center(), onto, cx);
    });
    let dropped = layout();
    assert_eq!(dropped.len(), 3);
    assert_eq!(dropped.iter().map(|at| at[2]).collect::<Vec<_>>(), [4; 3]);
    assert!(dropped.iter().all(|at| at[1] == 0));
    // Solto em cima do próprio painel, não nasce nada.
    update(window, cx, |window, cx| {
        let from = window.find(("add", Kind::Scroll as usize)).bounds();
        let to = window.find(("add", Kind::List as usize)).bounds();
        window.drag(from.center(), to.center(), cx);
    });
    assert_eq!(layout().len(), 3);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn reorders_the_titles_of_a_widget(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let dir = TempDir::new("home-reorder");
    let (backend, client) = signed_in(&dir, cx);
    let titles = ["D", "C", "B", "A"].map(|title| add(&client, "anime", title, Some(12)));
    let [d, c, b, a] = titles;
    let widget = |widget| client.add_widget(widget).unwrap().id as usize;
    let list = widget(json!({ "type": "list", "w": 6, "h": 5 }));
    let grid = widget(json!({ "type": "grid", "x": 6, "w": 6, "h": 7 }));
    let strip = widget(json!({ "type": "scroll", "y": 7, "w": 6, "h": 4 }));
    let order = |widget: usize| {
        let entries = client.widget_entries(widget as i64).unwrap();
        let ids = entries.into_iter().map(|entry| entry.id as usize);
        ids.collect::<Vec<_>>()
    };
    assert_eq!(order(list), [a, b, c, d]);

    let window = open_app(size(px(1280.), px(1100.)), &backend, cx);
    let drag = |cx: &mut TestAppContext, widget: usize, from: usize, onto: usize| {
        update(window, cx, |window, cx| {
            let mut place = |name: &'static str, entry| {
                let widget = window.within(("widget", widget));
                widget.find((name, entry)).bounds()
            };
            let by = place("entry", onto).origin - place("entry", from).origin;
            let grip = place("grip", from).center();
            window.drag(grip, grip + by, cx);
        });
    };

    // Na lista, pela alça.
    drag(cx, list, a, c);
    assert_eq!(order(list), [b, c, a, d]);
    drag(cx, list, d, b);
    assert_eq!(order(list), [d, b, c, a]);
    // A ordem é só dele.
    assert_eq!(order(grid), [a, b, c, d]);

    // Com o foco na alça, as setas fazem o mesmo.
    update(window, cx, |window, cx| {
        window.within(("widget", list)).click(("grip", d), cx);
        window.press("up", cx);
        window.press("left", cx);
        window.press("down", cx);
    });
    assert_eq!(order(list), [b, d, c, a]);
    update(window, cx, |window, cx| window.press("down", cx));
    assert_eq!(order(list), [b, c, d, a]);

    // Numa carta, só depois de pedir no menu.
    let enter = |cx: &mut TestAppContext, widget: usize, entry: usize| {
        update(window, cx, |window, cx| {
            let mut widget = window.within(("widget", widget));
            assert!(widget.try_find(("grip", entry)).is_none());
            widget.click(("actions", entry), cx);
        });
        update(window, cx, |window, cx| window.click("reorder", cx));
    };
    enter(cx, grid, b);
    drag(cx, grid, a, d);
    assert_eq!(order(grid), [b, c, d, a]);
    update(window, cx, |window, cx| {
        let mut grid = window.within(("widget", grid));
        assert!(grid.try_find(("open", a)).is_none());
        grid.click("reordered", cx);
    });
    update(window, cx, |window, _| {
        let grid = window.within(("widget", grid));
        assert!(grid.try_find(("grip", a)).is_none());
        assert!(grid.try_find(("open", a)).is_some());
    });
    enter(cx, strip, b);
    drag(cx, strip, c, a);
    assert_eq!(order(strip), [c, a, b, d]);

    // Com Esc no meio, ela volta.
    update(window, cx, |window, cx| {
        let list = window.within(("widget", list));
        let from = list.find(("grip", b)).bounds().center();
        window.pointer_down(from, MouseButton::Left, cx);
        for down in [40., 150.] {
            let event = MouseMoveEvent {
                position: from + point(px(0.), px(down)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
            window.render_frame(cx);
        }
        window.press("escape", cx);
        window.pointer_up(from, MouseButton::Left, cx);
    });
    assert_eq!(order(list), [b, c, d, a]);
    update(window, cx, |window, _| {
        let list = window.within(("widget", list));
        let top = |entry| list.find(("entry", entry)).bounds().origin.y;
        assert!(top(b) < top(c));
    });
    backend.close().unwrap();
}

/// Digita na busca e espera ela sair.
fn look_up(term: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    update(window, cx, |window, cx| {
        window.click("search", cx);
        window.press("secondary-a", cx);
        window.input(term, cx);
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn searches_the_providers(cx: &mut TestAppContext) {
    let dir = TempDir::new("search");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |path| {
        let show = |id: i64, name: &str| json!({ "id": id, "name": name });
        match path {
            "/tv/8" => Some(show(8, "Another Show")),
            "/search/tv" => Some(json!({
                "results": [show(7, "The Show"), show(8, "Another Show")],
            })),
            "/search/movie" => Some(json!({ "results": [] })),
            _ => None,
        }
    });
    second_provider(&dir);
    client
        .add_entry(json!({
            "mediaType": "tv",
            "title": "The Show",
            "source": { "provider": "tmdb", "externalId": "7" },
        }))
        .unwrap();
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let heading = |window: &Window| window.find("title-name").label().unwrap().to_owned();
    let notice = |window: &Window| window.find("notice").label().unwrap().to_owned();

    // O primeiro tipo com fonte é o que abre, e a tela diz onde vai procurar.
    update(window, cx, |window, cx| window.click("nav-search", cx));
    update(window, cx, |window, _| {
        assert_eq!(notice(window), "Nothing searched yet");
        let field = window.find("search").label().map(str::to_owned);
        assert_eq!(field.as_deref(), Some("Search Movies on TMDB"));
        // Com uma fonte só não há o que trocar.
        assert!(window.try_find("search-source").is_none());
    });
    look_up("show", window, cx);
    update(window, cx, |window, cx| {
        assert_eq!(notice(window), "No results for “show”");
        window.click("search-scope", cx);
    });
    // Trocar de tipo procura de novo o que já estava escrito.
    update(window, cx, |window, cx| window.click("scope-tv", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 results");
        assert!(window.try_find(("found", 0usize)).is_none());
        window.click(("found", 1usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "Another Show");
        window.click("add-title", cx);
    });
    update(window, cx, |window, cx| window.click("save-entry", cx));
    update(window, cx, |window, cx| window.click("back", cx));
    // De volta, o que entrou na biblioteca já aparece como da pessoa.
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 results");
        window.click(("owned", 1usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(heading(window), "Another Show");
        assert!(window.try_find("status").is_some());
        window.click("back", cx);
    });

    // A outra fonte tem outros ids, e nada dela é da pessoa.
    update(window, cx, |window, cx| window.click("search-source", cx));
    update(window, cx, |window, cx| window.click("source-zine", cx));
    update(window, cx, |window, _| {
        assert_eq!(count(window), "2 results");
        assert!(window.try_find(("owned", 0usize)).is_none());
        assert!(window.try_find(("found", 0usize)).is_some());
    });
    assert_eq!(client.search_sources().unwrap()["tv"], "zine");

    // O tipo fica neste aparelho, e a fonte na conta.
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-search", cx));
    update(window, cx, |window, cx| {
        let field = window.find("search").label().map(str::to_owned);
        assert_eq!(field.as_deref(), Some("Search Series on Zine"));
        window.click("search-scope", cx);
    });
    // Pelo menu, a fonte de um tipo se troca sem estar nele.
    update(window, cx, |window, cx| window.click("scope-movie", cx));
    update(window, cx, |window, cx| window.click("search-scope", cx));
    update(window, cx, |window, cx| window.click("sources-of-tv", cx));
    update(window, cx, |window, cx| window.click("source-tmdb", cx));
    update(window, cx, |window, _| {
        let field = window.find("search").label().map(str::to_owned);
        assert_eq!(field.as_deref(), Some("Search Series on TMDB"));
        assert!(window.try_find("scope-tv").is_none());
    });
    assert_eq!(client.search_sources().unwrap()["tv"], "tmdb");
    backend.close().unwrap();
}

#[gpui_kit::test]
fn says_why_there_was_nowhere_to_search(cx: &mut TestAppContext) {
    let dir = TempDir::new("nowhere");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |_| None);
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute(
            "DELETE FROM media_type_providers WHERE media_type_slug = 'book'",
            [],
        )
        .unwrap();
    add(&client, "tv", "The Show", None);
    add(&client, "tv", "Something else", None);
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let notice = |window: &Window| window.find("notice").label().unwrap().to_owned();
    let scope = |slug: &'static str, cx: &mut TestAppContext| {
        update(window, cx, |window, cx| window.click("search-scope", cx));
        update(window, cx, |window, cx| window.click(slug, cx));
    };
    update(window, cx, |window, cx| window.click("nav-search", cx));

    // Sem fonte a tela responde sozinha, antes de alguém digitar.
    scope("scope-book", cx);
    update(window, cx, |window, cx| {
        assert_eq!(notice(window), "No source for Books");
        assert_eq!(told(window, "set-up"), "Open media types");
        assert!(window.try_find("search-again").is_none());
        window.click("add-by-hand", cx);
    });
    update(window, cx, |window, cx| {
        window.input("Um livro", cx);
        window.click("save-entry", cx);
    });
    let entries = client.entries(&Filters::default(), Sort::Added).unwrap();
    assert_eq!(entries.len(), 3);

    // Falta a chave: repetir não resolve.
    scope("scope-game", cx);
    look_up("show", window, cx);
    update(window, cx, |window, _| {
        assert_eq!(notice(window), "This source needs a key");
        assert_eq!(told(window, "set-up"), "Open providers");
        assert!(window.try_find("search-again").is_none());
        assert!(window.try_find("add-by-hand").is_some());
    });

    // A fonte falhou: dá para tentar de novo, ou procurar no que já se tem.
    scope("scope-tv", cx);
    update(window, cx, |window, cx| {
        assert!(window.try_find("add-by-hand").is_none());
        window.click("search-again", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("notice").is_some());
        window.click("to-library", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "1 of 3 titles");
        window.click("nav-search", cx);
    });
    // O que se procurava continua lá.
    update(window, cx, |window, cx| {
        assert!(window.try_find("search-again").is_some());
        window.click("set-up", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("Providers").selected(), Some(true));
        window.click("leave-settings", cx);
    });
    // Quem entra nas configurações por conta própria começa do começo.
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, _| {
        assert_eq!(window.find("Account").selected(), Some(true));
    });

    // Quem não é admin não tem para onde ir.
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute("UPDATE users SET is_admin = 0", [])
        .unwrap();
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-search", cx));
    look_up("show", window, cx);
    update(window, cx, |window, _| {
        assert!(window.try_find("search-again").is_some());
        assert!(window.try_find("set-up").is_none());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn keeps_what_happened_in_the_bell(cx: &mut TestAppContext) {
    let dir = TempDir::new("bell");
    let (backend, client) = signed_in(&dir, cx);
    // Sem tipo a servir, provedor sem chave não é assunto.
    let database = rusqlite::Connection::open(dir.0.join("watchpile.db")).unwrap();
    database
        .execute_batch("DELETE FROM media_type_providers")
        .unwrap();
    let notify = |audience: &str, severity: &str, kind: &str, params: &str, days: i64| {
        let owner = (audience == "user").then_some(1);
        database
            .execute(
                "INSERT INTO notifications (audience, user_id, severity, kind, params, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, unixepoch() - ?6 * 86400)",
                rusqlite::params![audience, owner, severity, kind, params, days],
            )
            .unwrap();
        database.last_insert_rowid() as usize
    };
    for _ in 0..60 {
        notify(
            "user",
            "info",
            "import-finished",
            r#"{"source":"csv","added":1}"#,
            30,
        );
    }
    database
        .execute("UPDATE notifications SET read_at = unixepoch()", [])
        .unwrap();
    let full = notify(
        "instance",
        "info",
        "art-cache-full",
        r#"{"limitBytes":1048576}"#,
        3,
    );
    let failed = r#"{"source":"mal","reason":"source-down"}"#;
    let failed = notify("user", "warning", "import-failed", failed, 0);
    let finished = r#"{"source":"anilist","added":1234,"problemCount":2}"#;
    let finished = notify("user", "info", "import-finished", finished, 0);

    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let label =
        |window: &Window, id: (&'static str, usize)| window.find(id).label().unwrap().to_owned();
    let bell = |window: &Window| window.find("bell").label().unwrap().to_owned();
    let row = |id: usize| ("notification", id);

    update(window, cx, |window, cx| {
        assert_eq!(bell(window), "Notifications, 3 unread");
        window.click("bell", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(
            label(window, row(finished)),
            "Unread. Import from AniList finished. 1,234 added to your library. \
             2 rows couldn't be read. now"
        );
        let failed = label(window, row(failed));
        assert!(failed.contains("MyAnimeList didn't run. The service didn't answer."));
        assert!(label(window, row(full)).contains("under 1 MB."));
        window.click(("dismiss", finished), cx);
    });
    // Sai do painel, e o que está aberto continua por ler até fechar.
    update(window, cx, |window, cx| {
        assert!(window.try_find(row(finished)).is_none());
        assert!(label(window, row(failed)).starts_with("Unread."));
        assert_eq!(bell(window), "Notifications, 2 unread");
        window.press("escape", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(bell(window), "Notifications");
        window.click("bell", cx);
    });
    update(window, cx, |window, cx| {
        assert!(label(window, row(failed)).starts_with("Import from"));
        window.click("see-all", cx);
    });

    // A tela tem também o que foi dispensado, que não se dispensa de novo.
    update(window, cx, |window, cx| {
        assert!(window.try_find("see-all").is_none());
        assert!(window.try_find("count").is_none());
        assert!(window.try_find(row(finished)).is_some());
        assert!(window.try_find(("dismiss", finished)).is_none());
        assert!(window.try_find(row(1)).is_none());
        window.click(("dismiss", failed), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find(row(failed)).is_some());
        assert!(window.try_find(("dismiss", failed)).is_none());
        let down = ScrollDelta::Pixels(point(px(0.), px(-9000.)));
        window.scroll(row(failed), down, cx);
    });
    update(window, cx, |window, cx| {
        window.click("load-more", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find(row(1)).is_some());
        assert!(window.try_find("load-more").is_none());
        window.click("This instance", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find(row(full)).is_some());
        assert!(window.try_find(row(failed)).is_none());
        window.click(("dismiss", full), cx);
        window.click("bell", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find(row(60)).is_some());
    });

    // Um aviso novo aparece sozinho.
    notify("instance", "warning", "art-cache-full", "{}", 0);
    update(window, cx, |window, cx| window.press("escape", cx));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    update(window, cx, |window, _| {
        assert_eq!(bell(window), "Notifications, 1 unread");
    });
    assert_eq!(client.unread().unwrap().count, 1);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn leads_from_a_warning_to_where_it_is_solved(cx: &mut TestAppContext) {
    let dir = TempDir::new("warning");
    let (backend, client) = signed_in(&dir, cx);
    only_tmdb(&dir);
    fake_tmdb(&dir, |_| Some(json!({})));
    client.unread().unwrap();
    let warning = client.notifications(None, None).unwrap().notifications[0].id as usize;
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));

    update(window, cx, |window, cx| window.click("bell", cx));
    update(window, cx, |window, cx| {
        assert_eq!(
            window.find(("set-up", warning)).label(),
            Some("Open providers")
        );
        window.click(("set-up", warning), cx);
    });
    // Resolvida a condição, o aviso sai do sino sem ninguém o dispensar.
    update(window, cx, |window, cx| {
        assert!(window.try_find(("set-up", warning)).is_none());
        let index = provider(window, "TMDB");
        window.click(("provider", index), cx);
    });
    update(window, cx, |window, cx| {
        window.input("chave-inventada", cx);
        window.click("save-provider", cx);
    });
    update(window, cx, |window, cx| window.click("leave-settings", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "bell"), "Notifications");
        window.click("bell", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find(("notification", warning)).is_none());
        window.click("see-all", cx);
    });
    // O histórico guarda o que aconteceu, com o mesmo caminho.
    update(window, cx, |window, cx| {
        window.click(("set-up", warning), cx)
    });
    update(window, cx, |window, _| {
        assert_eq!(window.find("Providers").selected(), Some(true));
    });
    backend.close().unwrap();
}

/// Só o TMDB serve algum tipo, e ainda não tem chave.
fn only_tmdb(dir: &TempDir) {
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute(
            "DELETE FROM media_type_providers WHERE provider_slug <> 'tmdb'",
            [],
        )
        .unwrap();
}

/// A linha de um provedor, pelo começo do que ela diz.
fn provider(window: &Window, name: &str) -> usize {
    let starts = |index: usize| {
        let row = window.find(("provider", index));
        row.label().is_some_and(|label| label.starts_with(name))
    };
    (0..).find(|index| starts(*index)).unwrap()
}

#[gpui_kit::test]
fn gives_a_provider_its_key_and_takes_it_back(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = TempDir::new("providers");
    let (backend, client) = signed_in(&dir, cx);
    only_tmdb(&dir);
    let up = std::sync::Arc::new(AtomicBool::new(false));
    let answers = up.clone();
    fake_tmdb(&dir, move |_| {
        answers.load(Ordering::SeqCst).then(|| json!({}))
    });
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute(
            r#"UPDATE providers
                  SET auth = '{"style":"query-key","param":"api_key","credential":"api_key"}'
                WHERE slug = 'tmdb'"#,
            [],
        )
        .unwrap();
    client.unread().unwrap();
    let tmdb = || {
        let mut all = client.provider_settings().unwrap().into_iter();
        all.find(|one| one.slug == "tmdb").unwrap()
    };
    let label = |window: &Window, index: usize| {
        let row = window.find(("provider", index));
        row.label().unwrap().to_owned()
    };
    let key = ("credential", 0usize);
    let window = open_app(size(px(1280.), px(2000.)), &backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "bell"), "Notifications, 1 unread");
        window.click("nav-settings", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "Providers"), "Providers, 1 needs attention");
        window.click("Providers", cx);
    });
    let mut row = 0;
    update(window, cx, |window, cx| {
        row = provider(window, "TMDB");
        assert!(label(window, row).starts_with("TMDB, Missing "));
        // Sem chave também, mas ninguém o usa.
        assert!(label(window, provider(window, "IGDB")).contains(" and "));
        window.click(("provider", row), cx);
    });

    // O teste vale para o que está escrito, sem gravar.
    update(window, cx, |window, cx| {
        assert_eq!(window.find(key).placeholder(), Some("Paste your key"));
        assert!(window.try_find(("remove-credential", 0usize)).is_none());
        window.click("test-provider", cx);
    });
    update(window, cx, |window, cx| {
        let why = "TMDB needs its API key before it can be reached.";
        assert_eq!(told(window, "connection"), why);
        window.click(key, cx);
        window.input("chave-inventada", cx);
    });
    update(window, cx, |window, cx| window.click("test-provider", cx));
    update(window, cx, |window, cx| {
        assert_eq!(
            told(window, "connection"),
            "TMDB refused the request (404)."
        );
        up.store(true, Ordering::SeqCst);
        window.input("-2", cx);
    });
    // A resposta era sobre a chave de antes.
    update(window, cx, |window, cx| {
        assert!(window.try_find("connection").is_none());
        window.click("test-provider", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "connection"), "TMDB answered.");
        assert!(!tmdb().ready);
        window.click("save-provider", cx);
    });
    assert!(tmdb().ready);
    update(window, cx, |window, cx| {
        assert_eq!(label(window, row), "TMDB");
        assert_eq!(told(window, "Providers"), "Providers");
        window.click("leave-settings", cx);
    });
    // O aviso de que faltava a chave também se foi.
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "bell"), "Notifications");
        window.click("nav-settings", cx);
    });
    update(window, cx, |window, cx| window.click("Providers", cx));
    update(window, cx, |window, cx| window.click(("provider", row), cx));

    // Mexer numa opção não toca na chave, que a tela não tem como mandar de volta.
    let before = tmdb();
    let flag = before.options.iter().position(|one| one.kind == "boolean");
    let text = before.options.iter().position(|one| one.kind == "string");
    let (flag, text) = (flag.unwrap(), text.unwrap());
    update(window, cx, |window, cx| {
        assert_eq!(window.find(key).value(), Some(""));
        assert_eq!(window.find(key).placeholder(), Some("…da-2"));
        window.click(("option", flag), cx);
    });
    update(window, cx, |window, cx| {
        retype(("option", text), "pt-BR", window, cx);
    });
    let after = tmdb();
    let value = |of: &watchpile_server::api::Provider, index: usize| {
        of.option_values[&of.options[index].key].clone()
    };
    assert_eq!(value(&after, text), json!("pt-BR"));
    assert_ne!(value(&after, flag), value(&before, flag));
    assert!(after.ready);

    // Tirar a chave espera o Save, e dá para voltar atrás.
    let removal = ("remove-credential", 0usize);
    update(window, cx, |window, cx| window.click(("provider", row), cx));
    update(window, cx, |window, cx| window.click(removal, cx));
    update(window, cx, |window, cx| {
        assert_eq!(window.find(removal).label(), Some("Undo"));
        window.click(removal, cx);
    });
    update(window, cx, |window, cx| window.click("save-provider", cx));
    assert!(tmdb().ready);
    update(window, cx, |window, cx| window.click(("provider", row), cx));
    update(window, cx, |window, cx| window.click(removal, cx));
    update(window, cx, |window, cx| window.click("save-provider", cx));
    assert!(!tmdb().ready);
    update(window, cx, |window, _| {
        assert_eq!(told(window, "Providers"), "Providers, 1 needs attention");
    });
    backend.close().unwrap();
}

fn told(window: &Window, id: &'static str) -> String {
    window.find(id).label().unwrap_or_default().to_owned()
}

#[gpui_kit::test]
fn settings_take_over_the_window_and_give_it_back(cx: &mut TestAppContext) {
    let dir = TempDir::new("settings");
    let (backend, client) = signed_in(&dir, cx);
    let window = open_app(size(px(800.), px(560.)), &backend, cx);

    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("nav-library").is_none());
        assert_eq!(window.find("Account").selected(), Some(true));
        assert_eq!(told(window, "USERNAME"), "ana");
        assert_eq!(told(window, "ROLE"), "Admin");
        window.click("About", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "VERSION"), client.version().unwrap());
        window.click("leave-settings", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("nav-home").selected(), Some(true));
        window.click("nav-settings", cx);
    });
    // Reabre na primeira seção, e de lá se sai da conta.
    update(window, cx, |window, cx| {
        assert_eq!(window.find("Account").selected(), Some(true));
        window.click("log-out", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("leave-settings").is_none());
        assert!(window.find("password").visible());
    });

    // O que é do servidor só aparece para o admin.
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute("UPDATE users SET is_admin = 0", [])
        .unwrap();
    update(window, cx, |window, cx| {
        fill("ana", "senha-inventada", window, cx);
        window.press("enter", cx);
    });
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, _| {
        assert_eq!(told(window, "ROLE"), "Member");
        assert!(window.try_find("Export").is_some());
        assert!(window.try_find("Storage").is_none());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn hides_types_without_touching_the_titles(cx: &mut TestAppContext) {
    let dir = TempDir::new("preferences");
    let (backend, client) = signed_in(&dir, cx);
    add(&client, "manga", "Berserk", None);
    let types: Vec<_> = client.media_types().unwrap();
    let slugs: Vec<_> = types.iter().map(|info| info.slug.clone()).collect();
    let manga = slugs.iter().position(|slug| slug == "manga").unwrap();
    let hidden = || client.visibility().unwrap().hidden;
    let window = open(&backend, cx);

    update(window, cx, |window, cx| {
        assert!(window.try_find("chip-manga").is_some());
        window.click("nav-settings", cx);
    });
    update(window, cx, |window, cx| window.click("Preferences", cx));
    update(window, cx, |window, cx| {
        let switch = window.find(("show", manga));
        assert_eq!(switch.label(), Some("Show Manga"));
        window.click(("show", manga), cx);
    });
    assert_eq!(hidden(), ["manga"]);
    update(window, cx, |window, cx| window.click("leave-settings", cx));
    update(window, cx, |window, cx| window.click("nav-library", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("chip-manga").is_none());
        assert!(window.try_find("chip-anime").is_some());
        assert_eq!(count(window), "1 title");
        window.click("nav-settings", cx);
    });

    // Sem esperar uma pela outra, e a última que sobra não se esconde.
    update(window, cx, |window, cx| window.click("Preferences", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("last-type").is_none());
        for index in (1..slugs.len()).filter(|index| *index != manga) {
            window.click(("show", index), cx);
        }
    });
    update(window, cx, |window, cx| {
        assert_eq!(
            told(window, "last-type"),
            crate::copy::settings::preferences::LAST
        );
        assert_eq!(window.find(("show", 0usize)).disabled(), Some(true));
        window.click(("show", 0usize), cx);
    });
    assert_eq!(hidden().len(), slugs.len() - 1);
    assert!(!hidden().contains(&slugs[0]));

    // O que não se gravou volta ao que era.
    let database = rusqlite::Connection::open(dir.0.join("watchpile.db")).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER stuck BEFORE INSERT ON hidden_media_types
             BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();
    update(window, cx, |window, cx| window.click(("show", 1usize), cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("not-saved").is_some());
        assert_eq!(window.find(("show", 1usize)).checked(), Some(false));
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn takes_the_library_away_in_a_file(cx: &mut TestAppContext) {
    let dir = TempDir::new("export");
    let (backend, client) = signed_in(&dir, cx);
    add(&client, "anime", "Frieren", Some(28));
    let window = open_app(size(px(1280.), px(800.)), &backend, cx);
    let target = dir.0.join("biblioteca.csv");

    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Export", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "in-library"), "1 title in your library");
        window.click("export", cx);
    });
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    cx.run_until_parked();
    update(window, cx, |window, cx| {
        assert!(told(window, "exported").ends_with("biblioteca.csv"));
        window.click("export", cx);
    });
    assert_eq!(std::fs::read(&target).unwrap(), client.export().unwrap().1);
    assert!(
        std::fs::read_to_string(&target)
            .unwrap()
            .contains("Frieren")
    );

    // Desistir não diz nada, e pasta que não existe diz.
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    update(window, cx, |window, cx| {
        assert!(window.try_find("exported").is_none());
        assert!(window.try_find("not-exported").is_none());
        window.click("export", cx);
    });
    cx.simulate_new_path_selection(|_| Some(dir.0.join("nada/biblioteca.csv")));
    cx.run_until_parked();
    update(window, cx, |window, _| {
        assert!(window.try_find("not-exported").is_some());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn deletes_every_title_only_after_asking(cx: &mut TestAppContext) {
    let dir = TempDir::new("danger");
    let (backend, client) = signed_in(&dir, cx);
    add(&client, "anime", "Frieren", Some(28));
    add(&client, "manga", "Berserk", None);
    let left = || {
        client
            .entries(&Filters::default(), Sort::default())
            .unwrap()
            .len()
    };
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));

    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| {
        assert!(told(window, "at-stake").starts_with("Deletes 2 titles."));
        window.click("delete-library", cx);
    });
    update(window, cx, |window, cx| window.click("cancel", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("confirm-remove").is_none());
        window.click("delete-library", cx);
    });
    assert_eq!(left(), 2);
    update(window, cx, |window, cx| window.click("confirm-remove", cx));
    assert_eq!(left(), 0);
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "deleted"), "2 titles deleted.");
        assert_eq!(told(window, "at-stake"), "Your library is already empty.");
        window.click("delete-library", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("confirm-remove").is_none());
        window.click("leave-settings", cx);
    });
    update(window, cx, |window, cx| window.click("nav-library", cx));
    update(window, cx, |window, _| {
        assert_eq!(count(window), "0 titles")
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn empties_one_cache_at_a_time(cx: &mut TestAppContext) {
    let dir = TempDir::new("storage");
    let (backend, _client) = signed_in(&dir, cx);
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute_batch(
            "INSERT INTO provider_cache (provider_slug, request_key, body, expires_at, fetched_at)
             VALUES ('tmdb', 'a', printf('%.*c', 1536, 'x'), 0, 0)",
        )
        .unwrap();
    let window = open_app(size(px(1280.), px(800.)), &backend, cx);

    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Storage", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "answers"), "1 response · 1.5 kB");
        assert_eq!(told(window, "art"), "Nothing cached right now.");
        // Vazio não se esvazia.
        window.click("clear-art", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("art-freed").is_none());
        window.click("clear-answers", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(told(window, "answers-freed"), "1.5 kB freed.");
        assert_eq!(told(window, "answers"), "Nothing cached right now.");
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn lets_the_network_in_only_when_asked(cx: &mut TestAppContext) {
    use crate::copy::settings::network as copy;
    let dir = TempDir::new("network");
    let (backend, client) = signed_in(&dir, cx);
    let database = dir.0.join("watchpile.db");
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Network", cx));
    update(window, cx, |window, cx| {
        assert_eq!(window.find("allow-remote").checked(), Some(false));
        assert!(window.try_find("ADDRESS").is_none());
        assert!(window.try_find("restart").is_none());
        window.click("allow-remote", cx);
    });
    assert!(client.network().unwrap().intended_allows_remote);
    // O que se escolheu aparece, e o que vale continua sendo o de antes.
    update(window, cx, |window, cx| {
        assert_eq!(window.find("allow-remote").checked(), Some(true));
        assert_eq!(told(window, "restart"), copy::RESTART);
        assert!(window.try_find("ADDRESS").is_none());
        rusqlite::Connection::open(&database)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER stuck BEFORE UPDATE ON settings
                 BEGIN SELECT RAISE(ABORT, 'no'); END",
            )
            .unwrap();
        window.click("allow-remote", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(told(window, "not-saved"), copy::FAILED);
        assert_eq!(window.find("allow-remote").checked(), Some(true));
    });
    backend.close().unwrap();

    // `127.1` é esta máquina escrita de um jeito que não parece ser, e com ele o teste
    // não se abre à rede de verdade.
    let web = dir.0.join("web");
    std::fs::create_dir(&web).unwrap();
    std::fs::write(web.join("index.html"), "o client web").unwrap();
    let backend = Backend::start_with(|name| match name {
        "WATCHPILE_DB_PATH" => database.to_str().map(str::to_owned),
        "WATCHPILE_CLIENT_DIST_PATH" => web.to_str().map(str::to_owned),
        "WATCHPILE_HOST" => Some("127.1".to_owned()),
        "PORT" => Some("0".to_owned()),
        "LOG_LEVEL" => Some("silent".to_owned()),
        _ => None,
    })
    .unwrap();
    let client = Client::new(&backend.origin(), &backend.data_dir);
    let page = ureq::get(format!("{}/library", backend.origin())).call();
    let page = page.unwrap().into_body().read_to_string().unwrap();
    assert_eq!(page, "o client web");
    let window = open(&backend, cx);
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Network", cx));
    update(window, cx, |window, _| {
        let address = format!("http://127.1:{}", client.port());
        assert_eq!(told(window, "ADDRESS"), address);
        assert_eq!(told(window, "locked"), copy::BY_ENVIRONMENT);
        assert_eq!(window.find("allow-remote").disabled(), Some(true));
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn tells_of_a_new_version_and_where_to_get_it(cx: &mut TestAppContext) {
    use crate::copy::settings::updates as copy;
    let dir = TempDir::new("updates");
    let (backend, client) = signed_in(&dir, cx);
    only_tmdb(&dir);
    let database = rusqlite::Connection::open(dir.0.join("watchpile.db")).unwrap();
    // Conferida agora, ninguém pergunta à internet.
    let learn = |version: &str| {
        let page = "https://example.com/notas";
        database
            .execute(
                "UPDATE settings SET update_check_enabled = 1, update_latest_version = ?1,
                        update_latest_url = ?2, update_checked_at = unixepoch()",
                [version, page],
            )
            .unwrap();
    };
    learn("v98.0.0");
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));

    // Desligar esquece a versão, e o aviso dela sai do sino na hora.
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "bell"), "Notifications, 2 unread");
        window.click("nav-settings", cx);
    });
    update(window, cx, |window, cx| window.click("Updates", cx));
    update(window, cx, |window, cx| window.click("daily-check", cx));
    assert!(!client.updates().unwrap().enabled);
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "verdict"), copy::OFF);
        assert!(window.try_find("release").is_none());
        assert_eq!(window.find("check-updates").disabled(), Some(true));
        window.click("leave-settings", cx);
    });
    learn("v99.0.0");
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "bell"), "Notifications, 1 unread");
        window.click("nav-home", cx);
    });

    // Do aviso se chega aqui, e numa janela baixa a coluna rola até a seção.
    let low = open_app(size(px(800.), px(560.)), &backend, cx);
    update(low, cx, |window, cx| window.click("bell", cx));
    let notices = client.notifications(None, None).unwrap().notifications;
    let news = notices.iter().find(|one| one.kind == "update-available");
    let news = news.unwrap().id as usize;
    update(low, cx, |window, cx| {
        assert_eq!(window.find(("set-up", news)).label(), Some("Open updates"));
        window.click(("set-up", news), cx);
    });
    update(low, cx, |window, cx| {
        let (section, last) = (window.find("Updates"), window.find("About"));
        assert!(section.bounds().bottom() <= last.bounds().top());
        assert_eq!(told(window, "INSTALLED"), client.version().unwrap());
        assert_eq!(told(window, "verdict"), "Watchpile v99.0.0 is available.");
        assert_eq!(told(window, "checked"), "Last checked now.");
        window.click("release", cx);
    });
    let opened = cx.opened_url();
    assert_eq!(opened.as_deref(), Some("https://example.com/notas"));

    learn(&client.version().unwrap());
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Updates", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "verdict"), copy::NEWEST);
        assert_eq!(window.find("daily-check").checked(), Some(true));
        // O servidor recusa procurar quando está desligado, e a tela ainda não sabe.
        database
            .execute("UPDATE settings SET update_check_enabled = 0", [])
            .unwrap();
        window.click("check-updates", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "updates-error"), copy::NOT_CHECKED);
        assert_ne!(window.find("check-updates").disabled(), Some(true));
        database
            .execute_batch(
                "CREATE TRIGGER stuck BEFORE UPDATE ON settings
                 BEGIN SELECT RAISE(ABORT, 'no'); END",
            )
            .unwrap();
        window.click("daily-check", cx);
    });
    // O que não se gravou volta ao que era.
    update(window, cx, |window, _| {
        assert_eq!(told(window, "updates-error"), copy::NOT_SAVED);
        assert_eq!(window.find("daily-check").checked(), Some(true));
    });
    backend.close().unwrap();
}

/// Deixa o relógio correr até a tela dizer isto. Quem faz o trabalho é o servidor, no
/// tempo dele.
fn until(window: AnyWindowHandle, cx: &mut TestAppContext, said: impl Fn(&Window) -> bool) {
    for _ in 0..400 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let mut done = false;
        update(window, cx, |window, _| done = said(window));
        if done {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the screen never said it");
}

fn says(window: &Window, id: &'static str, text: &str) -> bool {
    let said = window.try_find(id);
    said.is_some_and(|said| said.label() == Some(text))
}

/// O app aberto na seção de importar.
fn open_import(backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open_app(size(px(1280.), px(2400.)), backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Import", cx));
    window
}

/// Escolhe este arquivo e o importa.
fn import_file(window: AnyWindowHandle, file: &Path, cx: &mut TestAppContext) {
    update(window, cx, |window, cx| window.click("pick-csv", cx));
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![file.to_owned()]));
    cx.run_until_parked();
    update(window, cx, |window, cx| window.click("import-csv", cx));
}

const CSV: &str = "media_type,title,status,progress,total,source,external_id\n";

#[gpui_kit::test]
fn brings_a_library_from_a_file(cx: &mut TestAppContext) {
    let dir = TempDir::new("import");
    let (backend, client) = signed_in(&dir, cx);
    fake_tmdb(&dir, |_| None);
    let titles = || {
        client
            .entries(&Filters::default(), Sort::default())
            .unwrap()
    };
    let write = |name: &str, content: &str| {
        let path = dir.0.join(name);
        std::fs::write(&path, content).unwrap();
        path
    };
    let window = open_import(&backend, cx);
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "csv-name"), "No file chosen");
        assert!(window.try_find("import-result").is_none());
        window.click("import-csv", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("import-error").is_none());
    });

    // O que nem chega a começar se diz na caixa do arquivo.
    let empty = write("vazio.csv", " \n");
    let heavy = dir.0.join("filme.mkv");
    let film = std::fs::File::create(&heavy).unwrap();
    film.set_len(20 * 1024 * 1024 + 1).unwrap();
    for (file, why) in [
        (&empty, "That file is empty."),
        (&heavy, "That file is too large. The limit is 20 MB."),
        (
            &dir.0.join("nada.csv"),
            "Couldn't read that file. Choose it again.",
        ),
    ] {
        import_file(window, file, cx);
        update(window, cx, |window, _| {
            assert_eq!(told(window, "import-error"), why)
        });
    }

    let list = write(
        "lista.csv",
        &format!(
            "{CSV}movie,Duna,completed,1,1,tmdb,438631\n\
             podcast,Café,watching,1,,,\n\
             movie,Heat,sonho,,,,\n\
             movie,Sicario,planned,,,,\n"
        ),
    );
    import_file(window, &list, cx);
    until(window, cx, |window| {
        window.try_find("import-result").is_some()
    });
    update(window, cx, |window, _| {
        assert_eq!(told(window, "csv-name"), "lista.csv");
        assert_eq!(told(window, "import-result"), "Last import");
        assert_eq!(told(window, "ADDED"), "2");
        assert_eq!(told(window, "CAME IN WITHOUT A MATCH"), "1");
        assert!(window.try_find("UPDATED").is_none());
        assert!(window.try_find("ALREADY IN YOUR LIBRARY").is_none());
        // Na ordem do arquivo, e não na de quem achou o problema.
        let problem = |index: usize| window.find(("problem", index)).label().unwrap().to_owned();
        assert!(problem(0).starts_with("Row 3: media_type “podcast”"));
        assert!(problem(1).starts_with("Row 4: status “sonho”"));
        assert!(window.try_find("problems-cut").is_none());
    });
    assert_eq!(titles().len(), 2);

    // De novo: a regra escolhida decide o que acontece com o que já está lá.
    let again = write(
        "de-novo.csv",
        &format!("{CSV}movie,Duna,watching,1,1,tmdb,438631\n"),
    );
    let status = || {
        let titles = titles();
        titles
            .iter()
            .find(|one| one.title == "Duna")
            .unwrap()
            .status
    };
    import_file(window, &again, cx);
    until(window, cx, |window| {
        says(window, "ALREADY IN YOUR LIBRARY", "1")
    });
    assert_eq!(status(), Status::Completed);
    update(window, cx, |window, cx| {
        assert_eq!(
            told(window, "import-rule"),
            "Nothing you already track changes."
        );
        window.click("overwrite", cx);
    });
    update(window, cx, |window, cx| {
        assert!(told(window, "import-rule").starts_with("Status and progress are replaced."));
        window.click("import-csv", cx);
    });
    until(window, cx, |window| says(window, "UPDATED", "1"));
    assert_eq!(status(), Status::Watching);

    // O que não é um CSV nosso falha, e a tela diz por quê.
    import_file(window, &write("outro.csv", "nome,nota\nDuna,9\n"), cx);
    until(window, cx, |window| {
        says(window, "import-result", "Import from Watchpile didn't run")
    });
    update(window, cx, |window, cx| {
        assert!(told(window, "import-why").starts_with("That file isn't a Watchpile CSV."));
        assert!(window.try_find("ADDED").is_none());
        window.click("clear-history", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("import-result").is_none());
        window.click("leave-settings", cx);
    });
    // A biblioteca já sabe, sem ninguém a recarregar.
    update(window, cx, |window, cx| window.click("nav-library", cx));
    update(window, cx, |window, cx| {
        assert_eq!(count(window), "2 titles");
        let unread = client.unread().unwrap().count;
        assert_eq!(
            told(window, "bell"),
            format!("Notifications, {unread} unread")
        );
        window.click("bell", cx);
    });
    let failed = client.notifications(None, None).unwrap().notifications[0].id as usize;
    update(window, cx, |window, cx| {
        let shortcut = window.find(("set-up", failed));
        assert_eq!(shortcut.label(), Some("Open import"));
        window.click(("set-up", failed), cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(window.find("Import").selected(), Some(true));
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn follows_the_artwork_of_what_came_in(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = TempDir::new("artwork");
    let (backend, _client) = signed_in(&dir, cx);
    let open = std::sync::Arc::new(AtomicBool::new(false));
    let gate = open.clone();
    let let_through = |now: bool| open.store(now, Ordering::SeqCst);
    fake_tmdb(&dir, move |_| {
        while !gate.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    });
    let list = dir.0.join("lista.csv");
    let rows = "movie,Duna,completed,1,1,tmdb,438631\nmovie,Heat,planned,,,tmdb,949\n";
    std::fs::write(&list, format!("{CSV}{rows}")).unwrap();
    let window = open_import(&backend, cx);
    update(window, cx, |window, cx| {
        assert_eq!(window.find("fill").label(), Some("Nothing missing"));
        assert_eq!(window.find("fill").disabled(), Some(true));
        window.click("refresh", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(
            told(window, "import-error"),
            "None of your titles are linked to a provider yet."
        );
    });

    import_file(window, &list, cx);
    // As obras entraram, e a arte continua sozinha.
    until(window, cx, |window| {
        says(window, "artwork", "Fetching artwork, 0 / 2")
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "reading"), "Reading your list, Done");
        assert_eq!(told(window, "ADDED"), "2");
        assert_eq!(window.find("fill").disabled(), Some(true));
        assert!(window.try_find("filling").is_none());
        window.click("stop-work", cx);
    });
    update(window, cx, |window, _| {
        assert_eq!(window.find("stop-work").label(), Some("Stopping…"));
        assert_eq!(window.find("stop-work").disabled(), Some(true));
    });
    let_through(true);
    until(window, cx, |window| window.try_find("artwork").is_none());

    // O que faltou se pede à parte, e se acompanha no lugar do botão.
    let_through(false);
    update(window, cx, |window, cx| {
        assert_eq!(window.find("fill").label(), Some("Fill in 2 titles"));
        window.click("fill", cx);
    });
    until(window, cx, |window| says(window, "filling", "0 / 2"));
    update(window, cx, |window, cx| {
        assert!(window.try_find("fill").is_none());
        assert!(window.try_find("artwork").is_none());
        window.click("stop-filling", cx);
    });
    let_through(true);
    until(window, cx, |window| window.try_find("fill").is_some());

    let_through(false);
    update(window, cx, |window, cx| window.click("refresh", cx));
    until(window, cx, |window| says(window, "refreshing", "0 / 2"));
    let_through(true);
    until(window, cx, |window| {
        says(
            window,
            "refreshed",
            "Nothing changed — your titles were already up to date.",
        )
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn one_import_at_a_time(cx: &mut TestAppContext) {
    let dir = TempDir::new("one-import");
    let (backend, client) = signed_in(&dir, cx);
    let database = rusqlite::Connection::open(dir.0.join("watchpile.db")).unwrap();
    let job = |kind: &str, status: &str, total: Option<i64>| {
        database
            .execute(
                "INSERT INTO import_jobs (user_id, kind, source, mode, status, total, processed)
                 VALUES (1, ?1, 'mal', 'skip', ?2, ?3, 3)",
                rusqlite::params![kind, status, total],
            )
            .unwrap();
    };
    let window = open_import(&backend, cx);
    // Sem chave não há o que digitar, e o caminho para ela está ali.
    update(window, cx, |window, cx| {
        assert!(window.try_find("mal").is_none());
        window.click("open-providers", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("Providers").selected(), Some(true));
        window.click("Import", cx);
    });
    let key = json!({ "credentials": { "client_id": "inventado" } });
    client.configure_provider("mal", key).unwrap();
    update(window, cx, |window, cx| window.click("Import", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("open-providers").is_none());
        assert_eq!(window.find("mal").disabled(), Some(true));
        window.click("mal-username", cx);
        window.input("  ", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("mal").disabled(), Some(true));
        window.input("ana", cx);
    });
    update(window, cx, |window, _| {
        assert_ne!(window.find("mal").disabled(), Some(true));
        assert_eq!(window.find("anilist").disabled(), Some(true));
    });

    // Outro começou enquanto se digitava.
    job("import", "running", Some(1_200));
    update(window, cx, |window, cx| window.press("enter", cx));
    update(window, cx, |window, cx| {
        assert_eq!(
            told(window, "import-error"),
            "An import is already running on this server."
        );
        assert_eq!(told(window, "reading"), "Reading your list, 3 / 1,200");
        assert_eq!(told(window, "artwork"), "Fetching artwork, Next");
        assert!(told(window, "import-busy").starts_with("Your import is still running."));
        for button in ["mal", "anilist", "import-csv"] {
            assert_eq!(window.find(button).disabled(), Some(true));
        }
        assert!(window.try_find("import-result").is_none());
        window.click("stop-work", cx);
    });
    let asked = "SELECT count(*) FROM import_jobs WHERE cancel_requested_at IS NOT NULL";
    let asked = || database.query_row(asked, [], |row| row.get::<_, i64>(0));
    assert_eq!(asked().unwrap(), 1);

    // O app fechou no meio da arte: as obras estão todas lá.
    database
        .execute("UPDATE import_jobs SET status = 'cancelled'", [])
        .unwrap();
    job("enrich", "failed", Some(10));
    until(window, cx, |window| {
        says(window, "artwork", "Fetching artwork, Stopped at 3 / 10")
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("stop-work").is_none());
        assert!(window.try_find("continue-artwork").is_some());
        assert!(window.try_find("import-busy").is_none());
        window.click("dismiss-work", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("artwork").is_none());
        assert_eq!(told(window, "import-result"), "Last import");
    });
    backend.close().unwrap();
}

/// O app aberto na seção dos tipos, sem a animação das folhas.
fn open_types(backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open_app(size(px(1280.), px(2000.)), backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Media types", cx));
    window
}

#[gpui_kit::test]
fn adds_types_from_a_template_or_from_scratch(cx: &mut TestAppContext) {
    let dir = TempDir::new("new-type");
    let (backend, client) = signed_in(&dir, cx);
    client.remove_type("game").unwrap();
    let info = |slug: &str| {
        let types = client.media_types().unwrap();
        types.into_iter().find(|info| info.slug == slug)
    };
    let templates = client.templates().unwrap();
    let game = templates.iter().position(|kept| !kept.installed).unwrap();
    let window = open_types(&backend, cx);

    update(window, cx, |window, cx| {
        assert!(window.try_find(("type", 5usize)).is_none());
        window.click("add-type", cx);
    });
    // O que já está aqui não se acrescenta de novo.
    update(window, cx, |window, cx| {
        assert!(window.try_find("type-name").is_none());
        window.click(("template", 0usize), cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("type-name").is_none());
        window.click(("template", game), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("type-name").value(), Some("Game"));
        assert_eq!(window.find("tracks-time").checked(), Some(true));
        assert!(window.try_find("add-provider").is_none());
        window.click("save-type", cx);
    });
    let made = info("game").unwrap();
    assert_eq!(made.names["pt-BR"].name, "Jogo");
    assert!(made.tracks_time && !made.counts_progress);

    update(window, cx, |window, cx| {
        assert!(window.try_find("type-name").is_none());
        assert_eq!(window.find(("type", 5usize)).label(), Some("Game"));
        window.click("add-type", cx);
    });
    update(window, cx, |window, cx| window.click("from-scratch", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "missing"), "Fill in at least one language.");
        window.input("Podcast", cx);
    });
    update(window, cx, |window, cx| {
        let half = "English needs both a name and a plural, or neither.";
        assert_eq!(told(window, "missing"), half);
        window.click("type-plural", cx);
        window.input("Podcasts", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "missing"), "Pick an icon.");
        window.press("enter", cx);
        window.click("pick-icon", cx);
    });
    update(window, cx, |window, cx| window.input("MIC", cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find("book").is_none());
        window.click("mic", cx);
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("find-icon").is_none());
        assert!(window.try_find("missing").is_none());
        window.click("counts-progress", cx);
        window.click("save-type", cx);
    });
    let made = info("podcast").unwrap();
    assert_eq!((made.icon.as_str(), made.names.len()), ("mic", 1));
    assert!(!made.counts_progress);

    // Já aparece na biblioteca.
    update(window, cx, |window, cx| window.click("leave-settings", cx));
    update(window, cx, |window, cx| window.click("nav-library", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("chip-podcast").is_some());
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn renames_a_type_in_each_language_and_deletes_it(cx: &mut TestAppContext) {
    let dir = TempDir::new("edit-type");
    let (backend, client) = signed_in(&dir, cx);
    add(&client, "movie", "Perfect Blue", None);
    // Uma língua que o produto não fala.
    rusqlite::Connection::open(dir.0.join("watchpile.db"))
        .unwrap()
        .execute_batch(
            "INSERT INTO media_type_names (media_type_id, locale, name, plural)
             SELECT id, 'es', 'Película', 'Películas' FROM media_types WHERE slug = 'movie'",
        )
        .unwrap();
    let movie = || client.media_types().unwrap().remove(0);
    let window = open_types(&backend, cx);

    update(window, cx, |window, cx| window.click(("type", 0usize), cx));
    update(window, cx, |window, cx| {
        assert_eq!(window.find("delete-type").disabled(), Some(true));
        window.click(("language", 1usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("type-name").value(), Some("Filme"));
        for id in ["type-name", "type-plural"] {
            window.click(id, cx);
            window.press("secondary-a", cx);
            window.press("backspace", cx);
        }
    });
    update(window, cx, |window, cx| {
        let label = window.find(("language", 1usize)).label().map(str::to_owned);
        assert_eq!(label.as_deref(), Some("Português, translation missing"));
        window.click(("language", 0usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("type-name").value(), Some("Movie"));
        retype("type-name", "Film", window, cx);
        window.press("enter", cx);
    });
    // A língua apagada sai, e a que o produto não fala fica.
    let saved = movie();
    assert_eq!(saved.names.keys().collect::<Vec<_>>(), ["en", "es"]);
    assert_eq!(saved.names["en"].name, "Film");
    update(window, cx, |window, cx| {
        assert_eq!(window.find(("type", 0usize)).label(), Some("Film"));
        window.click(("type", 1usize), cx);
    });

    // Sem obra nenhuma, dá para apagar.
    update(window, cx, |window, cx| window.click("delete-type", cx));
    update(window, cx, |window, _| {
        assert!(window.try_find("delete-type").is_none());
        assert!(window.try_find(("type", 5usize)).is_none());
    });
    assert_eq!(client.media_types().unwrap().len(), 5);
    backend.close().unwrap();
}

#[gpui_kit::test]
fn decides_who_answers_for_a_type(cx: &mut TestAppContext) {
    let dir = TempDir::new("type-providers");
    let (backend, client) = signed_in(&dir, cx);
    let new = json!({ "icon": "book", "names": { "en": { "name": "Novel", "plural": "Novels" } } });
    client.add_type(new).unwrap();
    let novel = || client.media_types().unwrap().pop().unwrap();
    let anilist = |window: &Window| {
        let named = |index: usize| window.find(("provider", index)).label() == Some("AniList");
        (0..).find(|index| named(*index)).unwrap()
    };
    let window = open_types(&backend, cx);

    update(window, cx, |window, cx| window.click(("type", 6usize), cx));
    update(window, cx, |window, cx| {
        assert!(window.try_find(("source", 0usize)).is_none());
        window.click("add-provider", cx);
    });
    update(window, cx, |window, cx| {
        let index = anilist(window);
        window.click(("provider", index), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find(("like", 0usize)).label(), Some("Anime"));
        assert_eq!(window.find(("like", 1usize)).label(), Some("Manga"));
        window.click(("like", 1usize), cx);
    });
    assert_eq!(novel().providers, ["anilist"]);
    // Com um só não há o que escolher.
    update(window, cx, |window, cx| {
        assert!(window.try_find("menu-back").is_none());
        assert!(window.try_find(("source", 0usize)).is_none());
        window.click("add-provider", cx);
    });
    update(window, cx, |window, cx| {
        window.click(("provider", 0usize), cx)
    });
    update(window, cx, |window, cx| window.click(("like", 0usize), cx));
    assert_eq!(novel().effective_provider, None);
    update(window, cx, |window, cx| {
        assert_eq!(window.find(("source", 0usize)).label(), Some("AniList"));
        window.click(("source", 0usize), cx);
    });
    assert_eq!(novel().effective_provider.as_deref(), Some("anilist"));

    // Quem tem obra apontando para ele não sai, e a tela diz quantas.
    let id = add(&client, "novel", "Kino", None) as i64;
    client.link(id, "anilist", "1").unwrap();
    update(window, cx, |window, cx| {
        window.click(("stop-using", 0usize), cx)
    });
    update(window, cx, |window, cx| {
        let why = told(window, "still-linked");
        assert!(why.starts_with("1 title already points at it."), "{why}");
        window.click(("stop-using", 1usize), cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("still-linked").is_none());
        assert!(window.try_find(("stop-using", 1usize)).is_none());
    });
    assert_eq!(novel().providers, ["anilist"]);
    backend.close().unwrap();
}

/// Uma linha do log, como o servidor a escreve.
fn logged(time: i64, level: i64, msg: &str, more: serde_json::Value) -> String {
    let mut line = json!({ "level": level, "time": time, "pid": 1 });
    let fields = line.as_object_mut().unwrap();
    fields.extend(more.as_object().unwrap().clone());
    fields.insert("msg".to_owned(), json!(msg));
    format!("{line}\n")
}

fn write_log(dir: &TempDir, lines: impl IntoIterator<Item = String>) {
    let file = dir.0.join("logs/watchpile.log");
    let mut file = std::fs::OpenOptions::new().append(true).open(file).unwrap();
    let text: String = lines.into_iter().collect();
    file.write_all(text.as_bytes()).unwrap();
}

/// O app aberto na seção do log.
fn open_logs(backend: &Backend, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open_app(size(px(1280.), px(800.)), backend, cx);
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Logs", cx));
    window
}

/// O que diz a linha deste lugar, se ela está à vista.
fn log_line(window: &Window, index: usize) -> Option<String> {
    let line = window.try_find(("log-line", index))?;
    Some(line.label()?.split_once(' ')?.1.to_owned())
}

#[gpui_kit::test]
fn reads_the_log_of_the_server(cx: &mut TestAppContext) {
    let dir = TempDir::new("logs");
    let (backend, client) = signed_in(&dir, cx);
    let window = open_logs(&backend, cx);
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "log-empty"), "Nothing logged yet");
        assert!(window.try_find("log-count").is_none());
        window.click("copy-log", cx);
    });
    assert!(cx.read_from_clipboard().is_none());

    // O que chega aparece sozinho.
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let now = chrono::Utc::now().timestamp_millis();
    let failure = json!({ "message": "no", "stack": "Error: no\n    at here" });
    write_log(
        &dir,
        [
            logged(
                now - DAY,
                30,
                "Yesterday",
                json!({ "req": { "path": "/api" } }),
            ),
            logged(now, 40, "Careful", json!({})),
            logged(now + 1, 50, "Broken", json!({ "err": failure })),
        ],
    );
    until(window, cx, |window| {
        says(window, "log-count", "Showing the last 3 lines")
    });
    update(window, cx, |window, cx| {
        let lines = [0, 1, 2].map(|index| log_line(window, index).unwrap());
        assert_eq!(
            lines,
            [
                "INFO Yesterday req.path=/api",
                "WARN Careful",
                "ERROR Broken"
            ]
        );
        assert!(told(window, "log-files").ends_with("keeping up to 15 MB"));
        assert!(window.try_find("load-older").is_none());
        // Ontem e hoje têm cada um o seu dia em cima, e a de hoje que vem depois não.
        let top = |index: usize| window.find(("log-line", index)).bounds();
        assert!(top(1).top() > top(0).bottom());
        assert_eq!(top(2).top(), top(1).bottom());
        window.click(("log-details", 2_usize), cx);
    });
    update(window, cx, |window, cx| {
        let details = window.find(("log-details", 2_usize));
        assert_eq!(details.expanded(), Some(true));
        window.click("copy-log", cx);
    });
    let copied = cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(copied.ends_with("ERROR Broken\n    Error: no\n    at here"));
    assert_eq!(copied.lines().count(), 5);

    // Um recorte é outra lista, e copiar leva o que se vê.
    update(window, cx, |window, cx| window.click("log-errors", cx));
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "log-count"), "Showing the last 1 line");
        assert_eq!(log_line(window, 0).unwrap(), "ERROR Broken");
        window.click("copy-log", cx);
    });
    let copied = cx.read_from_clipboard().unwrap().text().unwrap();
    assert_eq!(copied.lines().count(), 3);

    // Guardar leva tudo, com recorte ou sem.
    update(window, cx, |window, cx| window.click("save-log", cx));
    let target = dir.0.join("log.jsonl");
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    cx.run_until_parked();
    update(window, cx, |window, _| {
        assert!(told(window, "log-saved").ends_with("log.jsonl"));
    });
    let saved = std::fs::read(&target).unwrap();
    assert_eq!(saved, client.log_files().unwrap().1);
    assert_eq!(String::from_utf8(saved).unwrap().lines().count(), 3);

    // Quem sai e volta começa do fim, sem recorte.
    update(window, cx, |window, cx| window.click("Storage", cx));
    update(window, cx, |window, cx| window.click("Logs", cx));
    update(window, cx, |window, _| {
        assert_eq!(told(window, "log-count"), "Showing the last 3 lines");
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn says_when_nothing_went_wrong(cx: &mut TestAppContext) {
    let dir = TempDir::new("clean-log");
    let (backend, _) = signed_in(&dir, cx);
    write_log(&dir, [logged(1_798_000_000_000, 30, "Fine", json!({}))]);
    let window = open_logs(&backend, cx);
    for (chip, title) in [
        ("log-warnings", "No warnings or errors"),
        ("log-errors", "No errors"),
    ] {
        update(window, cx, |window, cx| window.click(chip, cx));
        update(window, cx, |window, _| {
            assert_eq!(told(window, "log-empty"), title);
        });
    }
    update(window, cx, |window, cx| window.click("log-show-all", cx));
    update(window, cx, |window, _| {
        assert_eq!(log_line(window, 0).unwrap(), "INFO Fine");
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn the_log_moves_only_for_who_is_at_its_end(cx: &mut TestAppContext) {
    let dir = TempDir::new("long-log");
    let (backend, _) = signed_in(&dir, cx);
    let start = chrono::Utc::now().timestamp_millis() - 10_000;
    let line = |index: i64| logged(start + index, 30, &format!("Line {index}"), json!({}));
    write_log(&dir, (0..1_200).map(line));
    let window = open_logs(&backend, cx);
    let at = |window: &Window, index: usize| {
        let line = window.find(("log-line", index));
        (log_line(window, index).unwrap(), line.bounds().top())
    };

    // No fim, a caixa acompanha.
    update(window, cx, |window, _| {
        assert_eq!(told(window, "log-count"), "Showing the last 1,000 lines");
        assert_eq!(at(window, 999).0, "INFO Line 1199");
    });
    write_log(&dir, [line(1_200)]);
    until(window, cx, |window| log_line(window, 1_000).is_some());
    update(window, cx, |window, cx| {
        assert!(window.try_find("log-unseen").is_none());
        let up = ScrollDelta::Pixels(point(px(0.), px(200.)));
        window.scroll(("log-line", 1_000_usize), up, cx);
    });

    // Longe dele, o que se lê fica onde estava.
    let mut before = None;
    update(window, cx, |window, _| {
        assert!(log_line(window, 1_000).is_none());
        before = Some(at(window, 985));
    });
    write_log(&dir, [line(1_201), line(1_202)]);
    until(window, cx, |window| {
        says(window, "log-unseen", "2 new lines ↓")
    });
    update(window, cx, |window, cx| {
        assert_eq!(Some(at(window, 985)), before);
        window.click("load-older", cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "log-count"), "Showing the last 1,203 lines");
        assert!(window.try_find("load-older").is_none());
        assert_eq!(Some(at(window, 1_185)), before);
        window.click("log-unseen", cx);
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("log-unseen").is_none());
        assert_eq!(at(window, 1_202).0, "INFO Line 1202");
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn a_big_log_downloads_whole(cx: &mut TestAppContext) {
    let dir = TempDir::new("big-log");
    let (backend, client) = signed_in(&dir, cx);
    let big = "a".repeat(11 * 1024 * 1024);
    write_log(&dir, [logged(1_798_000_000_000, 30, &big, json!({}))]);
    assert!(client.log_files().unwrap().1.len() > big.len());
    backend.close().unwrap();
}

#[gpui_kit::test]
fn the_sidebar_gives_its_room_to_the_library(cx: &mut TestAppContext) {
    let dir = TempDir::new("sidebar");
    let (backend, client) = signed_in(&dir, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let pile = client.create_pile("Conforto").unwrap().id;
    client.edit_pile(pile, json!({ "pinned": true })).unwrap();
    let titles: Vec<usize> = (0..12)
        .map(|at| add(&client, "movie", &format!("Title {at}"), None))
        .collect();
    let first_row = move |window: &Window| {
        let top = titles
            .iter()
            .filter_map(|id| window.try_find(("entry", *id)))
            .map(|card| card.bounds().top())
            .reduce(Pixels::min)
            .unwrap();
        titles
            .iter()
            .filter_map(|id| window.try_find(("entry", *id)))
            .filter(|card| card.bounds().top() == top)
            .count()
    };
    // A alça fica no meio da borda.
    let edge = |window: &Window| window.find("collapse-sidebar").bounds().center().x;
    let at = size(px(1100.), px(800.));
    let window = open_at(at, &backend, cx);
    let mut before = 0;
    update(window, cx, |window, cx| {
        before = first_row(window);
        assert_eq!(edge(window), px(240.));
        assert_eq!(
            window.find("collapse-sidebar").label(),
            Some("Collapse sidebar")
        );
        window.click("collapse-sidebar", cx);
    });

    let rail = |window: &Window| {
        assert_eq!(edge(window), px(64.));
        assert_eq!(
            window.find("collapse-sidebar").label(),
            Some("Expand sidebar")
        );
        // Sem o nome à vista, ele continua dito a quem não vê a tela.
        assert_eq!(window.find("nav-library").label(), Some("Library"));
        assert_eq!(
            window.find(("pinned", pile as usize)).label(),
            Some("Conforto")
        );
        // O sino passa para cima da conta, que não sai do lugar.
        let bell = window.find("bell").bounds();
        assert!(bell.bottom() <= window.find("account").bounds().top());
    };
    update(window, cx, |window, cx| {
        rail(window);
        assert_eq!(window.find("nav-library").selected(), Some(true));
        assert_eq!(first_row(window), before + 1);
        window.click(("pinned", pile as usize), cx);
    });
    update(window, cx, |window, cx| {
        assert_eq!(window.find("pile-title").label(), Some("Conforto"));
        window.click("nav-settings", cx);
    });
    // As configurações têm a coluna delas, e a barra volta como estava.
    update(window, cx, |window, cx| {
        assert!(window.try_find("collapse-sidebar").is_none());
        window.click("leave-settings", cx);
    });
    update(window, cx, |window, _| rail(window));

    // A escolha é deste computador, e vale na próxima vez que ele abrir.
    let again = open_at(at, &backend, cx);
    update(again, cx, |window, cx| {
        rail(window);
        window.click("collapse-sidebar", cx);
    });
    update(again, cx, |window, _| {
        assert_eq!(edge(window), px(240.));
    });
    assert!(!crate::prefs::Prefs::load(&client.data_dir).sidebar_collapsed);
    backend.close().unwrap();
}

/// Um feed falso do GitHub e um servidor de arquivo que segura a segunda metade até ser
/// liberado, para conferir a barra, o polling e a troca de estado na tela.
struct FakeRelease {
    feed: String,
    assets: std::sync::Arc<std::sync::Mutex<serde_json::Value>>,
    release_rest: std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>>,
}

impl FakeRelease {
    fn start(first: &'static [u8], second: &'static [u8], with_length: bool) -> Self {
        use std::io::Read as _;
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex, mpsc};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let named = |name: &str| {
            json!({
                "name": name,
                "browser_download_url": format!("http://{at}/file"),
            })
        };
        let all_assets = json!([
            named("W-arm64.dmg"),
            named("W-x64.dmg"),
            named("W-arm64.exe"),
            named("W-x64.exe"),
            named("W-arm64.AppImage"),
            named("W-x64.AppImage"),
        ]);
        let assets = Arc::new(Mutex::new(all_assets));
        let release_rest: Arc<Mutex<Option<mpsc::Sender<()>>>> = Arc::new(Mutex::new(None));
        let (assets_bg, rest_bg) = (Arc::clone(&assets), Arc::clone(&release_rest));
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("GET /releases") {
                    let body = json!([{
                        "tag_name": "v99.0.0",
                        "html_url": "https://example.com/v99",
                        "assets": *assets_bg.lock().unwrap(),
                    }])
                    .to_string();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body.as_bytes());
                } else if req.starts_with("GET /file") {
                    let (tx, rx) = mpsc::channel();
                    *rest_bg.lock().unwrap() = Some(tx);
                    let len = first.len() + second.len();
                    let head = if with_length {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                        )
                    } else {
                        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_owned()
                    };
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(first);
                    let _ = stream.flush();
                    std::thread::spawn(move || {
                        if rx.recv_timeout(Duration::from_secs(10)).is_ok() {
                            let _ = stream.write_all(second);
                            let _ = stream.flush();
                        }
                    });
                }
            }
        });
        Self {
            feed: format!("http://{at}/releases"),
            assets,
            release_rest,
        }
    }

    fn finish_file(&self) {
        for _ in 0..200 {
            if let Some(tx) = self.release_rest.lock().unwrap().take() {
                let _ = tx.send(());
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("file download never started");
    }
}

fn signed_in_with_updates(
    dir: &TempDir,
    feed: String,
    installer: Option<watchpile_server::api::Installer>,
    cx: &mut TestAppContext,
) -> (Backend, Client) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
    });
    let database = dir.0.join("watchpile.db");
    let backend = Backend::start_configured(
        |name| match name {
            "WATCHPILE_DB_PATH" => database.to_str().map(str::to_owned),
            "LOG_LEVEL" => Some("silent".to_owned()),
            _ => None,
        },
        |config| {
            config.update_feed = feed;
            config.installer = installer;
        },
    )
    .unwrap();
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute(
            "UPDATE settings SET update_check_enabled = 1, update_latest_version = 'v99.0.0',
                    update_latest_url = 'https://example.com/v99', update_checked_at = unixepoch()",
            [],
        )
        .unwrap();
    let client = Client::new(&backend.origin(), &backend.data_dir);
    client
        .create_admin(&Credentials {
            username: "ana".into(),
            password: "senha-inventada".into(),
        })
        .unwrap();
    let types = client.media_types().unwrap();
    let keep: Vec<_> = types.into_iter().map(|info| info.slug).collect();
    client.configure("en", &keep).unwrap();
    (backend, client)
}

#[gpui_kit::test]
fn downloads_and_installs_a_newer_version(cx: &mut TestAppContext) {
    use watchpile_server::api::Installer;
    let dir = TempDir::new("update-install");
    let fake = FakeRelease::start(b"hello", b"world", true);
    let (applied_tx, applied_rx) = std::sync::mpsc::channel();
    let hint = "Watchpile will close and reopen.";
    let installer = Installer::new(hint, move |file| {
        applied_tx.send(std::fs::read(file)?).ok();
        Ok(())
    });
    let (backend, _client) = signed_in_with_updates(&dir, fake.feed.clone(), Some(installer), cx);
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Updates", cx));

    // Estado inicial: botão de baixar, dica da plataforma vinda do servidor e link das notas.
    update(window, cx, |window, cx| {
        assert_eq!(told(window, "verdict"), "Watchpile v99.0.0 is available.");
        assert_eq!(told(window, "install-hint"), hint);
        assert!(window.try_find("install-update").is_none());
        assert_ne!(window.find("download-update").disabled(), Some(true));
        window.click("release", cx);
    });
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/v99"));

    // Baixando: a barra mostra a porcentagem, o texto diz os dois tamanhos, e os outros
    // controles da seção não somem.
    update(window, cx, |window, cx| window.click("download-update", cx));
    until(window, cx, |window| {
        says(window, "download-progress", "5 bytes of 10 bytes")
    });
    update(window, cx, |window, _| {
        let bar = window.find("download-bar");
        assert_eq!(bar.role(), Some(Role::ProgressIndicator));
        assert_eq!(bar.numeric_value(), Some(50.));
        assert!(window.try_find("download-update").is_none());
        assert!(window.try_find("install-update").is_none());
        assert!(window.try_find("check-updates").is_some());
        assert!(window.try_find("daily-check").is_some());
    });

    // Terminando o download: aparece o botão de instalar e a barra some.
    fake.finish_file();
    until(window, cx, |window| {
        window.try_find("install-update").is_some()
    });
    update(window, cx, |window, cx| {
        assert!(window.try_find("download-bar").is_none());
        assert_eq!(told(window, "install-hint"), hint);
        window.click("install-update", cx);
    });
    let installed = applied_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(installed, b"helloworld");
    // Depois de aceitar a instalação o botão fica travado até o app fechar.
    update(window, cx, |window, _| {
        assert_eq!(window.find("install-update").disabled(), Some(true));
    });
    backend.close().unwrap();
}

#[gpui_kit::test]
fn explains_download_failures_and_recovers_from_a_missing_installer(cx: &mut TestAppContext) {
    use crate::copy::settings::updates as copy;
    use watchpile_server::api::{DownloadFailure, Installer};
    let dir = TempDir::new("update-failures");
    let fake = FakeRelease::start(b"hello", b"world", false);
    // Primeiro sem arquivo para esta máquina.
    let saved_assets = std::mem::replace(&mut *fake.assets.lock().unwrap(), json!([]));
    let installer = Installer::new("Close and reopen.", |_| Ok(()));
    let (backend, _client) = signed_in_with_updates(&dir, fake.feed.clone(), Some(installer), cx);
    let window = open(&backend, cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    update(window, cx, |window, cx| window.click("nav-settings", cx));
    update(window, cx, |window, cx| window.click("Updates", cx));

    update(window, cx, |window, cx| window.click("download-update", cx));
    until(window, cx, |window| {
        says(
            window,
            "download-error",
            copy::failed(Some(DownloadFailure::NoAsset)),
        )
    });
    update(window, cx, |window, _| {
        assert!(window.try_find("download-update").is_some());
        assert!(window.try_find("release").is_some());
    });

    // Agora com arquivo, mas sem Content-Length: barra indeterminada e só o quanto já veio.
    *fake.assets.lock().unwrap() = saved_assets;
    update(window, cx, |window, cx| window.click("download-update", cx));
    until(window, cx, |window| {
        says(window, "download-progress", "5 bytes downloaded")
    });
    update(window, cx, |window, _| {
        let bar = window.find("download-bar");
        assert_eq!(bar.role(), Some(Role::ProgressIndicator));
        assert_eq!(bar.numeric_value(), None);
    });

    fake.finish_file();
    until(window, cx, |window| {
        window.try_find("install-update").is_some()
    });

    // Se o instalador sumiu do disco antes do clique, avisa e volta a oferecer o download.
    std::fs::remove_dir_all(dir.0.join("updates")).unwrap();
    update(window, cx, |window, cx| window.click("install-update", cx));
    update(window, cx, |window, _| {
        assert_eq!(told(window, "updates-error"), copy::NOT_INSTALLED);
        assert!(window.try_find("install-update").is_none());
        assert!(window.try_find("download-update").is_some());
    });
    backend.close().unwrap();
}
