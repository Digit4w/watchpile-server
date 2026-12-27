//! O sino, e o painel com os avisos recentes. O número é o do que não foi visto, e a cor é
//! a da pior entre elas.
use super::Event;
use super::row::{On, row};
use crate::assets::icon;
use crate::client::{Client, Failure};
use crate::copy::{error, notifications as copy};
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::pressable;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::*;
use std::time::Duration;
use watchpile_server::api::{Notification, Unread};

/// O que há para avisar muda sem ninguém tocar no app.
const EVERY: Duration = Duration::from_secs(60);
const WIDTH: Pixels = px(352.);
const LIST: Pixels = px(416.);
/// O que há em cima e embaixo da lista, contando o sino.
const AROUND: Pixels = px(176.);

pub struct Bell {
    client: Client,
    unread: Unread,
    /// `None` até a primeira resposta.
    recent: Option<Vec<Notification>>,
    failed: bool,
    open: bool,
    /// O painel, para onde o foco vai quando some a linha que o tinha.
    panel: FocusHandle,
    loading: Task<()>,
    counting: Task<()>,
    _watching: Task<()>,
    _focus: Subscription,
}

impl EventEmitter<Event> for Bell {}

impl Bell {
    pub fn new(client: Client, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let watching = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |this, cx| this.count(cx)).is_err() {
                    return;
                }
            }
        });
        let mut this = Self {
            client,
            unread: Unread::default(),
            recent: None,
            failed: false,
            open: false,
            panel: cx.focus_handle(),
            loading: Task::ready(()),
            counting: Task::ready(()),
            _watching: watching,
            // Quem volta para o app costuma ter acabado de mudar alguma coisa.
            _focus: cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.count(cx);
                }
            }),
        };
        this.count(cx);
        this
    }

    pub fn unread(&self) -> i64 {
        self.unread.count
    }

    /// Sem resposta fica o número que já estava.
    pub fn count(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.unread() });
        self.counting = cx.spawn(async move |this, cx| {
            let unread = asking.await;
            this.update(cx, |this, cx| match unread {
                Ok(unread) => {
                    this.unread = unread;
                    cx.notify();
                }
                Err(failure) => signed_out(&failure, cx),
            })
            .ok();
        });
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.recent_notifications() });
        self.failed = false;
        self.loading = cx.spawn(async move |this, cx| {
            let page = asking.await;
            this.update(cx, |this, cx| {
                match page {
                    Ok(page) => this.recent = Some(page.notifications),
                    Err(failure) => {
                        this.failed = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            self.load(cx);
            self.count(cx);
        } else {
            self.mark_shown(cx);
        }
        cx.notify();
    }

    /// O que o painel mostrou foi visto. Só ao fechar: antes disso o ponto é a marca de
    /// onde a pessoa parou.
    fn mark_shown(&mut self, cx: &mut Context<Self>) {
        let shown = self.recent.iter().flatten();
        let ids: Vec<_> = shown.filter(|one| !one.read).map(|one| one.id).collect();
        if ids.is_empty() {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let (unread, ids) = cx
                .background_spawn(async move { (client.mark_read(&ids), ids) })
                .await;
            this.update(cx, |this, cx| match unread {
                Ok(unread) => {
                    // Uma contagem que ainda vem é de antes disto.
                    this.counting = Task::ready(());
                    this.unread = unread;
                    for one in this.recent.iter_mut().flatten() {
                        one.read |= ids.contains(&one.id);
                    }
                    cx.emit(Event::Read(ids));
                    cx.notify();
                }
                Err(failure) => signed_out(&failure, cx),
            })
            .ok();
        })
        .detach();
    }

    fn dismiss(&self, id: i64, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let dismissing = cx.background_spawn(async move { client.dismiss(id) });
        cx.spawn(async move |this, cx| {
            let dismissed = dismissing.await;
            this.update(cx, |this, cx| match dismissed {
                Ok(()) => {
                    this.forget(id, cx);
                    cx.emit(Event::Dismissed(id));
                }
                // Já não estava lá, ou não deu: a lista diz qual dos dois.
                Err(failure) => {
                    signed_out(&failure, cx);
                    this.load(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Esta foi dispensada.
    pub fn forget(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(recent) = &mut self.recent {
            recent.retain(|one| one.id != id);
        }
        self.count(cx);
        cx.notify();
    }

    fn badge(&self, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let (back, front) = match self.unread.severity.as_deref() {
            Some("danger") => (palette.danger, palette.danger_ink),
            Some("warning") => (palette.warning, palette.surface),
            _ => (palette.ink, palette.surface),
        };
        let count = match self.unread.count {
            0 => return None,
            count @ 1..=9 => count.to_string(),
            _ => "9+".to_owned(),
        };
        Some(
            div()
                .absolute()
                .top_0p5()
                .right_0p5()
                .h_4()
                .min_w_4()
                .px_1()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(back)
                .text_size(px(10.))
                .line_height(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(front)
                .child(count),
        )
    }

    fn panel(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        div()
            .track_focus(&self.panel)
            .child(
                div()
                    .h_11()
                    .flex()
                    .items_center()
                    .px_4()
                    .border_b_1()
                    .border_color(palette.line)
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(copy::TITLE),
            )
            .child(self.recent(window, cx))
            // Fica mesmo com o painel vazio: o que foi dispensado está do outro lado.
            .child(
                div().p_1().border_t_1().border_color(palette.line).child(
                    pressable("see-all", copy::SEE_ALL, true, cx)
                        .role(Role::Link)
                        .h_9()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_MD)
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.muted)
                        .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                        .child(copy::SEE_ALL)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_open(false, cx);
                            cx.emit(Event::SeeAll);
                        })),
                ),
            )
    }

    fn recent(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(recent) = &self.recent else {
            return if self.failed {
                let again = Button::new("notices-again")
                    .outline()
                    .label(error::RETRY)
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx)));
                said(copy::BROKEN, cx).child(again).into_any_element()
            } else {
                div().h(px(96.)).into_any_element()
            };
        };
        if recent.is_empty() {
            return said(copy::EMPTY, cx).into_any_element();
        }
        let rows = recent.iter().map(|one| {
            let id = one.id;
            let dismiss = cx.listener(move |this, _, window, cx| {
                window.focus(&this.panel, cx);
                this.dismiss(id, cx);
            });
            let bell = cx.entity();
            let set_up = move |section, _: &mut Window, cx: &mut App| {
                bell.update(cx, |this, cx| {
                    this.set_open(false, cx);
                    cx.emit(Event::SetUp(section));
                });
            };
            row(one, On::Panel, set_up, dismiss, cx)
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("recent")
            .max_h(LIST.min(window.viewport_size().height - AROUND))
            .overflow_y_scroll()
            .p_1()
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element()
    }
}

/// O painel sem o que listar.
fn said((title, body): (&'static str, &'static str), cx: &App) -> Div {
    div()
        .px_6()
        .py_10()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .text_center()
        .text_size(px(14.))
        .child(
            div()
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(div().mt_1().text_color(cx.palette().muted).child(body)),
        )
}

pub fn signed_out<V: EventEmitter<Event>>(failure: &Failure, cx: &mut Context<V>) {
    if matches!(failure, Failure::Refused(401)) {
        cx.emit(Event::SignedOut);
    }
}

impl Render for Bell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (bell, content) = (cx.entity(), cx.entity());
        let trigger = Button::new("bell")
            .ghost()
            .size_10()
            .p_0()
            .accessibility_label(copy::bell(self.unread.count))
            .child(
                div()
                    .relative()
                    .size_10()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/bell.svg", 18., palette.muted))
                    .children(self.badge(cx)),
            );
        Popover::new("notices")
            .anchor(Anchor::BottomLeft)
            .trigger(trigger)
            .open(self.open)
            .on_open_change(move |open, _, cx| {
                bell.update(cx, |this, cx| this.set_open(*open, cx));
            })
            .w(WIDTH)
            .p_0()
            .content(move |_, window, cx| content.update(cx, |this, cx| this.panel(window, cx)))
    }
}
