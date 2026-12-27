//! Uma pilha: o quadrado dela, a linha dela, e o que se faz com ela dali.
use super::Piles;
use crate::assets::icon;
use crate::copy::{pile_list as copy, since};
use crate::library::entry::{cover, letter, stop};
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::{Action, confirm, menu_item, menu_separator, pressable};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use watchpile_server::api::{Pile, PileWithDetails};

/// O lado do quadrado numa linha.
pub const ROW_ART: Pixels = px(40.);

const TILE: &str = "pile-tile";
const ROW: &str = "pile-row";

const TITLES_WIDTH: f32 = 80.;
const UPDATED_WIDTH: f32 = 112.;
const MENU_WIDTH: f32 = 32.;
const SHOWS_UPDATED: Pixels = px(1024.);

/// O menu aberto. Só existe um por vez na tela.
#[derive(Clone, Copy)]
pub struct Menu {
    pub id: i64,
    /// Apagar pergunta antes.
    confirming: bool,
    pub busy: bool,
}

/// O endereço da capa que a pessoa subiu. Ele muda com a pilha, então capa nova é
/// endereço novo.
pub fn cover_of(pile: &Pile) -> Option<String> {
    pile.has_cover
        .then(|| format!("/api/piles/{}/cover?v={}", pile.id, pile.updated_at))
}

/// O que identifica uma pilha sem capa, do mais específico ao menos.
#[derive(Debug, PartialEq)]
enum Identity<'a> {
    /// As quatro primeiras obras.
    Mosaic([&'a str; 4]),
    /// Menos de quatro: a primeira, inteira.
    Single(&'a str),
    Empty,
}

impl<'a> Identity<'a> {
    fn of(titles: &[&'a str]) -> Self {
        match *titles {
            [a, b, c, d, ..] => Self::Mosaic([a, b, c, d]),
            [first, ..] => Self::Single(first),
            [] => Self::Empty,
        }
    }
}

pub fn art(
    pile: &PileWithDetails,
    image: Option<Arc<RenderImage>>,
    side: Pixels,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let row = side == ROW_ART;
    let whole = |title, image| {
        let initial = if row { 16. } else { 30. };
        cover(title, image, size(side, side), RADIUS_MD, initial, cx)
    };
    if pile.pile.has_cover {
        return whole(&pile.pile.name, image);
    }
    let titles: Vec<_> = pile
        .preview
        .iter()
        .map(|entry| entry.title.as_str())
        .collect();
    match Identity::of(&titles) {
        Identity::Single(title) => whole(title, None),
        Identity::Mosaic(titles) => {
            let half = (side - px(1.)) / 2.;
            let initial = if row { 10. } else { 16. };
            let [a, b, c, d] = titles.map(|title| letter(title, size(half, half), initial, cx));
            // O GPUI não corta o filho no canto redondo do pai.
            let pair = |left: Div, right: Div| div().flex().gap(px(1.)).child(left).child(right);
            div()
                .size(side)
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(1.))
                .rounded(RADIUS_MD)
                .bg(palette.line)
                .child(pair(a.rounded_tl(RADIUS_MD), b.rounded_tr(RADIUS_MD)))
                .child(pair(c.rounded_bl(RADIUS_MD), d.rounded_br(RADIUS_MD)))
                .into_any_element()
        }
        Identity::Empty => div()
            .size(side)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(palette.line)
            .bg(palette.card)
            .child(icon("pile.svg", if row { 18. } else { 28. }, palette.faint))
            .into_any_element(),
    }
}

pub struct PileView<'a> {
    pub pile: &'a PileWithDetails,
    pub image: Option<Arc<RenderImage>>,
    /// O menu desta pilha, se é ele que está aberto.
    pub menu: Option<Menu>,
}

impl PileView<'_> {
    fn key(&self, name: &'static str) -> ElementId {
        (name, self.pile.pile.id as usize).into()
    }

    /// Abre a pilha. Fica embaixo do menu dela.
    fn link(&self, cx: &mut Context<Piles>) -> impl IntoElement + use<> {
        let id = self.pile.pile.id;
        pressable(self.key("open-pile"), self.pile.pile.name.clone(), true, cx)
            .role(Role::Link)
            .absolute()
            .inset_0()
            .rounded(RADIUS_MD)
            .on_click(cx.listener(move |this, _, _, cx| this.visit(id, cx)))
    }

    pub fn tile(&self, side: Pixels, cx: &mut Context<Piles>) -> AnyElement {
        let palette = cx.palette();
        let pile = self.pile;
        let line = |size: f32, height: f32, color| {
            div()
                .truncate()
                .text_size(px(size))
                .line_height(px(height))
                .text_color(color)
        };
        div()
            .id(self.key("pile"))
            .group(TILE)
            .relative()
            .w(side)
            .flex()
            .flex_col()
            .gap_2()
            .aria_label(pile.pile.name.clone())
            .child(self.link(cx))
            .child(
                div()
                    .relative()
                    .child(art(pile, self.image.clone(), side, cx))
                    .child(
                        self.actions(TILE, cx)
                            .absolute()
                            .top_1p5()
                            .right_1p5()
                            .rounded(px(16.))
                            .bg(palette.glass),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        line(14., 20., palette.ink)
                            .font_weight(FontWeight::MEDIUM)
                            .group_hover(TILE, |style| style.underline())
                            .child(pile.pile.name.clone()),
                    )
                    .child(line(12., 16., palette.faint).child(copy::titles(pile.entry_count))),
            )
            .test_support()
            .into_any_element()
    }

    pub fn row(&self, compact: bool, width: Pixels, cx: &mut Context<Piles>) -> AnyElement {
        let palette = cx.palette();
        let pile = self.pile;
        div()
            .id(self.key("pile"))
            .group(ROW)
            .relative()
            .w_full()
            .h(px(if compact { 36. } else { 56. }))
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .rounded(if compact { RADIUS_SM } else { RADIUS_MD })
            .text_size(px(12.))
            .text_color(palette.faint)
            .aria_label(pile.pile.name.clone())
            .hover(|style| style.bg(palette.card))
            .child(self.link(cx))
            .when(!compact, |this| {
                this.child(art(pile, self.image.clone(), ROW_ART, cx))
            })
            .child(
                grows()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.ink)
                    .group_hover(ROW, |style| style.underline())
                    .child(pile.pile.name.clone()),
            )
            .child(grows().children(pile.pile.description.clone()))
            .child(fixed(TITLES_WIDTH).child(copy::titles(pile.entry_count)))
            .when(width >= SHOWS_UPDATED, |this| {
                this.child(fixed(UPDATED_WIDTH).child(since(&pile.pile.updated_at)))
            })
            .child(self.actions(ROW, cx).w(px(MENU_WIDTH)).flex_none())
            .test_support()
            .into_any_element()
    }

    /// O `⋯`, que só aparece com o mouse em cima, com o foco nele, ou aberto.
    fn actions(&self, group: &'static str, cx: &mut Context<Piles>) -> Stateful<Div> {
        let (id, menu) = (self.pile.pile.id, self.menu);
        let (screen, content) = (cx.entity(), cx.entity());
        let trigger = Button::new(self.key("actions"))
            .ghost()
            .size(px(32.))
            .p_0()
            .when(group == TILE, |this| this.rounded(px(16.)))
            .accessibility_label(copy::ACTIONS)
            .child(icon("icons/ellipsis.svg", 14., cx.palette().ink));
        div()
            .id(self.key("shortcuts"))
            // O clique para aqui, e não abre a pilha que está embaixo.
            .on_mouse_up(MouseButton::Left, stop)
            .focusable()
            .tab_stop(false)
            .when(menu.is_none(), |this| {
                this.opacity(0.)
                    .group_hover(group, |style| style.opacity(1.))
                    .in_focus(|style| style.opacity(1.))
            })
            .child(
                Popover::new(self.key("actions-panel"))
                    .anchor(Anchor::TopRight)
                    .trigger(trigger)
                    .open(menu.is_some())
                    .on_open_change(move |open, _, cx| {
                        screen.update(cx, |this, cx| {
                            if *open {
                                this.show(id, false, cx);
                            } else if this.menu.is_some_and(|menu| menu.id == id) {
                                this.menu = None;
                                cx.notify();
                            }
                        });
                    })
                    .w(px(256.))
                    .p_1()
                    .content(move |_, _, cx| Piles::actions(&content, id, menu, cx)),
            )
    }
}

