//! O que a busca trouxe, ou por que ela não trouxe nada.
use super::{Event, Search};
use crate::assets::icon;
use crate::client::Failure;
use crate::copy::form::YEAR_UNKNOWN;
use crate::copy::settings::open;
use crate::copy::{error, search as copy};
use crate::library::fit::Grid;
use crate::library::skeleton;
use crate::library::title::{CardLook, catalog_card};
use crate::settings::remedy;
use crate::shell::room;
use crate::theme::{ActivePalette as _, RADIUS_SM};
use crate::widgets::notice;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{Found, Obstacle, Refusal, Relation};

impl Search {
    pub(super) fn hold_covers(&self, window: &mut Window, cx: &mut Context<Self>) {
        let grid = Grid::new(room(window, cx), false);
        self.covers.update(cx, |covers, cx| {
            let found = self.answer.iter().flat_map(|(_, answer)| &answer.results);
            let art = (0..).zip(found);
            let art = art.filter_map(|(index, found)| Some((index, found.art.as_deref()?)));
            covers.hold(art, grid.card, window, cx);
        });
    }

    /// Quantos vieram e de onde. Fica no mesmo lugar em todo estado: é na recusa que
    /// trocar de fonte resolve.
    pub(super) fn strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let palette = cx.palette();
        let picker = self.source_picker(self.info()?, cx)?;
        let results = self.answer.as_ref().map(|(_, results)| results);
        let credit = results.and_then(|results| results.provider.attribution.clone());
        let count = results.map(|results| copy::count(results.results.len()));
        let strip = div()
            .min_h_9()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .id("count")
                    .flex_1()
                    .text_size(px(14.))
                    .text_color(palette.faint)
                    .when_some(count, |this, count| {
                        this.role(Role::Status)
                            .aria_label(count.clone())
                            .child(count)
                    })
                    .test_support(),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .child(copy::SOURCE),
            )
            .child(picker);
        Some(div().pb_4().child(strip).children(credit.map(|credit| {
            div()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(credit)
        })))
    }

    /// O que a tela já sabe responder vem antes do que ela espera.
    pub(super) fn content(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let source = self.info().and_then(|info| self.sources.current(info));
        if self.info().is_some() && source.is_none() {
            return Some(self.no_source(cx));
        }
        if let Some(failure) = &self.failure {
            return Some(match failure {
                Failure::Unsearchable(refusal) => self.refusal(refusal, cx),
                _ => self.broken(cx),
            });
        }
        if self.typed(cx).is_empty() {
            return source.map(|source| self.idle(&source.name, cx));
        }
        if self.skeleton {
            return Some(skeleton(room(window, cx)));
        }
        let (query, results) = self.answer.as_ref()?;
        if results.results.is_empty() {
            return Some(self.no_results(&query.term, &results.provider.name, cx));
        }
        Some(self.results(window, cx))
    }

    fn plural(&self) -> &str {
        self.info().map_or("", |info| &info.resolved.plural)
    }

    fn by_hand(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new("add-by-hand")
            .label(label)
            .on_click(cx.listener(|this, _, window, cx| this.add_by_hand(window, cx)))
    }

    fn to_library(&self, label: &'static str, term: String, cx: &mut Context<Self>) -> Button {
        Button::new("to-library")
            .ghost()
            .label(label)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::Library(term.clone()))))
    }

    fn again(&self, cx: &mut Context<Self>) -> Button {
        Button::new("search-again")
            .outline()
            .label(error::RETRY)
            .on_click(cx.listener(|this, _, _, cx| this.retry(cx)))
    }

    /// Onde o admin resolve. Vem primeiro: é a saída que faz a busca voltar.
    fn set_up(&self, obstacle: Obstacle, cx: &mut Context<Self>) -> Option<Button> {
        let section = remedy(obstacle).filter(|_| self.is_admin)?;
        Some(
            Button::new("set-up")
                .outline()
                .label(open(section))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Event::SetUp(section)))),
        )
    }

    fn idle(&self, source: &str, cx: &mut Context<Self>) -> Div {
        let body = copy::idle_body(self.plural(), source);
        notice(copy::IDLE, body, cx.palette().line, cx).child(self.to_library(
            copy::IDLE_LIBRARY,
            String::new(),
            cx,
        ))
    }

    fn no_source(&self, cx: &mut Context<Self>) -> Div {
        let title = copy::no_source_for(self.plural());
        let actions = div()
            .mt_1()
            .flex()
            .gap_2()
            .children(self.set_up(Obstacle::NoProvider, cx))
            .child(self.by_hand(copy::ADD_BY_HAND, cx).outline());
        notice(title, copy::NO_SOURCE_BODY, cx.palette().line, cx).child(actions)
    }

    fn no_results(&self, term: &str, source: &str, cx: &mut Context<Self>) -> Div {
        let title = copy::no_results(term);
        let body = copy::no_results_body(source, self.plural());
        notice(title, body, cx.palette().line, cx)
            .child(self.by_hand(copy::ADD_IT_BY_HAND, cx).outline())
    }

    fn broken(&self, cx: &mut Context<Self>) -> Div {
        let (title, body) = copy::BROKEN;
        notice(title, body, cx.palette().danger.opacity(0.4), cx).child(self.again(cx))
    }

    /// A recusa tem a gravidade do fato: só é erro onde há o que arrumar.
    fn refusal(&self, refusal: &Refusal, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let Refusal {
            reason,
            message,
            provider_message,
        } = refusal;
        let outline = match reason {
            Obstacle::ProviderRefused | Obstacle::Unreachable => palette.danger.opacity(0.4),
            _ => palette.line,
        };
        let again = !matches!(reason, Obstacle::NoProvider | Obstacle::NotConfigured);
        let source = self.info().and_then(|info| self.sources.current(info));
        // A frase é do provedor, e vem como citação para não parecer nossa.
        let quote = provider_message.as_ref().zip(source).map(|(said, source)| {
            div()
                .max_w(px(448.))
                .pl_3()
                .border_l_2()
                .border_color(palette.line)
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(said.clone())
                .child(div().mt_1().child(copy::said_by(&source.name)))
        });
        let term = self.typed(cx);
        let actions = div()
            .mt_1()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .children(self.set_up(*reason, cx))
            .when(again, |this| this.child(self.again(cx)))
            .when(again && !term.is_empty(), |this| {
                this.child(self.to_library(copy::SEARCH_LIBRARY, term, cx))
            })
            .when(!again, |this| {
                this.child(self.by_hand(copy::ADD_BY_HAND, cx).outline())
            });
        notice(copy::refusal(*reason), message.clone(), outline, cx)
            .children(quote)
            .child(actions)
    }

    fn results(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let grid = Grid::new(room(window, cx), false);
        let answer = self.answer.as_ref();
        let cards = answer.into_iter().flat_map(|(query, answer)| {
            (0..).zip(&answer.results).map(|(index, found)| {
                let owned = answer.owned.get(&found.external_id).copied();
                (index, found, &query.media_type, owned)
            })
        });
        let cards: Vec<_> = cards
            .map(|(index, found, media_type, owned)| {
                div()
                    .w(px(grid.slot))
                    .flex()
                    .flex_none()
                    .justify_center()
                    .child(self.card(index, found, media_type, owned, grid.card, cx))
            })
            .collect();
        div().flex().flex_wrap().gap(px(grid.gap)).children(cards)
    }

    fn card(
        &self,
        index: usize,
        found: &Found,
        media_type: &str,
        owned: Option<i64>,
        at: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let image = self.covers.read(cx).image(index as i64);
        let look = |line, taken| CardLook {
            title: &found.title,
            line,
            image,
            at,
            small: false,
            taken,
        };
        if let Some(id) = owned {
            let palette = cx.palette();
            let seal = div()
                .absolute()
                .top_1p5()
                .right_1p5()
                .p_1()
                .rounded(RADIUS_SM)
                .bg(palette.glass)
                .child(icon("icons/check.svg", 14., palette.ink));
            let open = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.open_owned(id, cx);
            });
            let look = look(copy::OWNED.to_owned(), true);
            return catalog_card(("owned", index), look, open, cx).child(seal);
        }
        let year = found.year.map(|year| year.to_string());
        let year = year.unwrap_or(YEAR_UNKNOWN.to_owned());
        let line = match &found.subtype {
            Some(subtype) => format!("{year} · {subtype}"),
            None => year,
        };
        let title = Relation {
            kind: None,
            provider: found.provider.clone(),
            external_id: found.external_id.clone(),
            media_type: media_type.to_owned(),
            title: found.title.clone(),
            year: found.year,
            art: found.art.clone(),
        };
        let open = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
            let types = this
                .vocabulary
                .offered(std::slice::from_ref(&title.media_type));
            cx.emit(Event::Open(Box::new(title.clone()), types));
        });
        catalog_card(("found", index), look(line, false), open, cx)
    }
}
