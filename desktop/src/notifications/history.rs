//! `/notifications`: tudo o que o sino já avisou, com o que foi dispensado. Chega-se aqui
//! pelo painel, e por isso ela não está na navegação.
use super::bell::{Bell, signed_out};
use super::row::{On, row};
use super::{Age, Event};
use crate::client::Client;
use crate::copy::{error, notifications as copy};
use crate::theme::{ActivePalette as _, RADIUS_SM};
use crate::widgets::{chip, notice, patiently};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Audience, Notification, Notifications};

const PADDING: Pixels = px(32.);
const AUDIENCES: [Option<Audience>; 3] = [None, Some(Audience::User), Some(Audience::Instance)];

pub struct Notices {
    client: Client,
    bell: Entity<Bell>,
    is_admin: bool,
    audience: Option<Audience>,
    /// Fica na tela enquanto a próxima não chega.
    shown: Option<Notifications>,
    failed: bool,
    skeleton: bool,
    scroll: ScrollHandle,
    loading: Task<()>,
    /// As mais antigas estão a caminho.
    more: Option<Task<()>>,
    _bell: [Subscription; 2],
}

impl EventEmitter<Event> for Notices {}

impl Notices {
    pub fn new(client: Client, bell: Entity<Bell>, is_admin: bool, cx: &mut Context<Self>) -> Self {
        let listening = [
            cx.observe(&bell, |_, _, cx| cx.notify()),
            cx.subscribe(&bell, |this, _, event, cx| {
                this.each(cx, |one| match event {
                    Event::Read(ids) => one.read |= ids.contains(&one.id),
                    Event::Dismissed(id) => one.dismissed |= one.id == *id,
                    Event::SeeAll | Event::SetUp(_) | Event::SignedOut => {}
                });
            }),
        ];
        Self {
            client,
            bell,
            is_admin,
            audience: None,
            shown: None,
            failed: false,
            skeleton: false,
            scroll: ScrollHandle::new(),
            loading: Task::ready(()),
            more: None,
            _bell: listening,
        }
    }