impl Piles {
    fn show(&mut self, id: i64, confirming: bool, cx: &mut Context<Self>) {
        self.menu = Some(Menu {
            id,
            confirming,
            busy: false,
        });
        cx.notify();
    }

    fn actions(screen: &Entity<Self>, id: i64, menu: Option<Menu>, cx: &App) -> Div {
        let on = |act: fn(&mut Self, i64, &mut Context<Self>)| {
            let screen = screen.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                screen.update(cx, |this, cx| act(this, id, cx));
            }
        };
        if let Some(menu) = menu.filter(|menu| menu.confirming) {
            return confirm(
                &copy::DELETING,
                menu.busy,
                on(|this, id, cx| this.show(id, false, cx)),
                on(Self::remove),
                cx,
            );
        }
        let editing = screen.clone();
        div()
            .child(
                menu_item(
                    "edit-pile",
                    "icons/pencil.svg",
                    copy::EDIT,
                    Action::Ready,
                    cx,
                )
                .on_click(move |_, window, cx| {
                    editing.update(cx, |this, cx| this.edit(id, window, cx));
                }),
            )
            .child(menu_separator(cx))
            .child(
                menu_item(
                    "delete-pile",
                    "icons/trash.svg",
                    copy::DELETE,
                    Action::Destructive,
                    cx,
                )
                .on_click(on(|this, id, cx| this.show(id, true, cx))),
            )
    }
}

fn grows() -> Div {
    div().flex_1().min_w_0().truncate()
}

fn fixed(width: f32) -> Div {
    div().w(px(width)).flex_none()
}

/// Os rótulos das colunas das duas listas, nas mesmas larguras das linhas.
pub fn column_labels(compact: bool, width: Pixels, cx: &App) -> impl IntoElement {
    let palette = cx.palette();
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
        .when(!compact, |this| this.child(div().w(ROW_ART).flex_none()))
        .child(grows().child(copy::COLUMN_NAME))
        .child(grows().child(copy::COLUMN_DESCRIPTION))
        .child(fixed(TITLES_WIDTH).child(copy::COLUMN_TITLES))
        .when(width >= SHOWS_UPDATED, |this| {
            this.child(fixed(UPDATED_WIDTH).child(copy::COLUMN_UPDATED))
        })
        // O menu só aparece com o mouse em cima, e o lugar dele fica.
        .child(fixed(MENU_WIDTH))
}

#[cfg(test)]
mod tests {
    use super::Identity;
    use core::prelude::v1::test;

    #[test]
    fn a_pile_shows_four_titles_or_one() {
        assert_eq!(Identity::of(&[]), Identity::Empty);
        assert_eq!(Identity::of(&["a", "b", "c"]), Identity::Single("a"));
        assert_eq!(
            Identity::of(&["a", "b", "c", "d", "e"]),
            Identity::Mosaic(["a", "b", "c", "d"])
        );
    }
}
