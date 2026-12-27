//! A carta e a linha de uma obra.
use super::actions::Panel;
use super::carry::{Carried, Grab, Shift};
use super::shelf::Shelf;
use crate::assets::icon;
use crate::copy::{entry as copy, library as columns};
use crate::prefs::ViewMode;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Pressable, Revealed, hint, menu_row, pressable, revealed};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use watchpile_server::api::{Entry, MediaType, Status};

/// A ordem em que a pessoa percorre os status.
pub const STATUSES: [Status; 5] = [
    Status::Watching,
    Status::Completed,
    Status::Planned,
    Status::OnHold,
    Status::Dropped,
];

const CARD: &str = "entry-card";
const ROW: &str = "entry-row";

const STATUS_WIDTH: f32 = 96.;
const ADDED_WIDTH: f32 = 96.;
const RATING_WIDTH: f32 = 48.;
const PROGRESS_WIDTH: f32 = 144.;
const MENU_WIDTH: f32 = 32.;
const HANDLE_WIDTH: f32 = 18.;
/// Numa janela estreita as colunas saem, para o título continuar legível.
const SHOWS_ADDED: Pixels = px(1024.);
const SHOWS_RATING: Pixels = px(900.);
/// O mesmo num widget estreito.
const SHOWS_PROGRESS: Pixels = px(300.);
/// Abaixo desta largura o contador de uma carta se aperta.
const TIGHT: Pixels = px(130.);

pub fn type_icon(info: Option<&MediaType>) -> String {
    format!("icons/{}.svg", info.map_or("shapes", |info| &info.icon))
}

pub struct EntryView<'a> {
    pub entry: &'a Entry,
    pub image: Option<Arc<RenderImage>>,
    /// `None` enquanto o vocabulário não chegou.
    pub media_type: Option<&'a MediaType>,
    pub saving: bool,
    /// O painel desta obra que está aberto.
    pub open: Option<Panel>,
    pub grab: Grab,
    pub shift: Shift,
}

