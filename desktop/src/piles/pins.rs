//! As pilhas fixadas, na barra lateral.
use super::tile::{MINI_ART, art, cover_of};
use crate::art::Covers;
use crate::client::Client;
use crate::copy::nav;
use crate::shell::collapsed;
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::{hint, pressable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{PileSort, PileWithDetails};

/// Alguém quer abrir esta pilha.
pub struct Open(pub PileWithDetails);

pub struct Pins {
    client: Client,
    piles: Vec<PileWithDetails>,
    covers: Entity<Covers>,
    loading: Task<()>,
    _covers: Subscription,
}

impl EventEmitter<Open> for Pins {}

/// Só as fixadas, e quem fixou primeiro fica em cima: renomear uma pilha não muda de
/// lugar um alvo que a pessoa já sabia onde estava.
fn pinned(mut piles: Vec<PileWithDetails>) -> Vec<PileWithDetails> {
    piles.retain(|pile| pile.pile.pinned_at.is_some());
    piles.sort_by(|a, b| {
        let key = |pile: &PileWithDetails| (pile.pile.pinned_at.clone(), pile.pile.id);
        key(a).cmp(&key(b))
    });
    piles
}

impl Pins {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let covers = cx.new(|_| Covers::new(client.clone()));
        let mut this = Self {
            client,
            piles: Vec::new(),
            _covers: cx.observe(&covers, |_, _, cx| cx.notify()),
            covers,
            loading: Task::ready(()),
        };
        this.load(cx);
        this
    }

    /// Sem resposta, ficam as que já estavam: quem diz que algo falhou é a tela ao lado.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let asking = cx.background_spawn(async move { client.pile_tiles("", PileSort::default()) });
        self.loading = cx.spawn(async move |this, cx| {
            if let Ok(piles) = asking.await {
                this.update(cx, |this, cx| {
                    this.piles = pinned(piles);
                    cx.notify();
                })
                .ok();
            }
        });
    }
}

impl Render for Pins {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let paths = self.piles.iter().filter_map(|pile| {
            let path = cover_of(&pile.pile)?;
            Some((pile.pile.id, path))
        });
        let paths: Vec<_> = paths.collect();
        self.covers.update(cx, |covers, cx| {
            let art = paths.iter().map(|(id, path)| (*id, path.as_str()));
            covers.hold(art, size(MINI_ART, MINI_ART), window, cx);
        });
        let closed = collapsed(cx);
        let rows = self.piles.iter().map(|pile| {
            let id = pile.pile.id;
            let open = pile.clone();
            let name = pile.pile.name.clone();
            let row = pressable(("pinned", id as usize), name.clone(), true, cx)
                .role(Role::Link)
                .flex_none()
                .flex()
                .items_center()
                .rounded(RADIUS_MD)
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(palette.muted)
                .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                .child(art(pile, self.covers.read(cx).image(id), MINI_ART, cx));
            let row = if closed {
                row.size_10().justify_center().tooltip(hint(name))
            } else {
                row.px_3()
                    .py_2()
                    .gap_3()
                    .child(div().min_w_0().truncate().child(name))
            };
            row.on_click(cx.listener(move |_, _, _, cx| cx.emit(Open(open.clone()))))
        });
        // Um título sobre nada não diria nada.
        div().size_full().when(!self.piles.is_empty(), |this| {
            this.child(
                div()
                    .id("pinned")
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_t_1()
                    .border_color(palette.line)
                    .pt_4()
                    .pb_2()
                    .when(closed, |this| this.items_center())
                    .when(!closed, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .px_3()
                                .pb_1()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(palette.faint)
                                .child(nav::PINNED),
                        )
                    })
                    .children(rows),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::pinned;
    use core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn the_first_pinned_stays_on_top() {
        let pile = |id: i64, pinned_at: Option<&str>| {
            serde_json::from_value(json!({
                "id": id,
                "name": format!("Pilha {id}"),
                "description": null,
                "hasCover": false,
                "removeWhenCompleted": false,
                "pinnedAt": pinned_at,
                "createdAt": "2026-01-01T00:00:00.000Z",
                "updatedAt": "2026-01-01T00:00:00.000Z",
                "entryCount": 0,
                "preview": [],
            }))
            .unwrap()
        };
        let piles = vec![
            pile(1, Some("2026-03-01T00:00:00.000Z")),
            pile(2, None),
            // No mesmo segundo, a ordem ainda é sempre a mesma.
            pile(4, Some("2026-02-01T00:00:00.000Z")),
            pile(3, Some("2026-02-01T00:00:00.000Z")),
        ];
        let ids: Vec<_> = pinned(piles).iter().map(|pile| pile.pile.id).collect();
        assert_eq!(ids, [3, 4, 1]);
    }
}
