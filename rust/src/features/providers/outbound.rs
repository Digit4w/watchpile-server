//! A única porta de saída do servidor para um provedor: chave, cache, teto de
//! pedidos, prazo e o que fazer quando ele recusa.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::Result;
use reqwest::{Client, Method, Response, StatusCode, header::HeaderMap};
use serde::Deserialize;
use serde_json::json;
use url::Url;

use super::{
    cache,
    credentials::{self, Source},
    definition::{Auth, Provider},
    limiter::{Limiter, Patience},
    request::Request,
    text,
};
use crate::{App, VERSION, log::Level};

/// O token vale por menos do que o provedor diz, para não vencer no caminho.
const TOKEN_SLACK: Duration = Duration::from_secs(60);

pub struct Outbound {
    client: Client,
    limiter: Limiter,
    tokens: Mutex<HashMap<String, Token>>,
}

struct Token {
    value: String,
    /// As credenciais que o trocaram. Testar outras pede outro token.
    id: String,
    secret: String,
    expires_at: Instant,
}

pub struct Reply {
    pub body: String,
    pub cached: bool,
}

/// Por que não veio resposta.
#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Falta esta credencial.
    MissingCredential(String),
    UnsupportedAuth,
    /// A troca das credenciais por um token foi recusada.
    TokenRefused(u16),
    TokenUnreachable,
    RateLimited,
    Unreachable,
    NotFound,
    /// Recusou o NOSSO pedido, e há o que arrumar. Com a frase dele, se veio.
    Refused(u16, Option<String>),
    /// Falhou do lado dele, e só resta esperar.
    Down(u16),
}

/// Como este pedido trata a espera e o que já está guardado.
#[derive(Clone, Copy, Default)]
pub struct Manner {
    pub patience: Patience,
    /// Passa por cima da resposta guardada.
    pub fresh: bool,
}

impl Outbound {
    pub fn new() -> Result<Self> {
        // As raízes vão no binário, como no Node: a imagem do Docker não precisa
        // ter as dela.
        let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .map(|der| reqwest::Certificate::from_der(der))
            .collect::<reqwest::Result<Vec<_>>>()?;
        Ok(Self {
            client: Client::builder()
                .user_agent(format!("Watchpile/{VERSION}"))
                .tls_certs_only(roots)
                .build()?,
            limiter: Limiter::default(),
            tokens: Mutex::default(),
        })
    }

    /// Um pedido sem chave, cache nem teto: quem chama cuida disso.
    pub async fn send(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<String>,
        timeout: Duration,
    ) -> reqwest::Result<Response> {
        #[cfg(debug_assertions)]
        let (method, url, headers, body) = through_test(method, url, headers, body);
        let mut request = self
            .client
            .request(method, url)
            .headers(headers)
            .timeout(timeout);
        if let Some(body) = body {
            request = request.body(body);
        }
        // A URL carrega a chave de quem a põe na query, e o erro vai para o log.
        request.send().await.map_err(reqwest::Error::without_url)
    }

    /// Um arquivo que o provedor apontou, e que pode morar em outro servidor.
    pub async fn download(&self, url: Url, timeout: Duration) -> reqwest::Result<Response> {
        self.send(Method::GET, url, HeaderMap::new(), None, timeout)
            .await
    }

    fn forget_token(&self, provider: &str) {
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.remove(provider);
    }

    fn stored_token(&self, provider: &str, id: &str, secret: &str) -> Option<String> {
        let tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        tokens
            .get(provider)
            .filter(|token| token.id == id && token.secret == secret)
            .filter(|token| token.expires_at > Instant::now())
            .map(|token| token.value.clone())
    }
}

/// Nos testes do Node a rede é um dublê de `fetch`, dentro do processo deles. Este
/// desvio entrega o pedido a ele (`test/rust/app.ts`), e não existe em release.
#[cfg(debug_assertions)]
fn through_test(
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<String>,
) -> (Method, Url, HeaderMap, Option<String>) {
    let Some(through) = std::env::var("WATCHPILE_TEST_FETCH")
        .ok()
        .and_then(|address| Url::parse(&address).ok())
    else {
        return (method, url, headers, body);
    };
    let names: serde_json::Map<_, _> = headers
        .iter()
        .map(|(name, value)| (name.to_string(), json!(value.to_str().unwrap_or_default())))
        .collect();
    let call = json!({
        "url": url.as_str(), "method": method.as_str(), "headers": names, "body": body,
    });
    (
        Method::POST,
        through,
        HeaderMap::new(),
        Some(call.to_string()),
    )
}