impl EntryView<'_> {
    pub fn key(&self, name: &'static str) -> ElementId {
        (name, self.entry.id as usize).into()
    }

    fn type_icon(&self, size: f32, color: Hsla) -> impl IntoElement {
        let name = self.media_type.map(|info| info.resolved.name.clone());
        div()
            .id(self.key("type"))
            .flex_none()
            .child(icon(type_icon(self.media_type), size, color))
            .when_some(name, |this, name| {
                this.role(Role::Image)
                    .aria_label(name.clone())
                    .tooltip(hint(name))
            })
    }

    /// Sem o que contar não há contador: nem no tipo, nem na obra de uma parte só.
    fn counts(&self) -> bool {
        self.media_type.is_some_and(|info| info.counts_progress) && self.entry.total != Some(1)
    }

    fn step(&self, delta: i64, cx: &mut Context<Shelf>) -> impl IntoElement {
        let palette = cx.palette();
        let (id, progress) = (self.entry.id, self.entry.progress);
        let (name, glyph, label, at_limit) = if delta < 0 {
            ("less", "icons/minus.svg", copy::DECREASE, progress <= 0)
        } else {
            let full = self.entry.total.is_some_and(|total| progress >= total);
            ("more", "icons/plus.svg", copy::INCREASE, full)
        };
        let enabled = !at_limit && !self.saving;
        pressable(self.key(name), label, enabled, cx)
            .size_7()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(icon(glyph, 14., palette.muted))
            .when(enabled, |this| {
                this.hover(|style| style.bg(palette.raised))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save(id, cx, move |client| client.add_progress(id, delta));
                    }))
            })
    }

    fn counter(&self, size: f32, color: Hsla, tight: bool, cx: &mut Context<Shelf>) -> Div {
        let entry = self.entry;
        let total = entry
            .total
            .map_or("?".to_owned(), |total| total.to_string());
        let slash = if tight { "/" } else { " / " };
        div()
            .h_7()
            .flex()
            .items_center()
            .child(self.step(-1, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_center()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(size))
                    .text_color(color)
                    .child(format!("{}{slash}{total}", entry.progress)),
            )
            .child(self.step(1, cx))
            .on_mouse_up(MouseButton::Left, stop)
    }

    fn status(&self, size: f32, color: Hsla, cx: &mut Context<Shelf>) -> Popover {
        let (id, current) = (self.entry.id, self.entry.status);
        let shelf = cx.entity();
        let trigger = Button::new(self.key("status"))
            .ghost()
            .xsmall()
            .h_7()
            .px_1()
            .accessibility_label(copy::status(current))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(size))
                    .text_color(color)
                    .child(copy::status(current))
                    .child(icon("icons/chevron-down.svg", 12., color)),
            );
        status_menu(
            Popover::new(self.key("status-menu")).trigger(trigger),
            current,
            move |status, _, cx| {
                shelf.update(cx, |this, cx| {
                    this.save(id, cx, move |client| client.set_status(id, status));
                });
            },
        )
    }

    /// O lugar dela na lista, que fica vazio enquanto ela está na mão.
    pub fn slot(
        &self,
        at: Size<Pixels>,
        cx: &mut Context<Shelf>,
        draw: impl FnOnce(&Self, &mut Context<Shelf>) -> AnyElement,
    ) -> Div {
        let Shift { by, away } = self.shift;
        div()
            .relative()
            .left(by.x)
            .top(by.y)
            .w(at.width)
            .h(at.height)
            .flex()
            .justify_center()
            .when(!away, |this| this.child(draw(self, cx)))
    }

    /// Por onde o ponteiro a pega. Com o foco aqui, as setas a mudam de lugar.
    fn grip(&self, cx: &mut Context<Shelf>) -> Pressable {
        let id = self.entry.id;
        let shelf = cx.entity();
        pressable(self.key("grip"), copy::DRAG, true, cx)
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.order.pressed = event.position;
                }),
            )
            .on_drag(Carried, move |_, _, _, cx| {
                shelf.update(cx, |this, cx| this.pick_up(id, cx));
                cx.new(|_| Empty)
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if this.step(id, &event.keystroke.key, cx) {
                    cx.stop_propagation();
                }
            }))
    }

    /// Abre a obra. Fica embaixo dos controles: o clique que um deles recebe para
    /// nele.
    fn link(&self, cx: &mut Context<Shelf>) -> impl IntoElement + use<> {
        let id = self.entry.id;
        pressable(self.key("open"), self.entry.title.clone(), true, cx)
            .role(Role::Link)
            .absolute()
            .inset_0()
            .rounded(RADIUS_MD)
            .on_click(cx.listener(move |this, _, _, cx| this.visit(id, cx)))
    }

    /// O que só aparece com o mouse em cima, com o foco dentro, ou enquanto o
    /// painel que saiu dali está aberto.
    fn on_hover(&self, group: &'static str) -> Revealed {
        revealed(self.key("shortcuts"), group, self.open.is_some())
    }

    fn shortcut(&self, name: &'static str, glyph: &'static str, at: f32, cx: &App) -> Button {
        let palette = cx.palette();
        Button::new(self.key(name))
            .ghost()
            .size(px(at))
            .p_0()
            .child(icon(glyph, 14., palette.ink))
    }

    /// Os atalhos por cima da capa. A compacta só tem lugar para o menu.
    fn shortcuts(&self, small: bool, cx: &mut Context<Shelf>) -> AnyElement {
        let palette = cx.palette();
        if small {
            let trigger = self.shortcut("actions", "icons/ellipsis.svg", 28., cx);
            return self
                .on_hover(CARD)
                .on_mouse_up(MouseButton::Left, stop)
                .absolute()
                .top_1p5()
                .left_1p5()
                .rounded(RADIUS_SM)
                .bg(palette.glass)
                .child(self.menu(trigger, Anchor::TopCenter, cx))
                .into_any_element();
        }
        let round = |button: Button| button.rounded(px(16.)).bg(palette.glass);
        let pencil = round(self.shortcut("tracking", "icons/pencil.svg", 32., cx));
        let more = round(self.shortcut("actions", "icons/ellipsis.svg", 32., cx));
        self.on_hover(CARD)
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .rounded(RADIUS_MD)
            .bg(palette.surface.opacity(0.4))
            // O clique para em cada botão. O vão entre eles ainda abre a obra.
            .child(only(self.tracking(pencil, cx)))
            .child(only(self.menu(more, Anchor::TopCenter, cx)))
            .into_any_element()
    }

    pub fn card(&self, at: Size<Pixels>, small: bool, cx: &mut Context<Shelf>) -> AnyElement {
        let palette = cx.palette();
        let entry = self.entry;
        let seal = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .p_1()
                .rounded(RADIUS_SM)
                .bg(palette.glass)
        };
        let done = (entry.status == Status::Completed)
            .then(|| seal().child(icon("icons/check.svg", 10., palette.ink)));
        // Na compacta o canto esquerdo é do menu da obra.
        let (done_left, done_right) = if small { (None, done) } else { (done, None) };
        let rating = entry.rating.filter(|_| !small).map(|rating| {
            seal()
                .id(self.key("rating"))
                .role(Role::Label)
                .aria_label(copy::rating(rating))
                .gap_0p5()
                .px_1p5()
                .py_0p5()
                .text_size(px(10.))
                .line_height(px(15.))
                .child(icon("rating.svg", 9., palette.ink))
                .child(format!("{rating:.1}"))
        });
        let tight = at.width < TIGHT;
        // `None` é "ainda não sei", e aí não se desenha controle nenhum.
        let control = (!small && self.media_type.is_some()).then(|| {
            if self.counts() {
                let counter = self.counter(11., palette.muted, tight, cx);
                // Na carta apertada os botões vão até perto da borda, e o número cabe.
                counter
                    .when(tight, |this| this.mx(px(-6.)))
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .justify_center()
                    .child(only(self.status(11., palette.muted, cx)))
                    .into_any_element()
            }
        });

        let moving = self.grab == Grab::Card(true);
        div()
            .id(self.key("entry"))
            .group(CARD)
            .relative()
            .flex_none()
            .w(at.width)
            .h(at.height)
            .rounded(RADIUS_MD)
            .aria_label(entry.title.clone())
            .child(cover(
                &entry.title,
                self.image.clone(),
                at,
                RADIUS_MD,
                if small { 24. } else { 30. },
                cx,
            ))
            .when(!moving, |this| {
                this.child(self.link(cx)).child(self.shortcuts(small, cx))
            })
            .child(
                div()
                    .absolute()
                    .top_1p5()
                    .right_1p5()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(seal().child(self.type_icon(if small { 11. } else { 12. }, palette.ink)))
                    .children(done_right),
            )
            .child(
                div()
                    .absolute()
                    .top_1p5()
                    .left_1p5()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(rating)
                    .children(done_left),
            )
            .child(
                caption(small, cx)
                    .when(small, |this| {
                        this.invisible().group_hover(CARD, |style| style.visible())
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if small { 11. } else { 12. }))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(entry.title.clone()),
                    )
                    .children(control),
            )
            // Por cima de tudo: a carta que se leva não abre nem conta.
            .when(moving, |this| {
                let grip = self.grip(cx).absolute().inset_0().occlude();
                this.child(grip.rounded(RADIUS_MD))
            })
            .test_support()
            .into_any_element()
    }

    /// O menu de uma linha, que aparece com o mouse em cima dela.
    fn row_menu(&self, cx: &mut Context<Shelf>) -> Revealed {
        let trigger = self.shortcut("actions", "icons/ellipsis.svg", 32., cx);
        self.on_hover(ROW)
            .w(px(MENU_WIDTH))
            .flex_none()
            .on_mouse_up(MouseButton::Left, stop)
            .child(self.menu(trigger, Anchor::TopRight, cx))
    }

    /// A alça de uma linha, onde a ordem é da pessoa.
    fn handle(&self, cx: &mut Context<Shelf>) -> Option<Revealed> {
        (self.grab == Grab::Handle).then(|| {
            let grip = self
                .grip(cx)
                .h_8()
                .w(px(HANDLE_WIDTH))
                .flex()
                .items_center()
                .justify_center()
                .tooltip(hint(copy::DRAG))
                .child(icon("icons/grip-vertical.svg", 16., cx.palette().faint));
            revealed(self.key("handle"), ROW, false)
                .flex_none()
                .on_mouse_up(MouseButton::Left, stop)
                .child(grip)
        })
    }

    /// A linha de um widget: a capa, o título e onde a pessoa está.
    pub fn line(&self, width: Pixels, cx: &mut Context<Shelf>) -> AnyElement {
        let entry = self.entry;
        let narrow = width < SHOWS_PROGRESS;
        let control = (!narrow && self.media_type.is_some()).then(|| {
            let control = if self.counts() {
                let color = cx.palette().ink;
                self.counter(12., color, false, cx).into_any_element()
            } else {
                let status = self.status(12., cx.palette().faint, cx);
                let centered = div().flex().justify_center().child(only(status));
                centered.into_any_element()
            };
            fixed(PROGRESS_WIDTH).child(control)
        });
        let palette = cx.palette();
        let handle = self.handle(cx).map(|handle| {
            // Sem lugar próprio aqui: ela cobre a capa enquanto aparece.
            handle.when(narrow, |this| {
                this.absolute()
                    .left_1()
                    .rounded(RADIUS_SM)
                    .bg(palette.glass)
            })
        });
        let (handle_over, handle_beside) = if narrow {
            (handle, None)
        } else {
            (None, handle)
        };
        div()
            .id(self.key("entry"))
            .group(ROW)
            .relative()
            .w_full()
            .h(px(56.))
            .flex()
            .items_center()
            .gap_3()
            .aria_label(entry.title.clone())
            .child(self.link(cx))
            .children(handle_beside)
            .child(cover(
                &entry.title,
                self.image.clone(),
                size(px(36.), px(54.)),
                RADIUS_SM,
                12.,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .group_hover(ROW, |style| style.underline())
                    .child(entry.title.clone()),
            )
            .children(control)
            .children(handle_over)
            .child(self.row_menu(cx).when(narrow, |this| {
                // Sem lugar próprio aqui: ele cobre o fim do título enquanto aparece.
                this.absolute().right_0().bg(palette.card)
            }))
            .test_support()
            .into_any_element()
    }

    pub fn row(&self, view: ViewMode, width: Pixels, cx: &mut Context<Shelf>) -> AnyElement {
        let palette = cx.palette();
        let entry = self.entry;
        let compact = view == ViewMode::CompactList;
        div()
            .id(self.key("entry"))
            .group(ROW)
            .relative()
            .w_full()
            .h(px(if compact { 36. } else { 56. }))
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .rounded(if compact { RADIUS_SM } else { RADIUS_MD })
            .aria_label(entry.title.clone())
            .hover(|style| style.bg(palette.card))
            .child(self.link(cx))
            .children(self.handle(cx))
            .child(self.type_icon(18., palette.faint))
            .when(!compact, |this| {
                this.child(cover(
                    &entry.title,
                    self.image.clone(),
                    size(px(36.), px(54.)),
                    RADIUS_SM,
                    12.,
                    cx,
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .child(entry.title.clone()),
            )
            .child(
                fixed(STATUS_WIDTH).child(
                    // O recuo do botão sai para a coluna ficar alinhada ao rótulo.
                    div()
                        .flex()
                        .ml(px(-4.))
                        .on_mouse_up(MouseButton::Left, stop)
                        .child(self.status(12., palette.faint, cx)),
                ),
            )
            .when(width >= SHOWS_ADDED, |this| {
                this.child(
                    fixed(ADDED_WIDTH)
                        .text_color(palette.faint)
                        .child(date(&entry.created_at)),
                )
            })
            .when(width >= SHOWS_RATING, |this| {
                this.child(
                    fixed(RATING_WIDTH)
                        .id(self.key("rating"))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_color(palette.muted)
                        .when_some(entry.rating, |this, rating| {
                            this.role(Role::Label)
                                .aria_label(copy::rating(rating))
                                .when(!compact, |this| {
                                    this.child(icon("rating.svg", 9., palette.muted))
                                })
                                .child(format!("{rating:.1}"))
                        }),
                )
            })
            .child(fixed(PROGRESS_WIDTH).when(self.counts(), |this| {
                this.child(self.counter(12., palette.ink, false, cx))
            }))
            .child(self.row_menu(cx))
            .test_support()
            .into_any_element()
    }
}

/// A base de uma carta, onde fica o que se escreve sobre a capa.
pub fn caption(small: bool, cx: &App) -> Div {
    let surface = cx.palette().surface;
    div()
        .absolute()
        .left_0()
        .right_0()
        // Um pixel além da carta: a borda da capa cai em fração de pixel e apareceria
        // como um fio embaixo.
        .bottom(px(-1.))
        .flex()
        .flex_col()
        .gap_0p5()
        .px_2()
        .pt(px(if small { 24. } else { 32. }))
        .pb(px(if small { 7. } else { 9. }))
        // Sólido até 35%: é o que segura o título sobre capa branca. E de canto reto: a
        // base tem a cor da página, e arredondada deixaria um fio da capa no contorno.
        .bg(linear_gradient(
            0.,
            linear_color_stop(surface, 0.35),
            linear_color_stop(surface.opacity(0.), 1.),
        ))
}

/// A capa, ou a inicial do título no lugar dela.
pub fn cover(
    title: &str,
    image: Option<Arc<RenderImage>>,
    at: Size<Pixels>,
    radius: Pixels,
    initial: f32,
    cx: &App,
) -> AnyElement {
    if let Some(image) = image {
        return img(image)
            .w(at.width)
            .h(at.height)
            .flex_none()
            .rounded(radius)
            .object_fit(ObjectFit::Cover)
            .into_any_element();
    }
    letter(title, at, initial, cx)
        .rounded(radius)
        .into_any_element()
}

/// A inicial de um título, no lugar da capa que não há.
pub fn letter(title: &str, at: Size<Pixels>, initial: f32, cx: &App) -> Div {
    let palette = cx.palette();
    let letter = title.chars().next();
    div()
        .w(at.width)
        .h(at.height)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .bg(linear_gradient(
            135.,
            linear_color_stop(palette.raised, 0.),
            linear_color_stop(palette.line, 1.),
        ))
        .text_size(px(initial))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.faint)
        .children(letter.map(|letter| letter.to_uppercase().to_string()))
}

/// O clique para no controle, e não abre a obra que está embaixo.
pub fn stop(_: &MouseUpEvent, _: &mut Window, cx: &mut App) {
    cx.stop_propagation();
}

/// Um controle por cima da área que abre a obra.
fn only(control: impl IntoElement) -> Div {
    div().on_mouse_up(MouseButton::Left, stop).child(control)
}

/// O menu de status, igual onde quer que o botão esteja.
pub fn status_menu(
    popover: Popover,
    current: Status,
    choose: impl Fn(Status, &mut Window, &mut App) + Clone + 'static,
) -> Popover {
    popover.w(px(208.)).p_1().content(move |_, _, cx| {
        let popover = cx.entity();
        div().children(STATUSES.map(|status| {
            let (choose, popover) = (choose.clone(), popover.clone());
            let label = copy::status(status);
            menu_row(label, label, status == current, cx).on_click(move |_, window, cx| {
                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                choose(status, window, cx);
            })
        }))
    })
}

fn fixed(width: f32) -> Div {
    div().w(px(width)).flex_none().text_size(px(12.))
}

/// Os rótulos das colunas das duas listas, nas mesmas larguras das linhas.
pub fn column_labels(view: ViewMode, handles: bool, width: Pixels, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
    let label = |width: f32| fixed(width).text_size(px(11.));
    // O ícone do tipo, e a capa quando há.
    let lead = if view == ViewMode::CompactList {
        18.
    } else {
        18. + 12. + 36.
    };
    div()
        .h_8()
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .border_b_1()
        .border_color(palette.line)
        .text_size(px(11.))
        .text_color(palette.faint)
        .when(handles, |this| this.child(label(HANDLE_WIDTH)))
        .child(label(lead))
        .child(div().flex_1().child(columns::COLUMN_TITLE))
        .child(label(STATUS_WIDTH).child(columns::COLUMN_STATUS))
        .when(width >= SHOWS_ADDED, |this| {
            this.child(label(ADDED_WIDTH).child(columns::COLUMN_ADDED))
        })
        .when(width >= SHOWS_RATING, |this| {
            this.child(label(RATING_WIDTH).child(columns::COLUMN_RATING))
        })
        .child(
            label(PROGRESS_WIDTH)
                .text_center()
                .child(columns::COLUMN_PROGRESS),
        )
        // O menu só aparece com o mouse em cima, e o lugar dele fica.
        .child(label(MENU_WIDTH))
}

/// "Aug 12, 2026", no fuso de quem lê.
pub fn date(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%b %-d, %Y")
                .to_string()
        })
        .unwrap_or_default()
}
