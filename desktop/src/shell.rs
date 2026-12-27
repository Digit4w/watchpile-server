//! O que fica em volta das telas: a navegação e a conta.
use crate::assets::icon;
use crate::client::Client;
use crate::copy::{account, app, nav};
use crate::library::{Library, SignedOut};
use crate::theme::{ActivePalette as _, RADIUS_MD};
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use watchpile_server::api::User;

pub const SIDEBAR: Pixels = px(240.);

pub struct LoggedOut;

pub struct Shell {
    client: Client,
    user: User,
    library: Entity<Library>,
    _signed_out: Subscription,
}

impl EventEmitter<LoggedOut> for Shell {}

impl Shell {
    pub fn new(client: Client, user: User, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = cx.new(|cx| Library::new(client.clone(), window, cx));
        let signed_out = cx.subscribe(&library, |_, _, _: &SignedOut, cx| cx.emit(LoggedOut));
        Self {
            client,
            user,
            library,
            _signed_out: signed_out,
        }
    }

    fn log_out(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let leaving = cx.background_spawn(async move { client.log_out() });
        cx.spawn(async move |this, cx| {
            if leaving.await.is_ok() {
                this.update(cx, |_, cx| cx.emit(LoggedOut)).ok();
            }
        })
        .detach();
    }

    fn account(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let shell = cx.entity();
        let role = if self.user.is_admin {
            account::ADMIN
        } else {
            account::MEMBER
        };
        let initial = self.user.username.chars().next();
        let line = |size: f32, color: Hsla, text: String| {
            div()
                .truncate()
                .text_size(px(size))
                .line_height(px(size + 6.))
                .text_color(color)
                .child(text)
        };
        Button::new("account")
            .ghost()
            .w_full()
            .h(px(52.))
            .px_2()
            .accessibility_label(account::MENU)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size_8()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(palette.raised)
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .children(initial.map(|letter| letter.to_uppercase().to_string())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(line(14., palette.ink, self.user.username.clone()))
                            .child(line(12., palette.faint, role.to_owned())),
                    )
                    .child(icon("icons/chevrons-up-down.svg", 14., palette.faint)),
            )
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                let shell = shell.clone();
                menu.min_w(px(208.)).item(
                    PopupMenuItem::new(account::LOG_OUT)
                        .icon(Icon::empty().path("log-out.svg"))
                        .on_click(move |_, _, cx| shell.update(cx, |this, cx| this.log_out(cx))),
                )
            })
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .w(SIDEBAR)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .p_4()
            .border_r_1()
            .border_color(palette.line)
            .bg(palette.card)
            .child(
                div()
                    .mb_8()
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon("brand.svg", 22., palette.accent))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(app::NAME),
                    ),
            )
            // Só entra aqui o destino que já existe neste app.
            .child(
                div()
                    .id("nav-library")
                    .role(Role::Link)
                    .aria_label(nav::LIBRARY)
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(RADIUS_MD)
                    .bg(palette.ink)
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.surface)
                    .child(icon("library.svg", 18., palette.surface))
                    .child(nav::LIBRARY)
                    .test_support(),
            )
            .child(div().flex_1())
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(palette.line)
                    .child(self.account(cx)),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .child(self.sidebar(cx))
            .child(div().flex_1().min_w_0().child(self.library.clone()))
    }
}
