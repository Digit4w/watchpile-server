//! De quais provedores a obra tem vínculo, e de qual deles ela fala. A caixa vira as
//! ações do vínculo que se aperta, e volta.
use super::link::{self, LinkSheet};
use super::parts::rail;
use crate::client::{Client, Failure};
use crate::copy::title::sources as copy;
use crate::settings::Section;
use crate::theme::ActivePalette as _;
use crate::widgets::pressable;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Entry, Link, MediaType};

pub enum Event {
    /// Mostrar a obra por este provedor, antes de trocar.
    Preview(Link),
    /// A obra passou a falar de outro provedor, ou de nenhum.
    Moved,
    /// Outra obra da biblioteca, que já tem o vínculo que se queria.
    Owned(Box<Entry>),
    /// Ir resolver nas configurações.
    SetUp(Section),
    SignedOut,
}

/// O que a caixa mostra. O vínculo vai pelo slug do provedor.
#[derive(PartialEq)]
enum View {
    List,
    Actions(String),
    Unlink(String),
}

pub struct Sources {
    client: Client,
    is_admin: bool,
    entry: Entry,
    info: Option<MediaType>,
    /// `None` até o servidor responder.
    links: Option<Vec<Link>>,
    view: View,
    unlinking: bool,
    /// O provedor que a página está mostrando sem ter trocado.
    pub(super) previewing: Option<String>,
}

impl EventEmitter<Event> for Sources {}

fn effective(links: &[Link]) -> Option<&str> {
    let link = links.iter().find(|link| link.effective)?;
    Some(&link.provider.slug)
}

impl Sources {
    pub fn new(
        client: Client,
        is_admin: bool,
        entry: Entry,
        info: Option<MediaType>,
        cx: &mut Context<Self>,
    ) -> Self {
        let this = Self {
            client,
            is_admin,
            entry,
            info,
            links: None,
            view: View::List,
            unlinking: false,
            previewing: None,
        };
        this.load(cx);
        this
    }

