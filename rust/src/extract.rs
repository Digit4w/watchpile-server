//! O que chega numa requisição, já validado. O que não serve é 400 com o motivo.

use axum::{
    Json,
    extract::{self, FromRequest, FromRequestParts, OptionalFromRequest, Request},
    http::{StatusCode, header::CONTENT_TYPE, request::Parts},
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::error::Error;

/// O que o tipo não garante sozinho: tamanho mínimo, formato.
pub trait Validate {
    fn validate(&self) -> Result<(), String>;
}

/// Corpo JSON.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Validate> FromRequest<S> for Body<T> {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        // Passa por um objeto antes do tipo, porque o serde aceitaria `[]` no lugar
        // de `{}`.
        let Json(fields) =
            <Json<Map<String, Value>> as FromRequest<S>>::from_request(request, state)
                .await
                .map_err(|rejection| {
                    // 413 e 415 continuam sendo o que são. O resto é corpo errado.
                    let status = match rejection.status() {
                        StatusCode::UNPROCESSABLE_ENTITY => StatusCode::BAD_REQUEST,
                        status => status,
                    };
                    Error::refused(status, rejection.body_text())
                })?;
        let body: T = serde_json::from_value(Value::Object(fields))
            .map_err(|error| Error::bad_request(error.to_string()))?;
        body.validate().map_err(Error::bad_request)?;
        Ok(Self(body))
    }
}

/// Corpo que pode não vir. Quem o manda diz que é JSON.
impl<S: Send + Sync, T: DeserializeOwned + Validate> OptionalFromRequest<S> for Body<T> {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Option<Self>, Error> {
        if !request.headers().contains_key(CONTENT_TYPE) {
            return Ok(None);
        }
        <Self as FromRequest<S>>::from_request(request, state)
            .await
            .map(Some)
    }
}

/// O que vem no caminho: um id, ou uma tupla deles.
pub struct Path<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Path<T> {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Error> {
        extract::Path::from_request_parts(parts, state)
            .await
            .map(|extract::Path(value)| Self(value))
            .map_err(|rejection| Error::bad_request(rejection.body_text()))
    }
}

/// O que vem depois do `?`.
pub struct Query<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Error> {
        extract::Query::from_request_parts(parts, state)
            .await
            .map(|extract::Query(value)| Self(value))
            .map_err(|rejection| Error::bad_request(rejection.body_text()))
    }
}

/// Ausente e nulo são coisas diferentes: `None` é o que não veio. O nulo só passa
/// onde o próprio `T` o aceita, como em `Option<Option<String>>`.
pub fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Texto em branco é texto nenhum.
pub fn filled(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Caixa de busca vazia é o mesmo que não buscar.
pub fn search_term<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(deserializer).map(filled)
}

/// `en` ou `pt-BR`.
pub fn check_locale(value: &str) -> Result<(), String> {
    let (language, region) = match value.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (value, None),
    };
    let is_locale = language.len() == 2
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && region.is_none_or(|region| {
            region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_uppercase())
        });
    if is_locale {
        Ok(())
    } else {
        Err("Locale must look like \"en\" or \"pt-BR\"".into())
    }
}

/// O par `after` de quem reordena: atrás de qual obra ela fica, e nulo é o topo.
#[derive(Deserialize)]
pub struct Move {
    #[serde(deserialize_with = "Option::deserialize")]
    pub after: Option<i64>,
}

impl Validate for Move {
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::check_locale;

    #[test]
    fn accepts_only_the_catalog_locale_shape() {
        for value in ["en", "pt-BR"] {
            assert!(check_locale(value).is_ok(), "{value}");
        }
        for value in ["", "EN", "eng", "pt-br", "pt-", "pt-BR-x", "é"] {
            assert!(check_locale(value).is_err(), "{value}");
        }
    }
}
