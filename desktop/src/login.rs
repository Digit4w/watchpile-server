//! Entrar, ou criar a primeira conta de uma instalação nova.
use crate::assets::icon;
use crate::client::{Client, Failure};
use crate::copy::login as copy;
use crate::theme::{ActivePalette as _, RADIUS_LG, RADIUS_MD};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Credentials, User};

const PASSWORD_MIN: usize = 8;

pub struct LoggedIn(pub User);

pub struct Login {
    client: Client,
    first_run: bool,
    username: Entity<InputState>,
    password: Entity<InputState>,
    sending: bool,
    error: Option<&'static str>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<LoggedIn> for Login {}

impl Login {
    pub fn new(
        client: Client,
        first_run: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let username = cx.new(|cx| InputState::new(window, cx));
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        username.update(cx, |input, cx| input.focus(window, cx));
        let subscriptions = [&username, &password]
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.submit(window, cx);
                    }
                })
            })
            .into();
        Self {
            client,
            first_run,
            username,
            password,
            sending: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        let username = self.username.read(cx).value().to_string();
        let password = self.password.read(cx).unmask_value().to_string();
        // A conta é em UTF-16, como a do servidor.
        let enough = if self.first_run { PASSWORD_MIN } else { 1 };
        let missing = if username.is_empty() {
            Some(&self.username)
        } else if password.encode_utf16().count() < enough {
            Some(&self.password)
        } else {
            None
        };
        if let Some(field) = missing {
            field.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let credentials = Credentials { username, password };
        self.sending = true;
        self.error = None;
        cx.notify();
        let (client, first_run) = (self.client.clone(), self.first_run);
        let entering = cx.background_spawn(async move {
            if first_run {
                client.create_admin(&credentials)
            } else {
                client.log_in(&credentials)
            }
        });
        cx.spawn(async move |this, cx| {
            let entered = entering.await;
            this.update(cx, |this, cx| {
                this.sending = false;
                match entered {
                    Ok(user) => cx.emit(LoggedIn(user)),
                    // 400 é a senha curta demais para ser de alguém.
                    Err(Failure::Refused(400 | 401)) => this.error = Some(copy::INVALID),
                    Err(_) => this.error = Some(copy::BROKEN),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Login {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let text = if self.first_run {
            copy::SET_UP
        } else {
            copy::LOG_IN
        };
        let field = |id: &'static str, label: &'static str, input: Input| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.muted)
                .child(label)
                .child(input.id(id).aria_label(label))
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(384.))
                    .p_8()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(palette.line)
                    .bg(palette.card)
                    .child(
                        div()
                            .mb_4()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_3()
                            .text_center()
                            .child(icon("brand.svg", 40., palette.accent))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(text.title),
                            )
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(palette.muted)
                                    .child(text.subtitle),
                            ),
                    )
                    .children(self.error.map(|error| {
                        div()
                            .id("error")
                            .role(Role::Alert)
                            .aria_label(error)
                            .px_3()
                            .py_2()
                            .rounded(RADIUS_MD)
                            .border_1()
                            .border_color(palette.danger.opacity(0.3))
                            .bg(palette.danger.opacity(0.1))
                            .text_size(px(14.))
                            .text_color(palette.danger)
                            .child(error)
                            .test_support()
                    }))
                    .child(field(
                        "username",
                        copy::USERNAME,
                        Input::new(&self.username),
                    ))
                    .child(field(
                        "password",
                        copy::PASSWORD,
                        Input::new(&self.password).mask_toggle(),
                    ))
                    .when(self.first_run, |this| {
                        this.child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.faint)
                                .child(copy::PASSWORD_HINT),
                        )
                    })
                    .child(
                        Button::new("submit")
                            .primary()
                            .large()
                            .label(text.submit)
                            .loading(self.sending)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            )
    }
}
