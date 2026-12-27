//! A folha de editar uma pilha: o nome, a descrição, a capa, e o que ela faz sozinha.
use super::Piles;
use super::cover::{Framing, PREVIEW, Picture, Unusable, crop};
use super::tile::{art, cover_of};
use crate::art::Covers;
use crate::client::{Client, Result};
use crate::copy::{entry::CANCEL, form::EDIT, pile_list as copy};
use crate::theme::ActivePalette as _;
use crate::widgets::{Nothing, field, field_error, fine_print};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use watchpile_server::api::PileWithDetails;

const WIDTH: Pixels = px(320.);
const COVER: Pixels = px(96.);

/// O que o GPUI carrega enquanto se arrasta o enquadramento.
struct Dragged;

struct PileForm {
    client: Client,
    pile: PileWithDetails,
    name: Entity<InputState>,
    description: Entity<TextareaState>,
    remove_when_completed: bool,
    saving: bool,
    failed: bool,
    covers: Entity<Covers>,
    /// A imagem que se está enquadrando.
    picture: Option<Picture>,
    /// Onde o ponteiro pegou o enquadramento, e como ele estava.
    grabbed: Option<(Point<Pixels>, Framing)>,
    /// A capa está sendo lida ou gravada.
    busy: bool,
    cover_error: Option<&'static str>,
    _subscriptions: [Subscription; 3],
}

/// A pilha como o servidor a deixou. A capa sai daqui antes do resto.
struct Saved(PileWithDetails);

impl EventEmitter<Saved> for PileForm {}

impl PileForm {
    fn new(
        client: Client,
        pile: PileWithDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(pile.pile.name.clone()));
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .default_value(pile.pile.description.clone().unwrap_or_default())
                .placeholder(copy::DESCRIPTION_PLACEHOLDER)
        });
        let covers = cx.new(|_| Covers::new(client.clone()));
        let subscriptions = [
            cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
                cx.notify();
            }),
            cx.observe(&covers, |_, _, cx| cx.notify()),
            cx.on_release(|this, cx| {
                this.covers.update(cx, |covers, cx| covers.release(cx));
                if let Some(picture) = this.picture.take() {
                    cx.drop_image(picture.preview, None);
                }
            }),
        ];
        Self {
            client,
            remove_when_completed: pile.pile.remove_when_completed,
            pile,
            name,
            description,
            saving: false,
            failed: false,
            covers,
            picture: None,
            grabbed: None,
            busy: false,
            cover_error: None,
            _subscriptions: subscriptions,
        }
    }

    fn typed_name(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.typed_name(cx);
        if self.saving || name.is_empty() {
            return;
        }
        self.saving = true;
        self.failed = false;
        cx.notify();
        let changes = json!({
            "name": name,
            "description": self.description.read(cx).value(),
            "removeWhenCompleted": self.remove_when_completed,
        });
        let (client, id) = (self.client.clone(), self.pile.pile.id);
        let writing = cx.background_spawn(async move { client.edit_pile(id, changes) });
        cx.spawn_in(window, async move |this, cx| {
            let saved = writing.await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match saved {
                    Ok(pile) => {
                        cx.emit(Saved(pile));
                        window.close_sheet(cx);
                    }
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pick_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asking = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.cover_error = None;
        let scale = window.scale_factor();
        cx.spawn(async move |this, cx| {
            let path = match asking.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    return this.update(cx, |this, cx| {
                        this.cover_error = Some(copy::COVER_NO_PICKER);
                        cx.notify();
                    });
                }
                Ok(Ok(None)) | Err(_) => None,
            };
            let Some(path) = path else { return Ok(()) };
            this.update(cx, |this, cx| {
                this.busy = true;
                cx.notify();
            })?;
            let opening = cx.background_spawn(async move { Picture::open(&path, scale) });
            let opened = opening.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match opened {
                    Ok(picture) => this.frame(Some(picture), cx),
                    Err(Unusable::TooLarge) => this.cover_error = Some(copy::COVER_TOO_LARGE),
                    Err(Unusable::Unreadable) => this.cover_error = Some(copy::COVER_UNREADABLE),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    /// Passa a enquadrar esta imagem, ou nenhuma.
    fn frame(&mut self, picture: Option<Picture>, cx: &mut Context<Self>) {
        self.grabbed = None;
        self.cover_error = None;
        if let Some(old) = std::mem::replace(&mut self.picture, picture) {
            cx.drop_image(old.preview, None);
        }
        cx.notify();
    }

    fn use_cover(&mut self, cx: &mut Context<Self>) {
        let Some(picture) = &self.picture else {
            return;
        };
        let (pixels, frame) = (picture.pixels.clone(), picture.frame);
        self.write_cover(cx, move |client, id| {
            let (image, kind) = crop(&pixels, frame)?;
            client.set_pile_cover(id, &image, kind)
        });
    }

    fn remove_cover(&mut self, cx: &mut Context<Self>) {
        self.write_cover(cx, |client, id| client.remove_pile_cover(id));
    }

    /// A capa se grava na hora, e a folha continua aberta com o que já se digitou.
    fn write_cover(
        &mut self,
        cx: &mut Context<Self>,
        write: impl FnOnce(&Client, i64) -> Result<PileWithDetails> + Send + 'static,
    ) {
        self.busy = true;
        self.cover_error = None;
        let (client, id) = (self.client.clone(), self.pile.pile.id);
        let writing = cx.background_spawn(async move { write(&client, id) });
        cx.spawn(async move |this, cx| {
            let saved = writing.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match saved {
                    Ok(pile) => {
                        this.frame(None, cx);
                        this.covers.update(cx, |covers, cx| covers.forget(id, cx));
                        this.pile = pile.clone();
                        cx.emit(Saved(pile));
                    }
                    Err(_) => this.cover_error = Some(copy::COVER_UNSAVED),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ready = !self.saving && !self.typed_name(cx).is_empty();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Button::new("save-pile")
                    .primary()
                    .w_full()
                    .label(EDIT.submit)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                Button::new("cancel-pile")
                    .outline()
                    .w_full()
                    .label(CANCEL)
                    .on_click(|_, window, cx| window.close_sheet(cx)),
            )
    }

    /// A imagem inteira, com o que fica de fora escurecido.
    fn framing(&self, picture: &Picture, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let frame = picture.frame;
        let at = |bounds: Bounds<Pixels>| {
            div()
                .absolute()
                .left(bounds.left())
                .top(bounds.top())
                .w(bounds.size.width)
                .h(bounds.size.height)
        };
        div()
            .id("frame-cover")
            .relative()
            .size(px(PREVIEW))
            .bg(palette.surface)
            .cursor_grab()
            .child(at(frame.image()).child(img(picture.preview.clone()).size_full()))
            .children(
                frame
                    .outside()
                    .map(|outside| at(outside).bg(black().opacity(0.6))),
            )
            .child(
                at(frame.square())
                    .border_1()
                    .border_color(palette.ink.opacity(0.7)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.grabbed = Some((event.position, frame));
                }),
            )
            .on_drag(Dragged, |_, _, _, cx| cx.new(|_| Nothing))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Dragged>, _, cx| {
                if let Some(picture) = &mut this.picture
                    && let Some((from, frame)) = this.grabbed
                {
                    picture.frame = frame.moved(event.event.position - from);
                    cx.notify();
                }
            }))
            .test_support()
    }

    fn cover(&self, cx: &mut Context<Self>) -> Div {
        if let Some(picture) = &self.picture {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(self.framing(picture, cx))
                .child(fine_print(copy::COVER_DRAG, cx))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("use-cover")
                                .primary()
                                .small()
                                .flex_1()
                                .label(copy::COVER_USE)
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| this.use_cover(cx))),
                        )
                        .child(
                            Button::new("drop-cover")
                                .outline()
                                .small()
                                .flex_1()
                                .label(CANCEL)
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| this.frame(None, cx))),
                        ),
                );
        }
        let has_cover = self.pile.pile.has_cover;
        let image = self.covers.read(cx).image(self.pile.pile.id);
        div()
            .flex()
            .gap_3()
            .child(art(&self.pile, image, COVER, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(
                        Button::new("pick-cover")
                            .outline()
                            .small()
                            .icon(Icon::empty().path("icons/image.svg"))
                            .label(if has_cover {
                                copy::COVER_CHANGE
                            } else {
                                copy::COVER_ADD
                            })
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_cover(window, cx);
                            })),
                    )
                    .when(has_cover, |this| {
                        this.child(
                            Button::new("remove-cover")
                                .ghost()
                                .small()
                                .label(copy::COVER_REMOVE)
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| this.remove_cover(cx))),
                        )
                    }),
            )
    }

    fn behavior(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        field(copy::BEHAVIOR, cx)
            .pt_4()
            .border_t_1()
            .border_color(palette.line)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(palette.ink)
                                    .child(copy::REMOVE_COMPLETED),
                            )
                            .child(fine_print(copy::REMOVE_COMPLETED_BODY, cx)),
                    )
                    .child(
                        Switch::new("remove-completed")
                            .accessibility_label(copy::REMOVE_COMPLETED)
                            .checked(self.remove_when_completed)
                            .on_click(cx.listener(|this, on: &bool, _, cx| {
                                this.remove_when_completed = *on;
                                cx.notify();
                            })),
                    ),
            )
    }
}

