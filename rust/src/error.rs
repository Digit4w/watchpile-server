use std::sync::Arc;

use axum::{
    Json,
    extract::{FromRequest, Request},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::de::DeserializeOwned;
use serde_json::json;

/// O que um handler devolve quando não deu certo. O corpo é sempre
/// `{ "message": … }`, que é o que o contrato declara e o cliente lê.
#[derive(Debug)]
pub enum Error {
    /// Quem pediu precisa saber o motivo.
    Refused(StatusCode, String),
    /// Falha nossa. O motivo vai para o log, e não para a resposta.
    Internal(anyhow::Error),
}

impl Error {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::Refused(StatusCode::BAD_REQUEST, message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Refused(StatusCode::CONFLICT, message.into())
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
            Self::Refused(_, message) => f.write_str(message),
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
            Self::Refused(status, message) => {
                (status, Json(json!({ "message": message }))).into_response()
            }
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

/// O que o tipo não garante sozinho: tamanho mínimo, formato.
pub trait Validate {
    fn validate(&self) -> Result<(), String>;
}

/// Corpo JSON já validado. O que não serve é 400 com o motivo.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Validate> FromRequest<S> for Body<T> {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        let Json(body) = Json::<T>::from_request(request, state)
            .await
            .map_err(|rejection| {
                // 413 e 415 continuam sendo o que são. O resto é corpo errado.
                let status = match rejection.status() {
                    StatusCode::UNPROCESSABLE_ENTITY => StatusCode::BAD_REQUEST,
                    status => status,
                };
                Error::Refused(status, rejection.body_text())
            })?;
        body.validate().map_err(Error::bad_request)?;
        Ok(Self(body))
    }
}
