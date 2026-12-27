//! As partes de uma obra: as temporadas e os episódios, com os nomes que o provedor
//! dá. Marcar uma parte é mover o contador até ela.
use super::catalog::{Catalog, Event};
use super::parts::{narrow, section};
use crate::assets::icon;
use crate::copy::title::units as copy;
use crate::library::entry::cover;
use crate::theme::{ActivePalette as _, RADIUS_MD, RADIUS_SM};
use crate::widgets::pressable;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use watchpile_server::api::{Group, Unit};

const GROUP: Size<Pixels> = size(px(112.5), px(150.));
/// Na página estreita o quadro do episódio encolhe, para o título caber.
const STILL: Size<Pixels> = size(px(160.), px(90.));
const SMALL_STILL: Size<Pixels> = size(px(96.), px(54.));
/// O respiro da linha, em cima e embaixo do quadro.
const ROW_PADDING: Pixels = px(8.);

pub enum Units {
    Loading,
    Ready(Vec<Unit>),
    Failed,
}

/// Quantas partes vêm antes deste grupo. `None` quando não dá para saber: os
/// especiais (grupo zero) ficam fora da sequência, e o provedor pode não dizer
/// quantas partes tem um grupo anterior.
fn offset(groups: &[Group], number: i64) -> Option<i64> {
    if number <= 0 {
        return None;
    }
    groups
        .iter()
        .filter(|group| (1..number).contains(&group.number))
        .map(|group| group.count)
        .sum()
}

/// O primeiro da sequência, e os especiais só quando não há outro.
pub fn first(groups: &[Group]) -> Option<i64> {
    let main = groups.iter().map(|group| group.number).filter(|n| *n >= 1);
    main.min().or(groups.first().map(|group| group.number))
}

/// As linhas que aparecem. A lista rola com a página, e uma temporada de mil
/// episódios não pode desenhar e baixar todos.
pub(super) fn visible(top: Pixels, view: Range<Pixels>, row: Pixels, count: usize) -> Range<usize> {
    let row = f32::from(row);
    let above = (f32::from(view.start - top) / row).floor().max(0.) as usize;
    let below = (f32::from(view.end - top) / row).ceil().max(0.) as usize;
    above.min(count)..below.min(count)
}

impl Catalog {
    pub(super) fn load_units(&mut self, group: Option<i64>, cx: &mut Context<Self>) {
        self.group = group;
        self.units = Units::Loading;
        let (client, source) = (self.client.clone(), self.source.clone());
        let asking = cx.background_spawn(async move { client.units(&source, group) });
        self.units_task = cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.units = match answer {
                    Ok(units) => Units::Ready(units),
                    Err(failure) => {
                        Self::failed(&failure, cx);
                        Units::Failed
                    }
                };
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn group_card(&self, group: &Group, before: Option<i64>, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let number = group.number;
        let on = self.group == Some(number);
        let total = group.count.filter(|count| *count > 0);
        // Sem saber onde o grupo começa, não há o que dizer dele.
        let progress = self.mine.as_ref().map(|mine| mine.progress);
        let seen = total
            .zip(before)
            .zip(progress)
            .map(|((total, before), progress)| ((progress - before).clamp(0, total), total));
        let image = self.group_art.read(cx).image(number);
        div()
            .w(GROUP.width)
            .flex_none()
            .child(
                pressable(("group", number as usize), group.name.clone(), true, cx)
                    .aria_toggled(on.into())
                    .group("unit-group")
                    .relative()
                    .rounded(RADIUS_MD)
                    .child(cover(&group.name, image, GROUP, RADIUS_MD, 18., cx))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(RADIUS_MD)
                            .border_1()
                            .border_color(palette.line)
                            .when(on, |this| this.border_2().border_color(palette.ink))
                            .when(!on, |this| {
                                this.group_hover("unit-group", |style| {
                                    style.border_color(palette.muted)
                                })
                            }),
                    )
                    .when(seen.is_some_and(|(seen, total)| seen == total), |this| {
                        this.child(
                            div()
                                .absolute()
                                .top_1p5()
                                .right_1p5()
                                .size_6()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(palette.ink)
                                .child(icon("icons/check.svg", 14., palette.surface)),
                        )
                    })
                    .children(seen.map(|(seen, total)| {
                        div()
                            .absolute()
                            .bottom_1p5()
                            .left_1p5()
                            .px_1p5()
                            .py_0p5()
                            .rounded(RADIUS_SM)
                            .bg(palette.glass)
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{seen} / {total}"))
                    }))
                    .when(!on, |this| {
                        this.on_click(cx.listener(move |this, _, _, cx| {
                            this.load_units(Some(number), cx);
                        }))
                    }),
            )
            .child(
                div()
                    .mt_1p5()
                    .truncate()
                    .text_size(px(12.))
                    .child(group.name.clone()),
            )
    }

