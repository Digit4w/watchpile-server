//! A folha de um tipo. O que é texto fica por idioma, e o resto embaixo da divisória.
use super::icons::IconPicker;
use super::serving::Serving;
use super::{SHEET, Template, intro};
use crate::client::{Client, Result};
use crate::copy::{entry::CANCEL, settings::media_types as copy, setup::LANGUAGES};
use crate::theme::ActivePalette as _;
use crate::widgets::{field, field_error, fine_print, segment, segments};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use watchpile_server::api::{LocalizedName, MediaType, Names, ProviderName};

pub enum Subject {
    /// Pode começar por um modelo.
    New(Option<Box<Template>>),
    Existing(Box<MediaType>),
}

pub enum Changed {
    Saved(Box<MediaType>),
    Removed(String),
}

/// O nome num idioma.
struct Draft {
    locale: String,
    name: Entity<InputState>,
    plural: Entity<InputState>,
    unit: Entity<InputState>,
}

pub struct TypeForm {
    client: Client,
    /// `None` enquanto o tipo não existe.
    existing: Option<MediaType>,
    icons: Entity<IconPicker>,
    counts_progress: bool,
    tracks_time: bool,
    names: Vec<Draft>,
    /// O idioma à vista.
    current: usize,
    serving: Option<Entity<Serving>>,
    saving: bool,
    failed: Option<&'static str>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Changed> for TypeForm {}

/// O que se escreveu até aqui, já aparado.
fn texts(names: &[Draft], cx: &App) -> Vec<(String, LocalizedName)> {
    let typed = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
    names
        .iter()
        .map(|draft| {
            let unit = typed(&draft.unit);
            let text = LocalizedName {
                name: typed(&draft.name),
                plural: typed(&draft.plural),
                progress_unit: (!unit.is_empty()).then_some(unit),
            };
            (draft.locale.clone(), text)
        })
        .collect()
}

/// Os idiomas que se gravam, ou por que ainda não dá. O que ficou em branco sai do
/// tipo, e pela metade não se grava: sumiria o que a pessoa escreveu.
fn complete(texts: Vec<(String, LocalizedName)>) -> std::result::Result<Names, String> {
    let half = |text: &LocalizedName| text.name.is_empty() != text.plural.is_empty();
    if let Some((locale, _)) = texts.iter().find(|(_, text)| half(text)) {
        return Err(copy::half_filled(&language(locale)));
    }
    let names: Names = texts
        .into_iter()
        .filter(|(_, text)| !text.name.is_empty())
        .collect();
    if names.is_empty() {
        return Err(copy::NEEDS_LANGUAGE.to_owned());
    }
    Ok(names)
}

fn language(locale: &str) -> String {
    let known = LANGUAGES.iter().find(|(code, _)| *code == locale);
    known.map_or(locale, |(_, name)| name).to_owned()
}

impl TypeForm {
    fn new(
        client: Client,
        subject: Subject,
        types: Vec<MediaType>,
        providers: Vec<ProviderName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (existing, icon, counts_progress, tracks_time, names) = match subject {
            Subject::New(None) => (None, None, true, false, Names::new()),
            Subject::New(Some(template)) => (
                None,
                Some(template.icon),
                template.counts_progress,
                template.tracks_time,
                template.names,
            ),
            Subject::Existing(info) => (
                Some(info.as_ref().clone()),
                Some(info.icon),
                info.counts_progress,
                info.tracks_time,
                info.names,
            ),
        };
        // Gravar troca o conjunto inteiro, então o idioma que o produto não fala e o
        // tipo tem também aparece.
        let product = LANGUAGES.iter().map(|(locale, _)| (*locale).to_owned());
        let others = names
            .keys()
            .filter(|locale| LANGUAGES.iter().all(|(known, _)| *known != locale.as_str()));
        let mut subscriptions = Vec::new();
        let names = product
            .chain(others.cloned())
            .map(|locale| {
                let text = names.get(&locale);
                let mut input = |value: Option<&String>, placeholder: &'static str| {
                    let value = value.cloned().unwrap_or_default();
                    let input = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(value)
                            .placeholder(placeholder)
                    });
                    subscriptions.push(cx.subscribe_in(
                        &input,
                        window,
                        |this: &mut Self, _, event: &InputEvent, window, cx| {
                            if matches!(event, InputEvent::PressEnter { .. }) {
                                this.submit(window, cx);
                            }
                            cx.notify();
                        },
                    ));
                    input
                };
                Draft {
                    name: input(text.map(|text| &text.name), ""),
                    plural: input(text.map(|text| &text.plural), ""),
                    unit: input(
                        text.and_then(|text| text.progress_unit.as_ref()),
                        copy::UNIT_PLACEHOLDER,
                    ),
                    locale,
                }
            })
            .collect();
        let icons = cx.new(|cx| IconPicker::new(icon, window, cx));
        subscriptions.push(cx.observe(&icons, |_, _, cx| cx.notify()));
        let serving = existing.clone().map(|info| {
            let serving = cx.new(|_| Serving::new(client.clone(), info, types, providers));
            subscriptions.push(cx.subscribe(&serving, |_, _, change: &Changed, cx| {
                if let Changed::Saved(info) = change {
                    cx.emit(Changed::Saved(info.clone()));
                }
            }));
            serving
        });
        Self {
            client,
            existing,
            icons,
            counts_progress,
            tracks_time,
            names,
            current: 0,
            serving,
            saving: false,
            failed: None,
            _subscriptions: subscriptions,
        }
    }

    /// O ícone e os nomes, ou o que falta.
    fn ready(&self, cx: &App) -> std::result::Result<(String, Names), String> {
        let names = complete(texts(&self.names, cx))?;
        let icon = self.icons.read(cx).chosen.clone();
        Ok((icon.ok_or_else(|| copy::NEEDS_ICON.to_owned())?, names))
    }

    /// Manda, e fecha a folha se o servidor aceitou.
    fn write(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        failed: &'static str,
        request: impl FnOnce(Client) -> Result<Changed> + Send + 'static,
    ) {
        (self.saving, self.failed) = (true, None);
        let client = self.client.clone();
        let writing = cx.background_spawn(async move { request(client) });
        cx.spawn_in(window, async move |this, cx| {
            let change = writing.await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match change {
                    Ok(change) => {
                        cx.emit(change);
                        window.close_sheet(cx);
                    }
                    Err(_) => this.failed = Some(failed),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok((icon, names)) = self.ready(cx) else {
            return;
        };
        if self.saving {
            return;
        }
        let info = json!({
            "icon": icon,
            "names": names,
            "countsProgress": self.counts_progress,
            "tracksTime": self.tracks_time,
        });
        let slug = self.existing.as_ref().map(|info| info.slug.clone());
        self.write(window, cx, copy::FAILED, move |client| {
            let saved = match slug {
                Some(slug) => client.edit_type(&slug, info),
                None => client.add_type(info),
            };
            Ok(Changed::Saved(Box::new(saved?)))
        });
    }

    fn languages(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let options: Vec<_> = texts(&self.names, cx)
            .into_iter()
            .enumerate()
            .map(|(index, (locale, text))| {
                let missing = text.name.is_empty() && text.plural.is_empty();
                let label = if missing {
                    copy::missing(&language(&locale))
                } else {
                    language(&locale)
                };
                segment(("language", index), label, index == self.current, cx)
                    .child(locale)
                    .when(missing, |this| {
                        this.child(div().size_1p5().rounded_full().bg(palette.warning))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.current = index;
                        cx.notify();
                    }))
            })
            .collect();
        segments(options, cx)
    }

    fn text(&self, cx: &App) -> Div {
        let draft = &self.names[self.current];
        let input = |id, label, hint, input: &Entity<InputState>| {
            field(label, cx)
                .child(Input::new(input).id(id).aria_label(label))
                .child(fine_print(hint, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(input("type-name", copy::NAME, copy::NAME_HINT, &draft.name))
            .child(input(
                "type-plural",
                copy::PLURAL,
                copy::PLURAL_HINT,
                &draft.plural,
            ))
            .child(input("type-unit", copy::UNIT, copy::UNIT_HINT, &draft.unit))
    }

    fn removal(&self, info: &MediaType, cx: &mut Context<Self>) -> Div {
        let danger = cx.palette().danger;
        let (count, slug) = (info.entry_count, info.slug.clone());
        let button = Button::new("delete-type").outline().label(copy::DELETE);
        let button = if count > 0 {
            button.disabled(true)
        } else {
            button
                .text_color(danger)
                .border_color(danger.opacity(0.5))
                .disabled(self.saving)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let slug = slug.clone();
                    this.write(window, cx, copy::NOT_DELETED, move |client| {
                        client.remove_type(&slug)?;
                        Ok(Changed::Removed(slug))
                    });
                }))
        };
        let why = if count > 0 {
            copy::in_use(count)
        } else {
            copy::UNUSED.to_owned()
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().child(button))
            .child(fine_print(why, cx))
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let missing = self.ready(cx).err();
        let label = if self.existing.is_some() {
            copy::SAVE
        } else {
            copy::CREATE
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .children(missing.clone().map(|missing| {
                div()
                    .id("missing")
                    .role(Role::Status)
                    .aria_label(missing.clone())
                    .child(fine_print(missing, cx))
                    .test_support()
            }))
            .child(
                Button::new("save-type")
                    .primary()
                    .w_full()
                    .label(label)
                    .disabled(self.saving || missing.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                Button::new("cancel-type")
                    .outline()
                    .w_full()
                    .label(CANCEL)
                    .on_click(|_, window, cx| window.close_sheet(cx)),
            )
    }
}

fn toggle(
    id: &'static str,
    label: &'static str,
    body: &'static str,
    on: bool,
    cx: &App,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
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
                .child(div().text_size(px(14.)).child(label))
                .child(fine_print(body, cx)),
        )
        .child(
            Switch::new(id)
                .accessibility_label(label)
                .checked(on)
                .on_click(change),
        )
}

impl Render for TypeForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.palette().line;
        let below = || div().pt_5().border_t_1().border_color(line);
        let (counts, times) = (self.counts_progress, self.tracks_time);
        let removal = self.existing.as_ref().map(|info| self.removal(info, cx));
        div()
            .flex()
            .flex_col()
            .gap_5()
            .pb_4()
            .child(intro(copy::FORM_BODY, cx))
            .child(self.languages(cx))
            .child(self.text(cx))
            .child(
                below()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(field(copy::ICON, cx).child(self.icons.clone()))
                    .child(toggle(
                        "counts-progress",
                        copy::COUNTS,
                        copy::counts(counts),
                        counts,
                        cx,
                        cx.listener(|this, on: &bool, _, cx| {
                            this.counts_progress = *on;
                            cx.notify();
                        }),
                    ))
                    .child(toggle(
                        "tracks-time",
                        copy::TIMES,
                        copy::times(times),
                        times,
                        cx,
                        cx.listener(|this, on: &bool, _, cx| {
                            this.tracks_time = *on;
                            cx.notify();
                        }),
                    )),
            )
            .children(self.serving.clone().map(|serving| below().child(serving)))
            .children(removal.map(|removal| below().child(removal)))
            .children(
                self.failed
                    .map(|failed| field_error("form-error", failed, cx)),
            )
    }
}