/// Texto como o `fetch` lê: sempre UTF-8.
pub async fn body_text(response: Response) -> reqwest::Result<String> {
    let bytes = response
        .bytes()
        .await
        .map_err(reqwest::Error::without_url)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Põe a chave onde o estilo do provedor manda, trocando-a por um token se for o
/// caso.
async fn authenticate(
    app: &App,
    provider: &Provider,
    stored: &HashMap<String, String>,
    request: &mut Request,
) -> Result<Result<(), Failure>> {
    let resolve = |key: &str| {
        let found = credentials::resolve(&app.log, &provider.slug, key, stored);
        match found.source {
            Source::None => Err(Failure::MissingCredential(key.to_owned())),
            _ => Ok(found.value),
        }
    };
    let attempt = async {
        match &provider.auth {
            Auth::None => {}
            Auth::Unsupported => return Err(Failure::UnsupportedAuth.into()),
            Auth::QueryKey { param, credential } => {
                request.set_query(param, &resolve(credential)?);
            }
            Auth::HeaderKey {
                header,
                prefix,
                credential,
            } => {
                request.set_header(header, &format!("{prefix}{}", resolve(credential)?))?;
            }
            Auth::OauthClientCredentials {
                token_url,
                header,
                prefix,
                id_header,
                credentials,
            } => {
                let id = resolve(&credentials.id)?;
                let secret = resolve(&credentials.secret)?;
                let token = token(app, provider, token_url, &id, &secret).await?;
                request.set_header(header, &format!("{prefix}{token}"))?;
                if let Some(id_header) = id_header {
                    request.set_header(id_header, &id)?;
                }
            }
        }
        Ok(())
    };
    split(attempt.await)
}

/// Separa a recusa do provedor, que é uma resposta, da falha nossa, que sobe.
fn split<T>(result: Result<T>) -> Result<Result<T, Failure>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(error) => error.downcast::<Failure>().map(Err),
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Failure {}

async fn token(
    app: &App,
    provider: &Provider,
    token_url: &str,
    id: &str,
    secret: &str,
) -> Result<String> {
    #[derive(Deserialize)]
    struct Granted {
        #[serde(default)]
        access_token: String,
        expires_in: Option<f64>,
    }

    let out = &app.outbound;
    if let Some(token) = out.stored_token(&provider.slug, id, secret) {
        return Ok(token);
    }
    let mut url = Url::parse(token_url)?;
    url.query_pairs_mut()
        .append_pair("client_id", id)
        .append_pair("client_secret", secret)
        .append_pair("grant_type", "client_credentials");
    let warn = |message: &str, detail: serde_json::Value| {
        let mut fields = json!({ "provider": provider.slug });
        fields["detail"] = detail;
        app.log.write(Level::Warn, message, fields);
    };
    let answer = async {
        let response = out
            .send(Method::POST, url, HeaderMap::new(), None, provider.timeout)
            .await?;
        let status = response.status();
        Ok::<_, reqwest::Error>((status, body_text(response).await?))
    };
    let (status, body) = answer.await.map_err(|error| {
        warn("token exchange unreachable", json!(chain(&error)));
        Failure::TokenUnreachable
    })?;
    if !status.is_success() {
        warn("token exchange refused", json!(status.as_u16()));
        return Err(Failure::TokenRefused(status.as_u16()).into());
    }
    let granted: Granted = serde_json::from_str(&body).map_err(|_| {
        warn("token exchange returned no token", json!(null));
        Failure::TokenRefused(status.as_u16())
    })?;
    if granted.access_token.is_empty() {
        warn("token exchange returned no token", json!(null));
        return Err(Failure::TokenRefused(status.as_u16()).into());
    }
    app.log.hide(&granted.access_token);
    // Sem prazo declarado não há como saber quando ele deixa de valer.
    let lifetime = granted
        .expires_in
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .and_then(|lifetime| Instant::now().checked_add(lifetime.saturating_sub(TOKEN_SLACK)));
    if let Some(expires_at) = lifetime {
        let mut tokens = out.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.insert(
            provider.slug.clone(),
            Token {
                value: granted.access_token.clone(),
                id: id.to_owned(),
                secret: secret.to_owned(),
                expires_at,
            },
        );
    }
    Ok(granted.access_token)
}

/// O erro com as causas dele: o do `reqwest` sozinho só diz que não deu.
pub fn chain(error: &(dyn std::error::Error + 'static)) -> String {
    std::iter::successors(Some(error), |error| error.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

async fn exchange(
    app: &App,
    provider: &Provider,
    request: Request,
) -> reqwest::Result<(StatusCode, String)> {
    let Request {
        method,
        url,
        headers,
        body,
    } = request;
    let response = app
        .outbound
        .send(method, url, headers, body, provider.timeout)
        .await?;
    Ok((response.status(), body_text(response).await?))
}

/// Pergunta ao provedor, ou ao que ele já respondeu. `what` é só para o log.
pub async fn call(
    app: &App,
    provider: &Provider,
    mut request: Request,
    manner: Manner,
    what: &'static str,
) -> Result<Result<Reply, Failure>> {
    let authenticated =
        authenticate(app, provider, &provider.credential_values, &mut request).await?;
    if let Err(failure) = authenticated {
        return Ok(Err(failure));
    }
    let secret_param = match &provider.auth {
        Auth::QueryKey { param, .. } => Some(param.as_str()),
        _ => None,
    };
    let key = request.cache_key(secret_param);
    if !manner.fresh {
        let (slug, key) = (provider.slug.clone(), key.clone());
        let stored = app
            .db
            .run(move |connection| Ok(cache::read(connection, &slug, &key)?))
            .await?;
        if let Some(body) = stored {
            return Ok(Ok(Reply { body, cached: true }));
        }
    }
    let ready = app.outbound.limiter.take(
        &provider.slug,
        provider.rate_limit,
        manner.patience,
        Instant::now(),
    );
    match ready {
        None => return Ok(Err(Failure::RateLimited)),
        Some(wait) if !wait.is_zero() => tokio::time::sleep(wait).await,
        Some(_) => {}
    }

    let (status, body) = match exchange(app, provider, request).await {
        Ok(answer) => answer,
        Err(error) => {
            app.log.write(
                Level::Warn,
                &format!("provider {what} unreachable"),
                json!({ "provider": provider.slug, "err": { "message": chain(&error) } }),
            );
            return Ok(Err(Failure::Unreachable));
        }
    };
    if status == StatusCode::UNAUTHORIZED {
        app.outbound.forget_token(&provider.slug);
    }
    if !status.is_success() {
        if status == StatusCode::NOT_FOUND && what != "search" {
            return Ok(Err(Failure::NotFound));
        }
        let failure = refusal(provider, status, &body);
        app.log.write(
            Level::Warn,
            &format!("provider refused {what}"),
            json!({
                "provider": provider.slug,
                "status": status.as_u16(),
                "ours": matches!(failure, Failure::Refused(..)),
            }),
        );
        return Ok(Err(failure));
    }
    let (slug, stored) = (provider.slug.clone(), body.clone());
    app.db
        .run(move |connection| Ok(cache::write(connection, &slug, &key, &stored)?))
        .await?;
    Ok(Ok(Reply {
        body,
        cached: false,
    }))
}

/// Quem não pede chave não tem o que arrumar: a recusa dele é problema dele.
fn refusal(provider: &Provider, status: StatusCode, body: &str) -> Failure {
    if status.is_server_error() || provider.credentials.is_empty() {
        Failure::Down(status.as_u16())
    } else {
        Failure::Refused(status.as_u16(), text::refusal_message(body))
    }
}

/// O que a conexão respondeu, sem cache e sem gastar ficha: é um teste que o admin
/// pediu, com as chaves que ele digitou.
pub enum Probe {
    Answered { status: StatusCode, body: String },
    Refused(Failure),
    TimedOut,
}

pub async fn probe(
    app: &App,
    provider: &Provider,
    credentials: &HashMap<String, String>,
) -> Result<Probe> {
    let mut request = Request::to_endpoint(provider, &provider.endpoints.test)?;
    if let Err(failure) = authenticate(app, provider, credentials, &mut request).await? {
        return Ok(Probe::Refused(failure));
    }
    Ok(match exchange(app, provider, request).await {
        Ok((status, body)) => Probe::Answered { status, body },
        Err(error) if error.is_timeout() => Probe::TimedOut,
        Err(_) => Probe::Refused(Failure::Unreachable),
    })
}