    /// Só há esta seção quando o provedor diz como chama os grupos.
    pub(super) fn groups(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let details = self.details.as_ref()?;
        let label = details.unit_group_label.clone()?;
        let groups = &details.unit_groups;
        self.group_art.update(cx, |covers, cx| {
            let art = groups
                .iter()
                .filter_map(|group| Some((group.number, group.art.as_deref()?)));
            covers.hold(art, GROUP, window, cx);
        });
        let watched = self
            .mine
            .as_ref()
            .zip(self.total())
            .map(|(mine, total)| copy::watched(mine.progress, total));
        let cards: Vec<_> = groups
            .iter()
            .map(|group| self.group_card(group, offset(groups, group.number), cx))
            .collect();
        Some(
            section(label, watched, cx).child(
                div()
                    .id("groups")
                    .overflow_x_scroll()
                    // A roda do mouse continua rolando a página.
                    .restrict_scroll_to_axis()
                    .flex()
                    .gap_3()
                    // O anel de foco passa da carta, e a rolagem o cortaria.
                    .p_1()
                    .m(px(-4.))
                    .children(cards),
            ),
        )
    }

    pub(super) fn units(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let details = self.details.as_ref().filter(|details| details.has_units)?;
        let groups = &details.unit_groups;
        let current = groups
            .iter()
            .find(|group| Some(group.number) == self.group)
            .map(|group| group.name.clone());
        let unit = || self.info.as_ref()?.resolved.progress_unit.clone();
        let section = section(current.or_else(unit).unwrap_or_default(), None, cx);
        // A lista sem grupos já é a sequência inteira.
        let before = self
            .group
            .map_or(Some(0), |number| offset(groups, number))
            .filter(|_| self.counts());

        let still = if narrow(window) { SMALL_STILL } else { STILL };
        let row = still.height + ROW_PADDING * 2.;
        let palette = cx.palette();
        Some(match &self.units {
            Units::Loading => section.children([1., 0.6, 0.3].map(|opacity| {
                Skeleton::new()
                    .w_full()
                    .max_w(px(896.))
                    .h(still.height)
                    .rounded(RADIUS_SM)
                    .opacity(opacity)
            })),
            Units::Failed => section.child(
                div()
                    .id("units-error")
                    .role(Role::Alert)
                    .aria_label(copy::FAILED)
                    .text_size(px(14.))
                    .text_color(palette.muted)
                    .child(copy::FAILED)
                    .test_support(),
            ),
            Units::Ready(units) => {
                let shown = visible(
                    self.units_top.get(),
                    self.on_screen(window),
                    row,
                    units.len(),
                );
                self.unit_art.update(cx, |covers, cx| {
                    let art = units[shown.clone()]
                        .iter()
                        .filter_map(|unit| Some((unit.number, unit.art.as_deref()?)));
                    covers.hold(art, still, window, cx);
                });
                let rows: Vec<_> = shown
                    .map(|index| {
                        self.unit(&units[index], before, still, cx)
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(row * index as f32)
                            .h(row)
                    })
                    .collect();
                section.child(
                    div()
                        .relative()
                        .mx(px(-8.))
                        .max_w(px(896.))
                        .h(row * units.len() as f32)
                        .child(self.measure(&self.units_top, cx))
                        .children(rows),
                )
            }
        })
    }

    /// O pedaço da página que está na janela.
    pub(super) fn on_screen(&self, window: &Window) -> Range<Pixels> {
        let start = -self.scroll.offset().y;
        start..start + window.viewport_size().height
    }

