//! A carta e a linha de uma obra.
use super::Library;
use crate::assets::icon;
use crate::copy::{entry as copy, library as columns};
use crate::prefs::ViewMode;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{hint, menu_row, pressable};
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

const STATUS_WIDTH: f32 = 96.;
const ADDED_WIDTH: f32 = 96.;
const RATING_WIDTH: f32 = 48.;
const PROGRESS_WIDTH: f32 = 144.;

pub fn type_icon(info: Option<&MediaType>) -> String {
    format!("icons/{}.svg", info.map_or("shapes", |info| &info.icon))
}

pub struct EntryView<'a> {
    pub entry: &'a Entry,
    pub image: Option<Arc<RenderImage>>,
    /// `None` enquanto o vocabulário não chegou.
    pub media_type: Option<&'a MediaType>,
    pub saving: bool,
}

impl EntryView<'_> {
    fn key(&self, name: &'static str) -> ElementId {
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

    fn art(&self, at: Size<Pixels>, radius: Pixels, initial: f32, cx: &App) -> AnyElement {
        if let Some(image) = &self.image {
            return img(image.clone())
                .w(at.width)
                .h(at.height)
                .flex_none()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        let palette = cx.palette();
        let letter = self.entry.title.chars().next();
        div()
            .w(at.width)
            .h(at.height)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(radius)
            .bg(linear_gradient(
                135.,
                linear_color_stop(palette.raised, 0.),
                linear_color_stop(palette.line, 1.),
            ))
            .text_size(px(initial))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.faint)
            .children(letter.map(|letter| letter.to_uppercase().to_string()))
            .into_any_element()
    }

    /// Sem o que contar não há contador: nem no tipo, nem na obra de uma parte só.
    fn counts(&self) -> bool {
        self.media_type.is_some_and(|info| info.counts_progress) && self.entry.total != Some(1)
    }

    fn step(&self, delta: i64, cx: &mut Context<Library>) -> impl IntoElement {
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

    fn counter(&self, size: f32, color: Hsla, cx: &mut Context<Library>) -> Div {
        let entry = self.entry;
        let total = entry
            .total
            .map_or("?".to_owned(), |total| total.to_string());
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
                    .child(format!("{} / {total}", entry.progress)),
            )
            .child(self.step(1, cx))
    }

    fn status(&self, size: f32, color: Hsla, cx: &mut Context<Library>) -> Popover {
        let (id, current) = (self.entry.id, self.entry.status);
        let library = cx.entity();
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
        Popover::new(self.key("status-menu"))
            .trigger(trigger)
            .w(px(208.))
            .p_1()
            .content(move |_, _, cx| {
                let popover = cx.entity();
                div().children(STATUSES.map(|status| {
                    let (library, popover) = (library.clone(), popover.clone());
                    let label = copy::status(status);
                    menu_row(label, label, status == current, cx).on_click(move |_, window, cx| {
                        popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                        library.update(cx, |this, cx| {
                            this.save(id, cx, move |client| client.set_status(id, status));
                        });
                    })
                }))
            })
    }

    pub fn card(&self, at: Size<Pixels>, small: bool, cx: &mut Context<Library>) -> AnyElement {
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
        // `None` é "ainda não sei", e aí não se desenha controle nenhum.
        let control = (!small && self.media_type.is_some()).then(|| {
            if self.counts() {
                self.counter(11., palette.muted, cx).into_any_element()
            } else {
                div()
                    .flex()
                    .justify_center()
                    .child(self.status(11., palette.muted, cx))
                    .into_any_element()
            }
        });

        div()
            .id(self.key("entry"))
            .group(CARD)
            .relative()
            .flex_none()
            .w(at.width)
            .h(at.height)
            .rounded(RADIUS_MD)
            .aria_label(entry.title.clone())
            .child(self.art(at, RADIUS_MD, if small { 24. } else { 30. }, cx))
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
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .px_2()
                    .pt(px(if small { 24. } else { 32. }))
                    .pb(px(if small { 6. } else { 8. }))
                    // Sólido até 35%: é o que segura o título sobre capa branca. E de
                    // canto reto: a base tem a cor da página, e arredondada deixaria
                    // um fio da capa no contorno.
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(palette.surface, 0.35),
                        linear_color_stop(palette.surface.opacity(0.), 1.),
                    ))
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
            .test_support()
            .into_any_element()
    }

    pub fn row(&self, view: ViewMode, wide: bool, cx: &mut Context<Library>) -> AnyElement {
        let palette = cx.palette();
        let entry = self.entry;
        let compact = view == ViewMode::CompactList;
        div()
            .id(self.key("entry"))
            .w_full()
            .h(px(if compact { 36. } else { 56. }))
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .rounded(if compact { RADIUS_SM } else { RADIUS_MD })
            .aria_label(entry.title.clone())
            .hover(|style| style.bg(palette.card))
            .child(self.type_icon(18., palette.faint))
            .when(!compact, |this| {
                this.child(self.art(size(px(36.), px(54.)), RADIUS_SM, 12., cx))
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
                        .child(self.status(12., palette.faint, cx)),
                ),
            )
            .when(wide, |this| {
                this.child(
                    fixed(ADDED_WIDTH)
                        .text_color(palette.faint)
                        .child(added(&entry.created_at)),
                )
            })
            .child(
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
            .child(fixed(PROGRESS_WIDTH).when(self.counts(), |this| {
                this.child(self.counter(12., palette.ink, cx))
            }))
            .test_support()
            .into_any_element()
    }
}

fn fixed(width: f32) -> Div {
    div().w(px(width)).flex_none().text_size(px(12.))
}

/// Os rótulos das colunas das duas listas, nas mesmas larguras das linhas.
pub fn column_labels(view: ViewMode, wide: bool, cx: &App) -> impl IntoElement {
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
        .child(label(lead))
        .child(div().flex_1().child(columns::COLUMN_TITLE))
        .child(label(STATUS_WIDTH).child(columns::COLUMN_STATUS))
        .when(wide, |this| {
            this.child(label(ADDED_WIDTH).child(columns::COLUMN_ADDED))
        })
        .child(label(RATING_WIDTH).child(columns::COLUMN_RATING))
        .child(
            label(PROGRESS_WIDTH)
                .text_center()
                .child(columns::COLUMN_PROGRESS),
        )
}

/// "Aug 12, 2026", no fuso de quem lê.
fn added(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%b %-d, %Y")
                .to_string()
        })
        .unwrap_or_default()
}