    pub fn load(&self, cx: &mut Context<Self>) {
        let (client, id) = (self.client.clone(), self.entry.id);
        let asking = cx.background_spawn(async move { client.links(id) });
        cx.spawn(async move |this, cx| {
            let links = asking.await;
            this.update(cx, |this, cx| match links {
                Ok(links) => {
                    let moved = this.links.as_deref().map(effective);
                    let moved = moved.is_some_and(|before| before != effective(&links));
                    this.set(links, cx);
                    if moved {
                        cx.emit(Event::Moved);
                    }
                }
                Err(failure) => Self::failed(&failure, cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn set(&mut self, links: Vec<Link>, cx: &mut Context<Self>) {
        self.links = Some(links);
        cx.notify();
    }

    /// A obra tem de onde tirar o que o provedor diz.
    pub fn linked(&self) -> bool {
        self.links.as_ref().is_some_and(|links| !links.is_empty())
    }

    fn failed(failure: &Failure, cx: &mut Context<Self>) {
        if matches!(failure, Failure::Refused(401)) {
            cx.emit(Event::SignedOut);
        }
    }

    fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn unlink(&mut self, provider: String, cx: &mut Context<Self>) {
        self.unlinking = true;
        let (client, id) = (self.client.clone(), self.entry.id);
        let unlinking = cx.background_spawn(async move { client.unlink(id, &provider) });
        cx.spawn(async move |this, cx| {
            let answer = unlinking.await;
            this.update(cx, |this, cx| {
                this.unlinking = false;
                match answer {
                    // Outra janela pode ter chegado antes.
                    Ok(()) | Err(Failure::Refused(404)) => {
                        this.view = View::List;
                        this.load(cx);
                    }
                    Err(failure) => Self::failed(&failure, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(links) = &self.links else { return };
        let linked = links.iter().map(|link| link.provider.slug.clone());
        let sheet = LinkSheet::open(
            self.client.clone(),
            self.is_admin,
            &self.entry,
            self.info.as_ref(),
            linked.collect(),
            window,
            cx,
        );
        cx.subscribe(&sheet, |this, _, event, cx| match event {
            link::Event::Linked => this.load(cx),
            link::Event::Owned(entry) => cx.emit(Event::Owned(entry.clone())),
            link::Event::SetUp(section) => cx.emit(Event::SetUp(*section)),
            link::Event::SignedOut => cx.emit(Event::SignedOut),
        })
        .detach();
    }

    fn list(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let links = self.links.as_deref().unwrap_or_default();
        let still = self.previewing.is_some();
        let add = (!still && self.links.is_some()).then(|| {
            pressable("link-provider", copy::LINK, true, cx)
                .mr(px(-4.))
                .px_1p5()
                .py_0p5()
                .text_size(px(11.))
                .text_color(palette.muted)
                .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                .child(copy::LINK)
                .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)))
                .into_any_element()
        });
        let empty = self.links.as_ref().is_some_and(Vec::is_empty);
        rail(copy::LABEL, add, cx)
            .pb_1p5()
            .text_size(px(12.))
            .children(links.iter().enumerate().map(|(index, link)| {
                let slug = link.provider.slug.clone();
                let shown = self.previewing.as_ref() == Some(&slug);
                let mark = if still {
                    shown.then_some(copy::PREVIEWING)
                } else {
                    link.effective.then_some(copy::EFFECTIVE)
                };
                let name = link.provider.name.clone();
                let label = match mark {
                    Some(mark) => format!("{name}, {mark}"),
                    None => name.clone(),
                };
                let content = [
                    Some(div().min_w_0().truncate().child(name)),
                    mark.map(|mark| {
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(palette.faint)
                            .child(mark)
                    }),
                ];
                let content = content.into_iter().flatten();
                let row = if still {
                    // Aqui a troca já está sendo decidida, na barra de baixo.
                    div()
                        .id(("source", index))
                        .role(Role::Label)
                        .aria_label(label)
                        .test_support()
                } else {
                    pressable(("source", index), label, true, cx)
                        .hover(|style| style.bg(palette.raised))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show(View::Actions(slug.clone()), cx);
                        }))
                };
                row.mx_1p5()
                    .px_1p5()
                    .py_1p5()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap_2()
                    .when(still && !shown, |this| this.text_color(palette.faint))
                    .children(content)
            }))
            .when(empty, |this| {
                this.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_color(palette.faint)
                        .child(copy::EMPTY),
                )
            })
    }

    fn actions(&self, link: &Link, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let slug = link.provider.slug.clone();
        let preview = link.clone();
        rail(copy::LABEL, None, cx).child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .px_3()
                .pt_1()
                .pb_3()
                .text_size(px(12.))
                .child(div().truncate().child(link.provider.name.clone()))
                .child(if link.effective {
                    div()
                        .text_color(palette.faint)
                        .child(copy::ALREADY)
                        .into_any_element()
                } else {
                    Button::new("make-source")
                        .outline()
                        .small()
                        .w_full()
                        .label(copy::MAKE)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show(View::List, cx);
                            cx.emit(Event::Preview(preview.clone()));
                        }))
                        .into_any_element()
                })
                .child(
                    pressable("unlink", copy::UNLINK, true, cx)
                        .h_6()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(palette.danger)
                        .hover(|style| style.bg(palette.danger.opacity(0.1)))
                        .child(copy::UNLINK)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show(View::Unlink(slug.clone()), cx);
                        })),
                )
                .child(
                    Button::new("source-cancel")
                        .ghost()
                        .small()
                        .w_full()
                        .label(copy::CANCEL)
                        .on_click(cx.listener(|this, _, _, cx| this.show(View::List, cx))),
                ),
        )
    }

    fn confirm(&self, link: &Link, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let slug = link.provider.slug.clone();
        let label = if self.unlinking {
            copy::UNLINKING
        } else {
            copy::UNLINK
        };
        rail(copy::LABEL, None, cx).child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .px_3()
                .pt_1()
                .pb_3()
                .text_size(px(12.))
                .child(copy::unlink(&link.provider.name))
                .child(div().text_color(palette.faint).child(copy::UNLINK_BODY))
                .child(
                    div()
                        .flex()
                        .gap_1p5()
                        .child(
                            Button::new("source-cancel")
                                .outline()
                                .small()
                                .flex_1()
                                .label(copy::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| this.show(View::List, cx))),
                        )
                        .child(
                            Button::new("confirm-unlink")
                                .danger()
                                .small()
                                .flex_1()
                                .label(label)
                                .disabled(self.unlinking)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.unlink(slug.clone(), cx);
                                })),
                        ),
                ),
        )
    }
}

impl Render for Sources {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = match &self.view {
            View::List => None,
            View::Actions(slug) | View::Unlink(slug) => Some(slug),
        };
        let mut links = self.links.iter().flatten();
        let open = open.and_then(|slug| links.find(|link| link.provider.slug == *slug));
        match (open.cloned(), &self.view) {
            (Some(link), View::Actions(_)) if self.previewing.is_none() => self.actions(&link, cx),
            (Some(link), View::Unlink(_)) if self.previewing.is_none() => self.confirm(&link, cx),
            _ => self.list(cx),
        }
    }
}
