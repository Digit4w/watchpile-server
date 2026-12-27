//! Quem a pessoa é neste servidor, e no fim o que não tem volta.
use super::{Event, Panel, Section, described, divided, fact, header, row, signed_out, status};
use crate::client::{Client, Filters};
use crate::copy::account::{ADMIN, LOG_OUT, MEMBER};
use crate::copy::settings::account as copy;
use crate::theme::ActivePalette as _;
use crate::widgets::{confirm, field_error};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::popover::Popover;
use gpui_kit::*;
use watchpile_server::api::{Sort, User};

/// Em que pé está o pedido de apagar tudo.
enum Clearing {
    Idle,
    /// A pergunta está aberta.
    Asking,
    Running,
    Done(i64),
    Failed,
}

pub struct Account {
    client: Client,
    user: User,
    /// Quantas obras há. Sem isso não há o que prometer, e o botão espera.
    titles: Option<usize>,
    clearing: Clearing,
}

impl Account {
    pub fn new(client: Client, user: User) -> Self {
        Self {
            client,
            user,
            titles: None,
            clearing: Clearing::Idle,
        }
    }

    fn count(&self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx
            .background_spawn(async move { client.entries(&Filters::default(), Sort::default()) });
        cx.spawn(async move |this, cx| {
            let entries = asking.await;
            this.update(cx, |this, cx| {
                match entries {
                    Ok(entries) => this.titles = Some(entries.len()),
                    Err(failure) => signed_out(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.clearing = Clearing::Running;
        let client = self.client.clone();
        let removing = cx.background_spawn(async move { client.remove_all() });
        cx.spawn(async move |this, cx| {
            let removed = removing.await;
            this.update(cx, |this, cx| {
                match removed {
                    Ok(removed) => {
                        this.clearing = Clearing::Done(removed);
                        this.titles = Some(0);
                        cx.emit(Event::Emptied);
                    }
                    Err(failure) => {
                        this.clearing = Clearing::Failed;
                        signed_out(&failure, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn delete(&self, titles: usize, cx: &mut Context<Self>) -> AnyElement {
        let danger = cx.palette().danger;
        let button = Button::new("delete-library").outline().label(copy::DELETE);
        if titles == 0 || matches!(self.clearing, Clearing::Running) {
            return button.disabled(true).into_any_element();
        }
        let (toggle, content) = (cx.entity(), cx.entity());
        let question = copy::deleting(titles);
        Popover::new("delete-library-menu")
            .anchor(Anchor::TopRight)
            .trigger(button.text_color(danger).border_color(danger.opacity(0.5)))
            .open(matches!(self.clearing, Clearing::Asking))
            .on_open_change(move |open, _, cx| {
                toggle.update(cx, |this, cx| {
                    if *open {
                        this.clearing = Clearing::Asking;
                    } else if matches!(this.clearing, Clearing::Asking) {
                        this.clearing = Clearing::Idle;
                    }
                    cx.notify();
                });
            })
            .w(px(288.))
            .p_1()
            .content(move |_, _, cx| {
                let (stay, clear) = (content.clone(), content.clone());
                confirm(
                    &question,
                    false,
                    move |_, _, cx| {
                        stay.update(cx, |this, cx| {
                            this.clearing = Clearing::Idle;
                            cx.notify();
                        });
                    },
                    move |_, _, cx| clear.update(cx, |this, cx| this.clear(cx)),
                    cx,
                )
            })
            .into_any_element()
    }
}

impl EventEmitter<Event> for Account {}

impl Panel for Account {
    fn load(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.clearing, Clearing::Running) {
            self.clearing = Clearing::Idle;
        }
        self.count(cx);
    }
}

impl Render for Account {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (role, about) = if self.user.is_admin {
            (ADMIN, copy::ADMIN_BODY)
        } else {
            (MEMBER, copy::MEMBER_BODY)
        };
        let library = described(copy::LIBRARY, copy::LIBRARY_BODY, cx)
            .children(
                self.titles
                    .map(|titles| status("at-stake", copy::at_stake(titles), cx)),
            )
            .children(match self.clearing {
                Clearing::Done(removed) => {
                    Some(status("deleted", copy::deleted(removed), cx).into_any_element())
                }
                Clearing::Failed => Some(
                    div()
                        .mt_2()
                        .child(field_error("not-deleted", copy::NOT_DELETED, cx))
                        .into_any_element(),
                ),
                _ => None,
            });
        let delete = self.delete(self.titles.unwrap_or_default(), cx);
        div()
            .child(header(Section::Account, copy::BODY, cx))
            .child(fact(
                copy::USERNAME,
                self.user.username.clone(),
                None,
                true,
                cx,
            ))
            .child(fact(copy::ROLE, role, Some(about), false, cx))
            .child(
                divided(div(), cx).py_5().flex().child(
                    Button::new("log-out")
                        .outline()
                        .label(LOG_OUT)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Event::LogOut))),
                ),
            )
            .child(
                divided(div(), cx)
                    .pt_5()
                    .child(
                        div()
                            .mb_4()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(copy::DANGER),
                    )
                    .child(row(library, delete)),
            )
    }
}
