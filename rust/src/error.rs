use std::sync::Arc;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

/// O que um handler devolve quando não deu certo. O corpo sempre tem `message`,
/// que é o que o contrato declara e o cliente lê.
#[derive(Debug)]
pub enum Error {
    /// Quem pediu precisa saber o motivo.
    Refused(StatusCode, Value),
    /// Falha nossa. O motivo vai para o log, e não para a resposta.
    Internal(anyhow::Error),
}

impl Error {
    pub fn refused(status: StatusCode, message: impl Into<String>) -> Self {
        Self::Refused(status, json!({ "message": message.into() }))
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::refused(StatusCode::BAD_REQUEST, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::refused(StatusCode::NOT_FOUND, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::refused(StatusCode::CONFLICT, message)
    }

    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self::refused(StatusCode::UNPROCESSABLE_ENTITY, message)
    }
}

/// Uma recusa pode nascer dentro do `Db::run`, que devolve `anyhow`.
impl From<anyhow::Error> for Error {
    fn from(error: anyhow::Error) -> Self {
        error.downcast::<Self>().unwrap_or_else(Self::Internal)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(_, body) => body.fmt(f),
            Self::Internal(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Viaja na resposta até a linha de log da requisição (`http.rs`).
#[derive(Clone)]
pub struct Cause(pub Arc<anyhow::Error>);

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        match self {
            Self::Refused(status, body) => (status, Json(body)).into_response(),
            Self::Internal(error) => {
                let mut response = (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "message": "Internal Server Error" })),
                )
                    .into_response();
                response.extensions_mut().insert(Cause(Arc::new(error)));
                response
            }
        }
    }
}
