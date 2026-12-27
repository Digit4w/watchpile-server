//! Onde este servidor procura obras: a lista dos provedores, e a folha de cada um.
mod form;

use super::{Event, Panel, SHEET, Section, header, intro, signed_out, toggle, unreadable};
use crate::assets::icon;
use crate::client::{Client, Result};
use crate::copy::settings::providers as copy;
use crate::theme::ActivePalette as _;
use crate::widgets::{Pressable, notice, pressable};
use form::Saved;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use watchpile_server::api::{CredentialSource, MediaType, Provider};

/// O que um provedor pede do admin.
#[derive(Clone, Copy, PartialEq)]
enum Condition {
    /// Sem uma chave ele não responde.
    Missing,
    /// Responde com a chave do produto, que é de todo mundo.
    Embedded,
}

fn condition(provider: &Provider) -> Option<Condition> {
    let embedded = |source| source == CredentialSource::Embedded;
    if !provider.ready {
        Some(Condition::Missing)
    } else if provider.credentials.iter().any(|one| embedded(one.source)) {
        Some(Condition::Embedded)
    } else {
        None
    }
}

/// A condição por escrito.
fn state(provider: &Provider) -> Option<String> {
    Some(match condition(provider)? {
        Condition::Embedded => copy::EMBEDDED.to_owned(),
        Condition::Missing => {
            let missing = provider.credentials.iter().filter(|one| !one.configured);
            copy::missing(&missing.map(|one| one.label.as_str()).collect::<Vec<_>>())
        }
    })
}

/// Quantos pedem alguma coisa. O que não serve tipo nenhum está ocioso, e não conta.
pub fn pending(providers: &[Provider]) -> usize {
    let in_use = |one: &&Provider| !one.media_types.is_empty();
    let asking = |one: &&Provider| condition(one).is_some();
    providers.iter().filter(in_use).filter(asking).count()
}

/// Os tipos que ele serve, pelo nome.
fn coverage(provider: &Provider, types: &[MediaType]) -> Option<String> {
    let names: Vec<_> = provider
        .media_types
        .iter()
        .map(|slug| {
            let info = types.iter().find(|info| info.slug == *slug);
            info.map_or(slug.as_str(), |info| &info.resolved.plural)
        })
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// Sinal de condição. Não é banner: nada quebrou.
fn dot(cx: &App) -> Div {
    div()
        .size_1p5()
        .flex_none()
        .rounded_full()
        .bg(cx.palette().warning)
}

pub struct Providers {
    client: Client,
    providers: Option<Vec<Provider>>,
    types: Vec<MediaType>,
    broken: bool,
}

impl Providers {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            providers: None,
            types: Vec::new(),
            broken: false,
        }
    }

    fn edit(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let coverage = coverage(&provider, &self.types);
        let form = form::open(self.client.clone(), provider, coverage, window, cx);
        cx.subscribe(&form, |this, _, Saved(saved), cx| {
            let mut known = this.providers.iter_mut().flatten();
            if let Some(provider) = known.find(|one| one.slug == saved.slug) {
                provider.clone_from(saved);
            }
            cx.emit(Event::Configured);
            cx.notify();
        })
        .detach();
    }

    fn row(&self, index: usize, provider: &Provider, cx: &mut Context<Self>) -> Pressable {
        let palette = cx.palette();
        let state = state(provider);
        let label = match &state {
            Some(state) => format!("{}, {state}", provider.name),
            None => provider.name.clone(),
        };
        let coverage = coverage(provider, &self.types);
        let subject = provider.clone();
        pressable(("provider", index), label, true, cx)
            .w_full()
            .h(px(56.))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(14.))
            .hover(|style| style.bg(palette.raised))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(provider.name.clone()))
                    .children(state.map(|state| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_size(px(12.))
                            .text_color(palette.warning)
                            .child(dot(cx))
                            .child(div().min_w_0().truncate().child(state))
                    })),
            )
            .child(
                div()
                    .max_w(px(192.))
                    .truncate()
                    .text_color(palette.faint)
                    .when(coverage.is_none(), |this| this.italic())
                    .child(coverage.unwrap_or(copy::NO_TYPE.to_owned())),
            )
            .child(icon("icons/chevron-right.svg", 16., palette.faint))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.edit(subject.clone(), window, cx);
            }))
    }
}

impl EventEmitter<Event> for Providers {}

impl Panel for Providers {
    fn load(&mut self, cx: &mut Context<Self>) {
        self.broken = false;
        let client = self.client.clone();
        let asking =
            cx.background_spawn(
                async move { Ok((client.provider_settings()?, client.media_types()?)) },
            );
        cx.spawn(async move |this, cx| {
            let answer: Result<_> = asking.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok((providers, types)) => {
                        (this.providers, this.types) = (Some(providers), types);
                    }
                    Err(failure) => {
                        this.broken = true;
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
}

impl Render for Providers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().child(header(Section::Providers, copy::BODY, cx));
        if self.broken {
            return page.child(unreadable(cx));
        }
        let Some(providers) = &self.providers else {
            return page;
        };
        if providers.is_empty() {
            let line = cx.palette().line;
            return page.child(notice(copy::EMPTY, copy::EMPTY_BODY, line, cx));
        }
        let rows: Vec<_> = providers
            .iter()
            .enumerate()
            .map(|(index, provider)| self.row(index, provider, cx))
            .collect();
        page.child(div().mx(px(-12.)).children(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::{pending, state};
    use serde_json::json;
    use watchpile_server::api::Provider;

    fn provider(ready: bool, sources: &[&str], types: &[&str]) -> Provider {
        let credentials: Vec<_> = sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                json!({
                    "key": format!("key-{index}"),
                    "label": format!("Key {index}"),
                    "configured": *source != "none",
                    "hint": null,
                    "source": source,
                    "overridden": false,
                })
            })
            .collect();
        serde_json::from_value(json!({
            "slug": "zine",
            "name": "Zine",
            "baseUrl": "https://zine.example",
            "attribution": null,
            "authStyle": "none",
            "credentials": credentials,
            "optionValues": {},
            "options": [],
            "mediaTypes": types,
            "ready": ready,
        }))
        .unwrap()
    }

    #[test]
    fn names_what_is_missing_before_whose_key_it_is() {
        let said = |ready, sources: &[&str]| state(&provider(ready, sources, &[]));
        assert_eq!(said(true, &[]), None);
        assert_eq!(said(true, &["stored"]), None);
        assert_eq!(
            said(true, &["embedded"]),
            Some(super::copy::EMBEDDED.into())
        );
        assert_eq!(said(false, &["none"]).unwrap(), "Missing Key 0");
        let three = said(false, &["none", "embedded", "none", "none"]);
        assert_eq!(three.unwrap(), "Missing Key 0, Key 2 and Key 3");
    }

    #[test]
    fn counts_only_what_someone_uses() {
        let missing = |types: &[&str]| provider(false, &["none"], types);
        let ready = provider(true, &["stored"], &["zine"]);
        assert_eq!(pending(&[missing(&[]), ready]), 0);
        let embedded = provider(true, &["embedded"], &["zine"]);
        assert_eq!(pending(&[missing(&["zine", "game"]), embedded]), 2);
    }
}
