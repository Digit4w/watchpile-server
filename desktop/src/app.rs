//! A janela: decide entre entrar e o app, a partir do que o servidor responde.
use crate::client::{Client, Failure, Result};
use crate::copy::app as copy;
use crate::login::{LoggedIn, Login};
use crate::setup::{Done, Setup};
use crate::shell::{LoggedOut, Shell};
use crate::theme::ActivePalette as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use watchpile_server::api::{User, setup::Step};

enum Screen {
    /// O servidor está no mesmo processo: dura milissegundos, e não pede aviso.
    Loading,
    Failed(String),
    Login(Entity<Login>, #[expect(dead_code)] Subscription),
    /// O que falta da instalação, e só quem é admin responde.
    Setup(Entity<Setup>, #[expect(dead_code)] Subscription),
    App(Entity<Shell>, #[expect(dead_code)] Subscription),
}

pub struct Watchpile {
    client: Client,
    screen: Screen,
}

impl Watchpile {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            client,
            screen: Screen::Loading,
        };
        this.open(window, cx);
        this
    }

    /// O que mostrar a quem acabou de abrir, ou de sair.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking =
            cx.background_spawn(async move { Ok((client.setup_status()?.pending, client.me()?)) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = asking.await;
            this.update_in(cx, |this, window, cx| this.show(answer, window, cx))
                .ok();
        })
        .detach();
    }

    fn show(
        &mut self,
        answer: Result<(Option<Step>, Option<User>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok((Some(Step::Instance), Some(user))) if user.is_admin => {
                let client = self.client.clone();
                let setup = cx.new(|cx| Setup::new(client, cx));
                let done = cx.subscribe_in(&setup, window, |this, _, _: &Done, window, cx| {
                    this.open(window, cx);
                });
                self.screen = Screen::Setup(setup, done);
            }
            Ok((_, Some(user))) => self.enter(user, window, cx),
            Ok((pending, None)) => {
                let client = self.client.clone();
                let first_run = pending == Some(Step::Account);
                let login = cx.new(|cx| Login::new(client, first_run, window, cx));
                let entered =
                    cx.subscribe_in(&login, window, |this, _, _: &LoggedIn, window, cx| {
                        this.open(window, cx);
                    });
                self.screen = Screen::Login(login, entered);
            }
            Err(failure) => {
                self.screen = Screen::Failed(match failure {
                    Failure::Refused(status) => format!("The server answered {status}."),
                    Failure::InUse(_) => "The server answered 409.".to_owned(),
                    Failure::Unavailable(reason) => format!("The server answered {reason:?}."),
                    Failure::Unsearchable(refusal) => refusal.message,
                    Failure::Broken(error) => format!("{error:#}"),
                });
            }
        }
        cx.notify();
    }

    fn enter(&mut self, user: User, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let shell = cx.new(|cx| Shell::new(client, user, window, cx));
        let left = cx.subscribe_in(&shell, window, |this, _, _: &LoggedOut, window, cx| {
            this.open(window, cx);
        });
        self.screen = Screen::App(shell, left);
        cx.notify();
    }
}

impl Render for Watchpile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = page(cx);
        match &self.screen {
            Screen::Loading => page,
            Screen::Failed(reason) => page.child(failure(reason, cx)),
            Screen::Login(login, _) => page.child(login.clone()),
            Screen::Setup(setup, _) => page.child(setup.clone()),
            Screen::App(shell, _) => page.child(shell.clone()),
        }
    }
}

/// A janela de quando o servidor nem subiu: banco ilegível, pasta sem permissão.
pub struct Broken(pub String);

impl Render for Broken {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page(cx).child(failure(&self.0, cx))
    }
}

fn page(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .size_full()
        .bg(palette.surface)
        .text_color(palette.ink)
        .font_family(cx.theme().font_family.clone())
}

fn failure(reason: &str, cx: &App) -> impl IntoElement {
    div()
        .p_8()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(copy::FAILED),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(cx.palette().muted)
                .child(reason.to_owned()),
        )
}