impl Render for PileForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = cover_of(&self.pile.pile);
        let cover = path.as_deref().map(|path| (self.pile.pile.id, path));
        self.covers.update(cx, |covers, cx| {
            covers.hold(cover, size(COVER, COVER), window, cx);
        });
        div()
            .flex()
            .flex_col()
            .gap_5()
            .pb_4()
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(cx.palette().muted)
                    .child(copy::EDIT_BODY),
            )
            .child(
                field(copy::COVER, cx)
                    .child(self.cover(cx))
                    .child(fine_print(copy::COVER_HINT, cx))
                    .children(
                        self.cover_error
                            .map(|error| field_error("cover-error", error, cx)),
                    ),
            )
            .child(
                field(copy::NAME, cx).child(
                    Input::new(&self.name)
                        .id("edit-pile-name")
                        .aria_label(copy::NAME),
                ),
            )
            .child(
                field(copy::DESCRIPTION, cx).child(
                    Textarea::new(&self.description)
                        .accessibility_id("edit-pile-description")
                        .aria_label(copy::DESCRIPTION)
                        .small(),
                ),
            )
            .child(self.behavior(cx))
            .when(self.failed, |this| {
                this.child(field_error("form-error", EDIT.failed, cx))
            })
    }
}

impl Piles {
    pub fn edit(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let mut piles = self.piles.iter().flatten();
        let Some(pile) = piles.find(|pile| pile.pile.id == id).cloned() else {
            return;
        };
        self.menu = None;
        let client = self.client.clone();
        let form = cx.new(|cx| PileForm::new(client, pile, window, cx));
        cx.subscribe(&form, |this, _, Saved(pile), cx| {
            this.keep(pile.clone(), cx);
        })
        .detach();
        let name = form.read(cx).name.clone();
        window.open_sheet(cx, move |sheet, _, cx| {
            let footer = form.update(cx, |form, cx| form.footer(cx));
            sheet
                .size(WIDTH)
                .resizable(false)
                .bg(cx.palette().card)
                .title(copy::EDIT)
                .child(form.clone())
                .footer(footer)
        });
        name.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }
}
