//! O que envolve toda rota: log, compressão, 404 e o cliente web.

use std::{
    any::Any,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use anyhow::anyhow;
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use tower::{Layer, ServiceExt};
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::{
        CompressionLayer, Predicate,
        predicate::{NotForContentType, SizeAbove},
    },
    normalize_path::{NormalizePath, NormalizePathLayer},
    services::{ServeDir, ServeFile},
};

use crate::{
    App,
    error::{Cause, Error},
    features::{
        auth, entries, export, home_widgets, import, logs, media_types, meta, network,
        notifications, piles, preferences, providers, search, setup, storage, updates,
    },
    log::Level,
};

/// Resposta boa só chega ao arquivo, no nível padrão, quando demora isto.
const SLOW: Duration = Duration::from_secs(1);

/// `/api/x/` e `/api/x` são a mesma rota, e quem faz isso precisa ver o caminho
/// ANTES do roteador. Por isso ele fica por fora de tudo.
pub fn service(app: App) -> NormalizePath<Router> {
    let router = Router::new()
        .route("/health", get(meta::health))
        .route("/doc", get(meta::openapi))
        .route("/reference", get(meta::reference))
        .route("/api/meta", get(meta::meta))
        .nest("/api/auth", auth::router())
        .nest("/api/setup", setup::router())
        .nest("/api/piles", piles::router())
        .nest("/api/entries", entries::router())
        .nest("/api/home-widgets", home_widgets::router())
        .nest("/api/media-types", media_types::router())
        .nest("/api/preferences", preferences::router())
        .nest("/api/providers", providers::routes::router())
        .nest("/api/search", search::router())
        .nest("/api/notifications", notifications::router())
        .nest("/api/network", network::router())
        .nest("/api/logs", logs::router())
        .nest("/api/storage", storage::router())
        .nest("/api/export", export::router())
        .nest("/api/import", import::router())
        .nest("/api/updates", updates::router())
        .fallback(client_or_not_found)
        .method_not_allowed_fallback(client_or_not_found)
        .layer(CatchPanicLayer::custom(panicked))
        .layer(middleware::from_fn_with_state(app.clone(), log_request))
        .layer(
            CompressionLayer::new().compress_when(
                SizeAbove::new(1024)
                    .and(NotForContentType::IMAGES)
                    .and(NotForContentType::SSE),
            ),
        )
        .with_state(app);
    NormalizePathLayer::trim_trailing_slash().layer(router)
}

/// Um pânico no meio de uma rota é uma falha nossa como as outras: 500 para quem
/// pediu e o motivo no log. Sem isto a conexão só cairia.
fn panicked(panic: Box<dyn Any + Send>) -> Response {
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown");
    Error::from(anyhow!("panicked: {message}")).into_response()
}

/// O build do cliente web, e o `index.html` para toda rota que é da SPA. Rota
/// desconhecida da API continua respondendo JSON.
async fn client_or_not_found(State(app): State<App>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    if app.config.serve_client && is_read && !path.starts_with("/api/") {
        let dist = &app.config.client_dist;
        let files = ServeDir::new(dist).fallback(ServeFile::new(dist.join("index.html")));
        // O erro dele é `Infallible`: arquivo ilegível já vem como resposta.
        let Ok(mut response) = files.oneshot(request).await;
        if response.status() != StatusCode::NOT_FOUND {
            // Sem isto o `Last-Modified` deixaria o navegador guardar o
            // `index.html` por conta própria, e ele aponta para arquivos que
            // somem na atualização seguinte.
            let headers = response.headers_mut();
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            if let Some(typed) = headers.get(header::CONTENT_TYPE).and_then(with_charset) {
                headers.insert(header::CONTENT_TYPE, typed);
            }
            return response.into_response();
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "message": format!("Not found: {path}") })),
    )
        .into_response()
}

/// Um arquivo para baixar, com o nome que o servidor escolheu.
pub fn attachment(content_type: &'static str, name: &str, body: String) -> Response {
    let headers = [
        (header::CONTENT_TYPE, content_type.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
        (header::CACHE_CONTROL, "private, no-store".to_owned()),
    ];
    (headers, body).into_response()
}

/// O build do Vite é todo UTF-8, e o `ServeDir` não diz.
fn with_charset(content_type: &HeaderValue) -> Option<HeaderValue> {
    let content_type = content_type.to_str().ok()?;
    (content_type.starts_with("text/") && !content_type.contains("charset"))
        .then(|| format!("{content_type}; charset=utf-8").parse().ok())?
}

/// A mesma linha, e a mesma régua de nível, do servidor Node: só erro e lentidão
/// chegam ao arquivo. Sem cabeçalhos e sem query, que carregam sessão e termo de
/// busca.
async fn log_request(State(app): State<App>, request: Request, next: Next) -> Response {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    let started = Instant::now();
    let method = request.method().to_string();
    let path = request.uri().path().to_owned();
    let response = next.run(request).await;
    let (elapsed, status) = (started.elapsed(), response.status());

    let level = if status.is_server_error() {
        Level::Error
    } else if status.is_client_error() || elapsed >= SLOW {
        Level::Info
    } else {
        Level::Debug
    };
    let mut fields = json!({
        "req": { "method": method, "path": path },
        "res": { "status": status.as_u16() },
        "reqId": NEXT_ID.fetch_add(1, Ordering::Relaxed),
        "responseTime": elapsed.as_millis() as u64,
    });
    if let Some(Cause(error)) = response.extensions().get() {
        fields["err"] = json!({
            "type": "Error",
            "message": error.to_string(),
            "stack": format!("{error:?}"),
        });
    }
    app.log.write(level, "Request completed", fields);
    response
}
