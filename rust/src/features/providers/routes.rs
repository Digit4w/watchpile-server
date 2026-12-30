//! A tela de provedores. Todo mundo lê, porque a atribuição aparece para todos, e
//! só o admin configura. O segredo entra e nunca sai.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::State,
    routing::{get, patch, post},
};
use indexmap::IndexMap;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    cache,
    credentials::{self, Source},
    definition::{OptionSpec, Provider},
    outbound::{self, Failure, Probe},
    text,
};
use crate::{
    App,
    error::Error,
    extract::{Body, Path, Validate, present},
    log::Log,
    session::{Admin, User},
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(list))
        .route("/{slug}", patch(update))
        .route("/{slug}/test", post(test))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CredentialState {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    pub configured: bool,
    /// O fim da chave, para reconhecê-la.
    pub hint: Option<String>,
    pub source: Source,
    /// Quem hospeda fixou a chave, e a tela não consegue trocá-la.
    pub overridden: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Public {
    pub slug: String,
    pub name: String,
    pub base_url: String,
    pub attribution: Option<String>,
    pub auth_style: String,
    pub credentials: Vec<CredentialState>,
    pub option_values: IndexMap<String, Value>,
    pub options: Vec<OptionSpec>,
    pub media_types: Vec<String>,
    pub ready: bool,
}

fn hint(value: &str) -> Option<String> {
    let tail = value.char_indices().rev().nth(3)?.0;
    (tail > 0).then(|| format!("…{}", &value[tail..]))
}

fn public(connection: &Connection, log: &Log, provider: Provider) -> rusqlite::Result<Public> {
    let credentials: Vec<_> = provider
        .credentials
        .iter()
        .map(|spec| {
            let found =
                credentials::resolve(log, &provider.slug, &spec.key, &provider.credential_values);
            CredentialState {
                key: spec.key.clone(),
                label: spec.label.clone(),
                help: spec.help.clone(),
                configured: found.source != Source::None,
                hint: hint(&found.value),
                source: found.source,
                overridden: matches!(found.source, Source::Env | Source::File),
            }
        })
        .collect();
    let media_types = connection
        .prepare_cached(
            "SELECT media_type_slug FROM media_type_providers WHERE provider_slug = ?1",
        )?
        .query_map([&provider.slug], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let option_values = provider
        .effective_options()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.clone()))
        .collect();
    Ok(Public {
        ready: credentials.iter().all(|credential| credential.configured),
        credentials,
        option_values,
        media_types,
        slug: provider.slug,
        name: provider.name,
        base_url: provider.base_url,
        attribution: provider.attribution,
        auth_style: provider.auth_style,
        options: provider.options,
    })
}

async fn list(_: User, State(app): State<App>) -> Result<Json<Vec<Public>>, Error> {
    let log = app.clone();
    let providers = app
        .db
        .run(move |connection| {
            Provider::all(connection)?
                .into_iter()
                .map(|provider| Ok(public(connection, &log.log, provider)?))
                .collect()
        })
        .await?;
    Ok(Json(providers))
}

fn not_found() -> Error {
    Error::not_found("Provider not found")
}

#[derive(Deserialize)]
struct ProviderPatch {
    #[serde(default, deserialize_with = "present")]
    credentials: Option<HashMap<String, String>>,
    #[serde(default, deserialize_with = "present")]
    options: Option<IndexMap<String, Value>>,
}

impl Validate for ProviderPatch {
    fn validate(&self) -> Result<(), String> {
        let mut values = self.options.iter().flat_map(IndexMap::values);
        if values.all(|value| value.is_string() || value.is_boolean()) {
            Ok(())
        } else {
            Err("an option must be a string or a boolean".into())
        }
    }
}

