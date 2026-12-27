//! As outras obras do mesmo catálogo: as que têm vínculo com esta, separadas pelo
//! nome que o provedor dá ao vínculo, e depois as que ele acha parecidas.
use super::catalog::{Catalog, Event};
use super::parts::{body_width, narrow, section};
use crate::copy::form::YEAR_UNKNOWN;
use crate::copy::title as copy;
use crate::library::entry::{caption, cover};
use crate::library::fit::Grid;
use crate::page_rows::{measure, on_screen, visible};
use crate::theme::{ActivePalette as _, RADIUS_MD};
use crate::widgets::pressable;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use watchpile_server::api::{Details, Relation};

pub struct Related {
    label: String,
    /// Cada obra com o número dela na página, que é a chave da capa.
    titles: Vec<(i64, Relation)>,
    top: Rc<Cell<Pixels>>,
}

impl Related {
    pub fn of(details: &mut Details) -> Vec<Self> {
        let relations = std::mem::take(&mut details.relations);
        let similar = std::mem::take(&mut details.recommendations);
        let named = relations.into_iter().map(|title| {
            let label = title.kind.clone();
            (label.unwrap_or_else(|| copy::RELATED.to_owned()), title)
        });
        let similar = similar
            .into_iter()
            .map(|title| (copy::MORE_LIKE_THIS.to_owned(), title));
        let mut sections: Vec<Self> = Vec::new();
        for (key, (label, title)) in (0..).zip(named.chain(similar)) {
            match sections.iter_mut().find(|section| section.label == label) {
                Some(section) => section.titles.push((key, title)),
                None => sections.push(Self {
                    label,
                    titles: vec![(key, title)],
                    // Até ser medida, não se sabe se aparece.
                    top: Rc::new(Cell::new(Pixels::MAX)),
                }),
            }
        }
        sections
    }
}

impl Catalog {
    pub(super) fn related(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let small = narrow(window);
        let grid = Grid::new(body_width(window).into(), small);
        let row = grid.card.height + px(grid.gap);
        let screen = on_screen(&self.scroll, window);
        let near = self.related.iter().flat_map(|section| {
            let rows = section.titles.len().div_ceil(grid.columns);
            let rows = visible(section.top.get(), screen.clone(), row, rows);
            let last = (rows.end * grid.columns).min(section.titles.len());
            &section.titles[(rows.start * grid.columns).min(last)..last]
        });
        self.related_art.update(cx, |covers, cx| {
            let art = near.filter_map(|(key, title)| Some((*key, title.art.as_deref()?)));
            covers.hold(art, grid.card, window, cx);
        });
        let sections = self.related.iter().map(|related| {
            let rows = related.titles.chunks(grid.columns).map(|titles| {
                div()
                    .flex()
                    .gap(px(grid.gap))
                    .children(titles.iter().map(|(key, title)| {
                        div()
                            .w(px(grid.slot))
                            .flex()
                            .flex_none()
                            .justify_center()
                            .child(self.related_card(*key, title, grid.card, small, cx))
                    }))
            });
            let rows: Vec<_> = rows.collect();
            section(related.label.clone(), None, cx).child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(grid.gap))
                    .child(measure(&related.top, &self.scroll, cx.entity_id()))
                    .children(rows),
            )
        });
        sections.collect()
    }

    fn related_card(
        &self,
        key: i64,
        title: &Relation,
        at: Size<Pixels>,
        small: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let image = self.related_art.read(cx).image(key);
        let year = title
            .year
            .map_or(YEAR_UNKNOWN.to_owned(), |y| y.to_string());
        let initial = if small { 24. } else { 30. };
        let target = title.clone();
        let line = |text: String| div().truncate().child(text);
        pressable(("related", key as usize), title.title.clone(), true, cx)
            .role(Role::Link)
            .group("related")
            .relative()
            .flex_none()
            .w(at.width)
            .h(at.height)
            .rounded(RADIUS_MD)
            .child(cover(&title.title, image, at, RADIUS_MD, initial, cx))
            .child(
                caption(small, cx)
                    .child(
                        line(title.title.clone())
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        line(year)
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .text_color(palette.faint),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(RADIUS_MD)
                    .group_hover("related", |style| {
                        style.border_2().border_color(palette.ink)
                    }),
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Event::Open(Box::new(target.clone())));
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::Related;
    use core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn groups_by_the_name_of_the_link_and_leaves_the_similar_ones_last() {
        let title = |id: &str, kind: Option<&str>| {
            json!({
                "kind": kind, "provider": "anilist", "externalId": id,
                "type": "anime", "title": id, "year": null, "art": null,
            })
        };
        let mut details = serde_json::from_value(json!({
            "provider": { "slug": "anilist", "name": "AniList", "attribution": null },
            "externalId": "1", "title": "One",
            "relations": [
                title("2", Some("Sequel")),
                title("3", None),
                title("4", Some("Sequel")),
            ],
            "recommendations": [title("5", None)],
            "links": [], "unitGroups": [], "hasUnits": false,
        }))
        .unwrap();
        let sections: Vec<_> = Related::of(&mut details)
            .into_iter()
            .map(|section| {
                let titles = section.titles.into_iter();
                let titles = titles.map(|(key, title)| (key, title.external_id));
                (section.label, titles.collect::<Vec<_>>())
            })
            .collect();
        let expected = [
            ("Sequel", vec![(0, "2"), (2, "4")]),
            ("Related", vec![(1, "3")]),
            ("More like this", vec![(3, "5")]),
        ];
        let expected = expected.map(|(label, titles)| {
            let titles = titles.into_iter().map(|(key, id)| (key, id.to_owned()));
            (label.to_owned(), titles.collect::<Vec<_>>())
        });
        assert_eq!(sections, expected);
    }
}