pub fn open(
    client: Client,
    subject: Subject,
    types: Vec<MediaType>,
    providers: Vec<ProviderName>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TypeForm> {
    let form = cx.new(|cx| TypeForm::new(client, subject, types, providers, window, cx));
    let (sheet, name) = (form.clone(), form.read(cx).names[0].name.clone());
    let title = if form.read(cx).existing.is_some() {
        copy::EDIT
    } else {
        copy::NEW
    };
    window.open_sheet(cx, move |panel, _, cx| {
        let footer = sheet.update(cx, |form, cx| form.footer(cx));
        panel
            .size(SHEET)
            .resizable(false)
            .bg(cx.palette().card)
            .title(title)
            .child(sheet.clone())
            .footer(footer)
    });
    name.update(cx, |input, cx| input.focus(window, cx));
    form
}

#[cfg(test)]
mod tests {
    use super::{complete, copy};
    use watchpile_server::api::LocalizedName;

    fn text(locale: &str, name: &str, plural: &str) -> (String, LocalizedName) {
        let text = LocalizedName {
            name: name.into(),
            plural: plural.into(),
            progress_unit: None,
        };
        (locale.into(), text)
    }

    #[test]
    fn one_whole_language_is_enough_and_half_of_one_is_not() {
        let saved = |texts: &[_]| {
            complete(texts.to_vec()).map(|names| names.into_keys().collect::<Vec<_>>())
        };
        let (blank, whole) = (text("en", "", ""), text("pt-BR", "Mangá", "Mangás"));
        assert_eq!(saved(&[blank.clone(), whole.clone()]).unwrap(), ["pt-BR"]);
        assert_eq!(saved(&[blank]).unwrap_err(), copy::NEEDS_LANGUAGE);
        for half in [text("en", "Manga", ""), text("en", "", "Manga")] {
            let why = saved(&[half, whole.clone()]).unwrap_err();
            assert_eq!(why, copy::half_filled("English"));
        }
    }
}