    /// Muda o que as linhas dizem, sem mexer no lugar delas.
    fn each(&mut self, cx: &mut Context<Self>, change: impl Fn(&mut Notification)) {
        let shown = self.shown.iter_mut();
        shown
            .flat_map(|shown| &mut shown.notifications)
            .for_each(change);
        cx.notify();
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.failed = false;
        self.more = None;
        let (client, audience) = (self.client.clone(), self.audience);
        let asking = cx.background_spawn(async move { client.notifications(audience, None) });
        self.loading = cx.spawn(async move |this, cx| {
            let first = |this: &Self, _: &App| this.shown.is_none();
            let page = patiently(&this, asking, first, |this| &mut this.skeleton, cx).await;
            this.update(cx, |this, cx| {
                match page {
                    Ok(page) => this.shown = Some(page),
                    Err(failure) => {
                        this.shown = None;
                        this.failed = true;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn load_more(&mut self, after: i64, cx: &mut Context<Self>) {
        let (client, audience) = (self.client.clone(), self.audience);
        let asking =
            cx.background_spawn(async move { client.notifications(audience, Some(after)) });
        self.more = Some(cx.spawn(async move |this, cx| {
            let page = asking.await;
            this.update(cx, |this, cx| {
                this.more = None;
                match page {
                    Ok(page) => {
                        if let Some(shown) = &mut this.shown {
                            shown.notifications.extend(page.notifications);
                            shown.next_cursor = page.next_cursor;
                        }
                    }
                    // O botão continua lá.
                    Err(failure) => signed_out(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn filter(&mut self, audience: Option<Audience>, cx: &mut Context<Self>) {
        if self.audience == audience {
            return;
        }
        self.audience = audience;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.load(cx);
    }

    fn dismiss(&self, id: i64, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let dismissing = cx.background_spawn(async move { client.dismiss(id) });
        cx.spawn(async move |this, cx| {
            let dismissed = dismissing.await;
            this.update(cx, |this, cx| match dismissed {
                Ok(()) => {
                    this.each(cx, |one| one.dismissed |= one.id == id);
                    this.bell.update(cx, |bell, cx| bell.forget(id, cx));
                }
                Err(failure) => {
                    signed_out(&failure, cx);
                    this.load(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let unread = Some(self.bell.read(cx).unread()).filter(|count| *count > 0);
        let title = div()
            .h(px(72.))
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(copy::TITLE),
            )
            .children(unread.map(|count| {
                let count = copy::unread(count);
                div()
                    .id("count")
                    .role(Role::Status)
                    .aria_label(count.clone())
                    .text_size(px(14.))
                    .text_color(palette.faint)
                    .child(count)
                    .test_support()
            }));
        // Para quem não é admin só há as próprias, e não há o que separar.
        let chips = self.is_admin.then(|| {
            let chips = AUDIENCES.map(|audience| {
                let (label, on) = (copy::audience(audience), self.audience == audience);
                chip(label, label, on, true, cx)
                    .h_8()
                    .px_3()
                    .rounded(RADIUS_SM)
                    .text_size(px(14.))
                    .on_click(cx.listener(move |this, _, _, cx| this.filter(audience, cx)))
            });
            div()
                .h(px(56.))
                .flex()
                .items_center()
                .gap_2()
                .children(chips)
        });
        div().child(title).children(chips)
    }

    fn content(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let page = div().pt_6();
        if self.failed {
            let (title, body) = copy::BROKEN;
            let again = Button::new("retry")
                .outline()
                .label(error::RETRY)
                .on_click(cx.listener(|this, _, _, cx| this.load(cx)));
            return page.child(notice(title, body, palette.danger.opacity(0.4), cx).child(again));
        }
        let Some(shown) = &self.shown else {
            return page.when(self.skeleton, |this| this.child(skeleton(cx)));
        };
        if shown.notifications.is_empty() {
            let (title, body) = if self.audience.is_some() {
                copy::NO_MATCH
            } else {
                copy::EMPTY
            };
            let all = self.audience.map(|_| {
                Button::new("show-all")
                    .outline()
                    .label(copy::SHOW_ALL)
                    .on_click(cx.listener(|this, _, _, cx| this.filter(None, cx)))
            });
            return page.child(notice(title, body, palette.line, cx).children(all));
        }
        // Vêm da mais nova para a mais velha.
        let groups = shown
            .notifications
            .chunk_by(|a, b| Age::of(&a.created_at) == Age::of(&b.created_at))
            .map(|group| {
                let rows = group.iter().map(|one| {
                    let id = one.id;
                    let dismiss = cx.listener(move |this, _, _, cx| this.dismiss(id, cx));
                    let page = cx.entity();
                    let set_up = move |section, _: &mut Window, cx: &mut App| {
                        page.update(cx, |_, cx| cx.emit(Event::SetUp(section)));
                    };
                    row(one, On::Page, set_up, dismiss, cx)
                });
                let rows: Vec<_> = rows.collect();
                div()
                    .child(
                        div()
                            .px_2()
                            .pt_5()
                            .pb_1()
                            .text_size(px(12.))
                            .text_color(palette.faint)
                            .child(copy::age(Age::of(&group[0].created_at))),
                    )
                    .children(rows)
            });
        let groups: Vec<_> = groups.collect();
        let more = shown.next_cursor.map(|after| {
            Button::new("load-more")
                .outline()
                .mt_2()
                .label(copy::MORE)
                .disabled(self.more.is_some())
                .on_click(cx.listener(move |this, _, _, cx| this.load_more(after, cx)))
        });
        // O texto das linhas alinha com o título da tela, e o fundo delas passa dele.
        div().mx(px(-8.)).children(groups).children(more)
    }
}

fn skeleton(cx: &App) -> Div {
    let raised = cx.palette().raised;
    let bar = |width| div().h_3().w(relative(width)).rounded(px(4.)).bg(raised);
    let row = || {
        div()
            .max_w(px(896.))
            .flex()
            .gap_3()
            .px_4()
            .py_3()
            .child(div().w_9().h(px(54.)).rounded(RADIUS_SM).bg(raised))
            .child(
                div()
                    .flex_1()
                    .pt_1()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(bar(0.75))
                    .child(bar(0.5)),
            )
    };
    div().children((0..6).map(|_| row()))
}

impl Render for Notices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.header(cx).px(PADDING);
        let content = self.content(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                header
                    .flex_none()
                    .border_b_1()
                    .border_color(cx.palette().line),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("notifications")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(PADDING)
                            .pb_8()
                            .child(content),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
    }
}
