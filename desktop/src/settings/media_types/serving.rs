//! Quem responde pelas obras de um tipo: os provedores que o servem, e qual deles
//! responde a busca. Cada clique já grava.
use super::form::Changed;
use crate::assets::icon;
use crate::client::{Client, Failure, Result};
use crate::copy::settings::media_types as copy;
use crate::theme::ActivePalette as _;
use crate::widgets::{field, field_error, fine_print, menu_back, menu_separator, pressable};
use gpui_kit::component::button::Button;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::collections::BTreeMap;
use watchpile_server::api::{MediaType, ProviderName};

pub struct Serving {
    client: Client,
    info: MediaType,
    types: Vec<MediaType>,
    names: Vec<ProviderName>,
    open: bool,
    /// De quem se escolhe a receita. `None` é a lista dos provedores.
    picking: Option<String>,
    busy: bool,
    /// O provedor que não saiu, e quantas obras apontam para ele.
    refused: Option<(String, i64)>,
    failed: bool,
}

impl EventEmitter<Changed> for Serving {}

/// Quem pode passar a servir este tipo, e os tipos de que se copia o jeito de falar com
/// ele. Provedor sem tipo nenhum não tem o que emprestar.
fn recipes<'a>(
    types: &'a [MediaType],
    target: &MediaType,
) -> BTreeMap<&'a str, Vec<&'a MediaType>> {
    let mut recipes = BTreeMap::<_, Vec<_>>::new();
    for info in types.iter().filter(|info| info.slug != target.slug) {
        for provider in &info.providers {
            if !target.providers.contains(provider) {
                recipes.entry(provider.as_str()).or_default().push(info);
            }
        }
    }
    recipes
}

impl Serving {
    pub fn new(
        client: Client,
        info: MediaType,
        types: Vec<MediaType>,
        names: Vec<ProviderName>,
    ) -> Self {
        Self {
            client,
            info,
            types,
            names,
            open: false,
            picking: None,
            busy: false,
            refused: None,
            failed: false,
        }
    }

    fn name(&self, slug: &str) -> SharedString {
        let known = self.names.iter().find(|provider| provider.slug == slug);
        known
            .map_or(slug, |provider| &provider.name)
            .to_owned()
            .into()
    }

    fn write(
        &mut self,
        cx: &mut Context<Self>,
        request: impl FnOnce(Client, &str) -> Result<MediaType> + Send + 'static,
        refused: impl FnOnce(&mut Self, Failure) + 'static,
    ) {
        if self.busy {
            return;
        }
        (self.busy, self.failed, self.refused) = (true, false, None);
        let (client, slug) = (self.client.clone(), self.info.slug.clone());
        let writing = cx.background_spawn(async move { request(client, &slug) });
        cx.spawn(async move |this, cx| {
            let saved = writing.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match saved {
                    Ok(info) => {
                        this.info = info.clone();
                        (this.open, this.picking) = (false, None);
                        cx.emit(Changed::Saved(Box::new(info)));
                    }
                    Err(failure) => refused(this, failure),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn remove(&mut self, provider: String, cx: &mut Context<Self>) {
        let asked = provider.clone();
        self.write(
            cx,
            move |client, slug| client.stop_serving(slug, &asked),
            |this, failure| match failure {
                Failure::InUse(count) => this.refused = Some((provider, count)),
                _ => this.failed = true,
            },
        );
    }

    fn provider(&self, index: usize, slug: &str, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let (name, provider) = (self.name(slug), slug.to_owned());
        let refused = self.refused.as_ref().filter(|(refused, _)| refused == slug);
        div()
            .child(
                div()
                    .h_9()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(14.))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(
                        pressable(
                            ("stop-using", index),
                            copy::stop_using(&name),
                            !self.busy,
                            cx,
                        )
                        .size_8()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .hover(|style| style.bg(palette.raised))
                        .child(icon("icons/x.svg", 14., palette.faint))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove(provider.clone(), cx);
                        })),
                    ),
            )
            .children(
                refused.map(|(_, count)| field_error("still-linked", copy::linked(*count), cx)),
            )
    }