    /// Guarda a que altura da página uma lista começa, para saber o que aparece dela.
    pub(super) fn measure(
        &self,
        top: &Rc<Cell<Pixels>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (top, scroll) = (top.clone(), self.scroll.clone());
        let catalog = cx.entity_id();
        canvas(
            move |bounds, window, _| {
                let now = bounds.top() - scroll.bounds().top() - scroll.offset().y;
                if (top.replace(now) - now).abs() > px(1.) {
                    window.on_next_frame(move |_, cx| cx.notify(catalog));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn unit(
        &self,
        unit: &Unit,
        before: Option<i64>,
        still: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Div {
        let palette = cx.palette();
        let number = unit.number;
        let name = unit.title.clone().unwrap_or_else(|| copy::number(number));
        let meta = [
            Some(copy::number(number)),
            unit.runtime.filter(|m| *m > 0).map(copy::runtime),
            unit.date.clone(),
        ];
        let meta = meta.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let (synopsis, missing) = match &unit.synopsis {
            Some(text) => (text.clone(), false),
            None => (crate::copy::title::NO_SYNOPSIS.to_owned(), true),
        };
        let image = self.unit_art.read(cx).image(number);
        let mark = before.zip(self.mine.as_ref()).map(|(before, mine)| {
            let (place, progress) = (before + number, mine.progress);
            let seen = progress >= place;
            pressable(("mark", number as usize), copy::mark(number), true, cx)
                .aria_toggled(seen.into())
                .size_8()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .map(|this| {
                    if seen {
                        return this.border_color(palette.ink).bg(palette.ink).child(icon(
                            "icons/check.svg",
                            14.,
                            palette.surface,
                        ));
                    }
                    this.border_color(palette.line)
                        .hover(|style| style.bg(palette.line))
                        .child(icon("icons/plus.svg", 14., palette.muted))
                })
                .on_click(cx.listener(move |_, _, _, cx| {
                    if place != progress {
                        cx.emit(Event::Advance(place - progress));
                    }
                }))
        });
        div()
            .flex()
            .items_start()
            .gap_3()
            .px_2()
            .py(ROW_PADDING)
            .rounded(RADIUS_MD)
            .hover(|style| style.bg(palette.raised))
            .child(cover(&name, image, still, RADIUS_SM, 14., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(palette.faint)
                    .child(div().truncate().child(meta))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.ink)
                            .child(name),
                    )
                    .child(
                        div()
                            .mt_1()
                            .when(missing, |this| this.italic())
                            .map(|this| {
                                if still == STILL {
                                    this.line_clamp(2).text_ellipsis()
                                } else {
                                    this.truncate()
                                }
                            })
                            .child(synopsis),
                    ),
            )
            .children(mark)
    }
}

#[cfg(test)]
mod tests {
    use super::{first, offset, visible};
    use core::prelude::v1::test;
    use gpui_kit::px;
    use watchpile_server::api::Group;

    fn groups(list: &[(i64, Option<i64>)]) -> Vec<Group> {
        let group = |(number, count): &(i64, Option<i64>)| Group {
            number: *number,
            name: format!("Season {number}"),
            count: *count,
            art: None,
        };
        list.iter().map(group).collect()
    }

    #[test]
    fn a_group_starts_where_the_ones_before_it_end() {
        let seasons = groups(&[(0, Some(4)), (1, Some(7)), (2, Some(13)), (3, None)]);
        assert_eq!(offset(&seasons, 1), Some(0));
        assert_eq!(offset(&seasons, 2), Some(7));
        assert_eq!(offset(&seasons, 3), Some(20));
        // Os especiais não contam, e depois de um grupo sem tamanho não se sabe.
        assert_eq!(offset(&seasons, 0), None);
        assert_eq!(offset(&seasons, 4), None);
    }

    #[test]
    fn opens_on_the_first_group_that_is_not_the_specials() {
        assert_eq!(first(&groups(&[(3, None), (0, None), (1, None)])), Some(1));
        assert_eq!(first(&groups(&[(0, None)])), Some(0));
        assert_eq!(first(&[]), None);
    }

    #[test]
    fn draws_only_the_rows_on_screen() {
        let shown = |top, start| visible(px(top), px(start)..px(start + 800.), px(100.), 1000);
        assert_eq!(shown(600., 0.), 0..2);
        assert_eq!(shown(600., 1050.), 4..13);
        // A lista ainda não chegou à tela, ou já passou.
        assert_eq!(shown(2000., 0.), 0..0);
        assert_eq!(shown(0., 200_000.), 1000..1000);
    }
}
