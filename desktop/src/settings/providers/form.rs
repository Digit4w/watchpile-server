//! A folha de um provedor: as chaves dele, as opções e o teste da conexão.
use super::{SHEET, copy, dot, intro, toggle};
use crate::assets::icon;
use crate::client::Client;
use crate::copy::entry::CANCEL;
use crate::theme::ActivePalette as _;
use crate::widgets::{field, field_error, fine_print};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable as _, WindowExt as _};
use gpui_kit::*;
use serde_json::{Map, Value, json};
use watchpile_server::api::{
    CredentialSource, CredentialState, OptionSpec, Probed, Provider, credential_variable,
};

pub struct Saved(pub Box<Provider>);

/// Uma credencial. O campo nasce vazio, porque o servidor nunca devolve a chave.
struct Key {
    state: CredentialState,
    input: Entity<InputState>,
    /// Marcada para apagar, à espera do `Save`.
    removing: bool,
}

enum Choice {
    Switch(bool),
    Text(Entity<InputState>),
}

/// O teste da conexão.
enum Probe {
    Idle,
    /// Largar a tarefa descarta a resposta.
    Asking(#[allow(dead_code)] Task<()>),
    Answered(Probed),
    Unsent,
}

pub struct ProviderForm {
    client: Client,
    provider: Provider,
    /// Os tipos que ele serve, por escrito.
    coverage: Option<String>,
    keys: Vec<Key>,
    options: Vec<(OptionSpec, Choice)>,
    probe: Probe,
    saving: bool,
    failed: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Saved> for ProviderForm {}

/// A variável de ambiente que fixou a chave.
fn variable(provider: &str, state: &CredentialState) -> String {
    let name = credential_variable(provider, &state.key);
    match state.source {
        CredentialSource::File => format!("{name}_FILE"),
        _ => name,
    }
}

impl ProviderForm {
    fn new(
        client: Client,
        provider: Provider,
        coverage: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let mut input = |value: String, placeholder: String| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .placeholder(placeholder)
            });
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit(window, cx),
                    // A resposta era sobre o que estava escrito antes.
                    InputEvent::Change => {
                        this.probe = Probe::Idle;
                        cx.notify();
                    }
                    _ => {}
                },
            ));
            input
        };
        let keys = provider
            .credentials
            .iter()
            .map(|state| {
                let empty = if state.overridden { "" } else { copy::PASTE };
                Key {
                    input: input(
                        String::new(),
                        state.hint.clone().unwrap_or(empty.to_owned()),
                    ),
                    state: state.clone(),
                    removing: false,
                }
            })
            .collect();
        let options = provider
            .options
            .iter()
            .map(|option| {
                let value = provider.option_values.get(&option.key);
                let value = value.unwrap_or(&option.default);
                let choice = if option.kind == "boolean" {
                    Choice::Switch(value.as_bool().unwrap_or_default())
                } else {
                    let text = value.as_str().unwrap_or_default().to_owned();
                    Choice::Text(input(text, String::new()))
                };
                (option.clone(), choice)
            })
            .collect();
        Self {
            client,
            provider,
            coverage,
            keys,
            options,
            probe: Probe::Idle,
            saving: false,
            failed: false,
            _subscriptions: subscriptions,
        }
    }

    /// Só o que se mexeu. Campo vazio é chave que fica, e chave vazia é a que se apaga.
    fn credentials(&self, cx: &App) -> Map<String, Value> {
        self.keys
            .iter()
            .filter_map(|key| {
                // Marcar para apagar esvazia o campo e o trava.
                let value = key.input.read(cx).value().trim().to_owned();
                (key.removing || !value.is_empty()).then(|| (key.state.key.clone(), value.into()))
            })
            .collect()
    }

    fn choices(&self, cx: &App) -> Map<String, Value> {
        self.options
            .iter()
            .filter_map(|(option, choice)| {
                let value = match choice {
                    Choice::Switch(on) => Value::from(*on),
                    Choice::Text(input) => input.read(cx).value().trim().into(),
                };
                let saved = self.provider.option_values.get(&option.key);
                (value != *saved.unwrap_or(&option.default)).then(|| (option.key.clone(), value))
            })
            .collect()
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let changes: Map<String, Value> = [
            ("credentials", self.credentials(cx)),
            ("options", self.choices(cx)),
        ]
        .into_iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(name, values)| (name.to_owned(), values.into()))
        .collect();
        if changes.is_empty() {
            window.close_sheet(cx);
            return;
        }
        (self.saving, self.failed) = (true, false);
        let (client, slug) = (self.client.clone(), self.provider.slug.clone());
        let writing =
            cx.background_spawn(async move { client.configure_provider(&slug, changes.into()) });
        cx.spawn_in(window, async move |this, cx| {
            let saved = writing.await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match saved {
                    Ok(provider) => {
                        cx.emit(Saved(Box::new(provider)));
                        window.close_sheet(cx);
                    }
                    Err(_) => this.failed = true,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        let (client, slug) = (self.client.clone(), self.provider.slug.clone());
        let credentials = json!(self.credentials(cx));
        let asking = cx.background_spawn(async move { client.test_provider(&slug, credentials) });
        self.probe = Probe::Asking(cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |this, cx| {
                this.probe = answer.map_or(Probe::Unsent, Probe::Answered);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn key(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let key = &self.keys[index];
        let (state, removing) = (&key.state, key.removing);
        let input = Input::new(&key.input)
            .id(("credential", index))
            .aria_label(state.label.clone())
            .disabled(state.overridden || removing);
        let box_ = field(state.label.clone(), cx);
        if state.overridden {
            let lock = icon("icons/lock.svg", 14., palette.faint);
            let why = copy::locked_by(&variable(&self.provider.slug, state));
            return box_.child(input.suffix(lock)).child(fine_print(why, cx));
        }
        // Só a chave gravada aqui se apaga daqui.
        let removal = (state.source == CredentialSource::Stored).then(|| {
            let button = Button::new(("remove-credential", index)).outline();
            let button = if removing {
                button.label(copy::UNDO)
            } else {
                button
                    .label(copy::REMOVE)
                    .text_color(palette.danger)
                    .border_color(palette.danger.opacity(0.5))
            };
            button.on_click(cx.listener(move |this, _, window, cx| {
                let key = &mut this.keys[index];
                key.removing = !key.removing;
                if key.removing {
                    key.input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                this.probe = Probe::Idle;
                cx.notify();
            }))
        });
        let below = if removing {
            Some(fine_print(copy::WILL_REMOVE, cx).text_color(palette.danger))
        } else {
            state.help.clone().map(|help| fine_print(help, cx))
        };
        box_.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(input))
                .children(removal),
        )
        .children(below)
    }

    fn option(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let (option, choice) = &self.options[index];
        match choice {
            Choice::Switch(on) => toggle(
                ("option", index),
                option.label.clone(),
                None,
                *on,
                cx,
                cx.listener(move |this, on: &bool, _, cx| {
                    this.options[index].1 = Choice::Switch(*on);
                    cx.notify();
                }),
            ),
            Choice::Text(input) => field(option.label.clone(), cx).child(
                Input::new(input)
                    .id(("option", index))
                    .aria_label(option.label.clone()),
            ),
        }
    }

    fn connection(&self, cx: &mut Context<Self>) -> Div {
        let palette = cx.palette();
        let asking = matches!(self.probe, Probe::Asking(_));
        let button = Button::new("test-provider")
            .outline()
            .label(if asking { copy::ASKING } else { copy::TEST })
            .disabled(asking)
            .on_click(cx.listener(|this, _, _, cx| this.test(cx)));
        let answer = match &self.probe {
            Probe::Answered(answer) => Some((answer.ok, answer.message.clone())),
            Probe::Unsent => Some((false, copy::UNSENT.to_owned())),
            _ => None,
        };
        let detail = match &self.probe {
            Probe::Answered(answer) => answer.detail.clone(),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().child(button))
            .children(answer.map(|(ok, message)| {
                let (glyph, color) = if ok {
                    ("icons/check.svg", palette.success)
                } else {
                    ("icons/x.svg", palette.danger)
                };
                div()
                    .id("connection")
                    .role(Role::Status)
                    .aria_label(message.clone())
                    .flex()
                    .items_start()
                    .gap_1p5()
                    .text_size(px(12.))
                    .text_color(color)
                    .child(div().pt_0p5().flex_none().child(icon(glyph, 14., color)))
                    .child(div().flex_1().min_w_0().child(message))
                    .test_support()
            }))
            .children(detail.map(|detail| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(fine_print(copy::RESPONSE, cx))
                    .child(
                        div()
                            .px_2p5()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(palette.line)
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .child(detail),
                    )
            }))
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Button::new("save-provider")
                    .primary()
                    .w_full()
                    .label(copy::SAVE)
                    .disabled(self.saving)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                Button::new("cancel-provider")
                    .outline()
                    .w_full()
                    .label(CANCEL)
                    .on_click(|_, window, cx| window.close_sheet(cx)),
            )
    }
}

impl Render for ProviderForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.palette().line;
        let below = || {
            div()
                .flex()
                .flex_col()
                .gap_5()
                .pt_5()
                .border_t_1()
                .border_color(line)
        };
        let embedded = super::condition(&self.provider) == Some(super::Condition::Embedded);
        let keys: Vec<_> = (0..self.keys.len())
            .map(|index| self.key(index, cx))
            .collect();
        let options: Vec<_> = (0..self.options.len())
            .map(|index| self.option(index, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .pb_4()
            .child(intro(copy::reach(self.coverage.as_deref()), cx))
            .children(embedded.then(|| {
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(dot(cx).mt_1p5())
                    .child(fine_print(copy::EMBEDDED_BODY, cx).flex_1().min_w_0())
            }))
            .children(
                keys.is_empty()
                    .then(|| fine_print(copy::NO_CREDENTIALS, cx)),
            )
            .children(keys)
            .children((!options.is_empty()).then(|| below().children(options)))
            .child(below().child(self.connection(cx)))
            .children(self.provider.attribution.clone().map(|credit| {
                below().child(field(copy::ATTRIBUTION, cx).child(fine_print(credit, cx)))
            }))
            .children(
                self.failed
                    .then(|| field_error("form-error", copy::FAILED, cx)),
            )
    }
}

pub fn open(
    client: Client,
    provider: Provider,
    coverage: Option<String>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ProviderForm> {
    let title = SharedString::from(provider.name.clone());
    let form = cx.new(|cx| ProviderForm::new(client, provider, coverage, window, cx));
    let sheet = form.clone();
    window.open_sheet(cx, move |panel, _, cx| {
        let footer = sheet.update(cx, |form, cx| form.footer(cx));
        panel
            .size(SHEET)
            .resizable(false)
            .bg(cx.palette().card)
            .title(title.clone())
            .child(sheet.clone())
            .footer(footer)
    });
    let editable = |key: &&Key| !key.state.overridden;
    if let Some(key) = form.read(cx).keys.iter().find(editable) {
        let input = key.input.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    }
    form
}

#[cfg(test)]
mod tests {
    use super::variable;
    use serde_json::json;

    #[test]
    fn names_the_variable_that_holds_the_key() {
        let held = |source: &str| {
            let state = json!({
                "key": "api_key", "label": "API key", "configured": true, "hint": null,
                "source": source, "overridden": true,
            });
            variable("zine", &serde_json::from_value(state).unwrap())
        };
        assert_eq!(held("env"), "WATCHPILE_PROVIDER_ZINE_API_KEY");
        assert_eq!(held("file"), "WATCHPILE_PROVIDER_ZINE_API_KEY_FILE");
    }
}