    /// A lista das receitas abre no lugar da dos provedores.
    fn offer(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let recipes = recipes(&self.types, &self.info);
        let row = |id: (&'static str, usize), label: SharedString, cx: &App| {
            pressable(id, label.clone(), !self.busy, cx)
                .role(Role::MenuItem)
                .w_full()
                .h_9()
                .flex()
                .items_center()
                .px_2()
                .text_size(px(14.))
                .text_color(palette.muted)
                .hover(|style| style.bg(palette.raised).text_color(palette.ink))
                .child(div().flex_1().min_w_0().truncate().child(label))
        };
        let picking = self.picking.as_deref();
        let Some((provider, types)) = picking.and_then(|slug| recipes.get_key_value(slug)) else {
            return div().children(recipes.keys().enumerate().map(|(index, slug)| {
                let provider = (*slug).to_owned();
                row(("provider", index), self.name(slug), cx)
                    .child(icon("icons/chevron-right.svg", 12., palette.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.picking = Some(provider.clone());
                        cx.notify();
                    }))
            }));
        };
        div()
            .child(menu_back(cx).on_click(cx.listener(|this, _, _, cx| {
                this.picking = None;
                cx.notify();
            })))
            .child(
                fine_print(copy::like(&self.name(provider)), cx)
                    .px_2()
                    .py_1(),
            )
            .children(types.iter().enumerate().map(|(index, info)| {
                let (provider, like) = ((*provider).to_owned(), info.slug.clone());
                row(("like", index), info.resolved.plural.clone().into(), cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let (provider, like) = (provider.clone(), like.clone());
                        this.write(
                            cx,
                            move |client, slug| client.serve(slug, &provider, &like),
                            |this, _| this.failed = true,
                        );
                    },
                ))
            }))
            .child(menu_separator(cx))
            .child(fine_print(copy::LIKE_HINT, cx).px_2().pb_1())
    }

    fn add(&self, cx: &mut Context<Self>) -> AnyElement {
        if recipes(&self.types, &self.info).is_empty() {
            return fine_print(copy::NOTHING_TO_ADD, cx).into_any_element();
        }
        let (toggle, content) = (cx.entity(), cx.entity());
        div()
            .flex()
            .child(
                Popover::new("provider-menu")
                    .trigger(
                        Button::new("add-provider")
                            .outline()
                            .small()
                            .label(copy::ADD_PROVIDER)
                            .selected(self.open),
                    )
                    .open(self.open)
                    .on_open_change(move |open, _, cx| {
                        toggle.update(cx, |this, cx| {
                            (this.open, this.picking) = (*open, None);
                            cx.notify();
                        });
                    })
                    .w(px(256.))
                    .p_1()
                    .content(move |_, _, cx| content.update(cx, |this, cx| this.offer(cx))),
            )
            .into_any_element()
    }

    fn source(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let current = self.info.effective_provider.as_ref();
        let options = self.info.providers.iter().map(Some).chain([None]);
        let options: Vec<_> = options
            .enumerate()
            .map(|(index, slug)| {
                let on = slug == current;
                let (label, body) = match slug {
                    Some(slug) => (self.name(slug), on.then_some(copy::CHOSEN)),
                    None => (copy::NO_SOURCE.into(), Some(copy::NO_SOURCE_BODY)),
                };
                let choice = slug.cloned();
                pressable(("source", index), label.clone(), !self.busy, cx)
                    .role(Role::RadioButton)
                    .aria_toggled(on.into())
                    .py_1p5()
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .child(
                        div()
                            .mt_0p5()
                            .size_4()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(if on { palette.ink } else { palette.line })
                            .when(on, |this| {
                                this.bg(palette.ink)
                                    .child(div().size_1p5().rounded_full().bg(palette.surface))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(14.)).child(label))
                            .children(body.map(|body| fine_print(body, cx))),
                    )
                    .when(!on, |this| {
                        this.on_click(cx.listener(move |this, _, _, cx| {
                            let choice = json!({ "defaultProvider": choice });
                            this.write(
                                cx,
                                move |client, slug| client.edit_type(slug, choice),
                                |this, _| this.failed = true,
                            );
                        }))
                    })
            })
            .collect();
        field(copy::SOURCE, cx)
            .child(div().children(options))
            .child(fine_print(copy::SOURCE_HINT, cx))
    }
}

impl Render for Serving {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.palette().line;
        let providers = &self.info.providers;
        let rows: Vec<_> = providers
            .iter()
            .enumerate()
            .map(|(index, slug)| self.provider(index, slug, cx))
            .collect();
        let source = match providers.as_slice() {
            [] => None,
            [_] => Some(fine_print(copy::ONLY_SOURCE, cx)),
            _ => Some(
                self.source(cx)
                    .mt_3()
                    .pt_5()
                    .border_t_1()
                    .border_color(line),
            ),
        };
        field(copy::PROVIDERS, cx)
            .children(rows)
            .when(self.info.providers.is_empty(), |this| {
                this.child(fine_print(copy::NO_PROVIDER, cx))
            })
            .child(self.add(cx))
            .when(self.failed, |this| {
                this.child(field_error("not-served", copy::FAILED, cx))
            })
            .children(source)
    }
}

#[cfg(test)]
mod tests {
    use super::recipes;
    use serde_json::json;
    use watchpile_server::api::MediaType;

    fn served(slug: &str, providers: &[&str]) -> MediaType {
        serde_json::from_value(json!({
            "slug": slug, "icon": "shapes", "countsProgress": true, "tracksTime": false,
            "providers": providers, "effectiveProvider": null, "entryCount": 0,
            "name": slug, "plural": slug, "progressUnit": null, "names": {},
        }))
        .unwrap()
    }

    #[test]
    fn only_a_recipe_that_already_works_is_on_offer() {
        let types = [
            served("anime", &["anilist", "kitsu"]),
            served("manga", &["anilist"]),
            served("novel", &["kitsu"]),
        ];
        let offered = |target: &MediaType| {
            recipes(&types, target)
                .into_iter()
                .map(|(provider, types)| {
                    let types = types.iter().map(|info| info.slug.clone()).collect();
                    (provider.to_owned(), types)
                })
                .collect::<Vec<(String, Vec<String>)>>()
        };
        // O tipo não copia de si mesmo, nem ganha quem já tem.
        assert_eq!(
            offered(&types[2]),
            [("anilist".into(), vec!["anime".into(), "manga".into()])]
        );
        assert_eq!(offered(&types[0]), []);
        assert_eq!(offered(&served("game", &[])).len(), 2);
    }
}