/// Mescla: a tela não tem os outros segredos para mandar de volta. Texto vazio
/// apaga a credencial.
async fn update(
    _: Admin,
    State(app): State<App>,
    Path(slug): Path<String>,
    Body(patch): Body<ProviderPatch>,
) -> Result<Json<Public>, Error> {
    let log = app.clone();
    let updated = app
        .db
        .run(move |connection| {
            let transaction = connection.transaction()?;
            let mut provider = Provider::find(&transaction, &slug)?.ok_or_else(not_found)?;
            for (key, value) in patch.credentials.unwrap_or_default() {
                if !provider.credentials.iter().any(|spec| spec.key == key) {
                    let message =
                        format!("This provider does not use a credential named \"{key}\"");
                    return Err(Error::bad_request(message).into());
                }
                match value.trim() {
                    "" => provider.credential_values.remove(&key),
                    value => provider.credential_values.insert(key, value.to_owned()),
                };
            }
            for (key, value) in patch.options.unwrap_or_default() {
                let Some(spec) = provider.options.iter().find(|spec| spec.key == key) else {
                    let message = format!("This provider does not have an option named \"{key}\"");
                    return Err(Error::bad_request(message).into());
                };
                let kind = if value.is_boolean() {
                    "boolean"
                } else {
                    "string"
                };
                if kind != spec.kind {
                    let message = format!("Option \"{key}\" must be a {}", spec.kind);
                    return Err(Error::bad_request(message).into());
                }
                provider.option_values.insert(key, value);
            }
            transaction.execute(
                "UPDATE providers SET credential_values = ?1, option_values = ?2,
                                      updated_at = unixepoch()
                  WHERE slug = ?3",
                (
                    json!(provider.credential_values),
                    json!(provider.option_values),
                    &slug,
                ),
            )?;
            // O idioma muda o que ele responde, e a resposta guardada é a de antes.
            cache::forget(&transaction, &slug)?;
            let public = public(&transaction, &log.log, provider)?;
            transaction.commit()?;
            Ok(public)
        })
        .await?;
    Ok(Json(updated))
}

#[derive(Deserialize, Default)]
struct TestBody {
    #[serde(default, deserialize_with = "present")]
    credentials: Option<HashMap<String, String>>,
}

impl Validate for TestBody {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

/// O teste em si deu certo mesmo quando a resposta é que não deu, e por isso é
/// sempre 200.
#[derive(Serialize, Deserialize)]
pub struct Outcome {
    pub ok: bool,
    pub status: Option<u16>,
    pub message: String,
    /// O que o provedor escreveu.
    pub detail: Option<String>,
}

/// Vale a chave digitada, sem precisar salvar antes.
async fn test(
    _: Admin,
    State(app): State<App>,
    Path(slug): Path<String>,
    body: Option<Body<TestBody>>,
) -> Result<Json<Outcome>, Error> {
    let provider = app
        .db
        .run(move |connection| Ok(Provider::find(connection, &slug)?.ok_or_else(not_found)?))
        .await?;
    let mut credentials = provider.credential_values.clone();
    credentials.extend(
        body.and_then(|Body(body)| body.credentials)
            .unwrap_or_default(),
    );

    let name = &provider.name;
    let failed = |status, message| Outcome {
        ok: false,
        status,
        message,
        detail: None,
    };
    Ok(Json(
        match outbound::probe(&app, &provider, &credentials).await? {
            Probe::Answered { status, .. } if status.is_success() => Outcome {
                ok: true,
                status: Some(status.as_u16()),
                message: format!("{name} answered."),
                detail: None,
            },
            Probe::Answered { status, body } => {
                let code = status.as_u16();
                Outcome {
                    detail: text::raw_detail(&body, credentials.values()),
                    ..failed(
                        Some(code),
                        if status.is_server_error() {
                            format!("{name} is failing on its own side ({code}).")
                        } else {
                            format!("{name} refused the request ({code}).")
                        },
                    )
                }
            }
            Probe::TimedOut => failed(None, format!("{name} took too long to answer.")),
            Probe::Refused(failure) => match failure {
                Failure::MissingCredential(key) => {
                    let specs = &provider.credentials;
                    let label = specs
                        .iter()
                        .find(|spec| spec.key == key)
                        .map_or(&key, |spec| &spec.label);
                    failed(
                        None,
                        format!("{name} needs its {label} before it can be reached."),
                    )
                }
                Failure::UnsupportedAuth => failed(
                    None,
                    format!(
                        "This build cannot authenticate with \"{}\" yet.",
                        provider.auth_style
                    ),
                ),
                Failure::TokenRefused(status) => failed(
                    Some(status),
                    format!("{name} rejected these credentials ({status})."),
                ),
                Failure::TokenUnreachable => {
                    failed(None, format!("{name} could not be reached to sign in."))
                }
                _ => failed(None, format!("{name} could not be reached.")),
            },
        },
    ))
}
