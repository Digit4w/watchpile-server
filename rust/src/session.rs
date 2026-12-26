//! Sessão por cookie assinado, no formato do Hono: quem está logado continua
//! logado quando o servidor troca.

use anyhow::{Result, anyhow};
use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use percent_encoding::percent_decode_str;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use sha2::Sha256;

use crate::{App, error::Error};

const COOKIE: &str = "watchpile_session";
const MAX_AGE_SECONDS: u32 = 60 * 60 * 24 * 30;

pub fn random_hex<const BYTES: usize>() -> Result<String> {
    let mut bytes = [0; BYTES];
    getrandom::fill(&mut bytes).map_err(|error| anyhow!("no randomness: {error}"))?;
    Ok(hex::encode(bytes))
}

/// O segredo mora em `settings`, e nasce no primeiro boot.
pub fn load_secret(connection: &mut Connection) -> Result<String> {
    connection.execute(
        "INSERT INTO settings (id, session_secret) VALUES (1, ?1) ON CONFLICT DO NOTHING",
        [random_hex::<32>()?],
    )?;
    Ok(connection.query_row(
        "SELECT session_secret FROM settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

fn mac(secret: &str, token: &str) -> Hmac<Sha256> {
    Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC takes a key of any size")
        .chain_update(token)
}

/// O token da requisição, se a assinatura for nossa.
fn token(headers: &HeaderMap, secret: &str) -> Option<String> {
    let raw = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.trim() == COOKIE)?
        .1;
    let value = percent_decode_str(raw.trim()).decode_utf8().ok()?;
    let (token, signature) = value.rsplit_once('.')?;
    let signature = BASE64_STANDARD.decode(signature).ok()?;
    mac(secret, token).verify_slice(&signature).ok()?;
    Some(token.to_owned())
}

/// Abre a sessão no banco e devolve o `Set-Cookie`.
pub fn create(connection: &Connection, secret: &str, user_id: i64) -> Result<HeaderValue> {
    let token = random_hex::<32>()?;
    connection.execute(
        "INSERT INTO sessions (id, user_id) VALUES (?1, ?2)",
        (&token, user_id),
    )?;
    let signature = BASE64_STANDARD
        .encode(mac(secret, &token).finalize().into_bytes())
        .replace('+', "%2B")
        .replace('/', "%2F")
        .replace('=', "%3D");
    Ok(HeaderValue::from_str(&format!(
        "{COOKIE}={token}.{signature}; Max-Age={MAX_AGE_SECONDS}; Path=/; HttpOnly; SameSite=Lax"
    ))?)
}

pub fn expired_cookie() -> HeaderValue {
    HeaderValue::from_static("watchpile_session=; Max-Age=0; Path=/")
}

/// Quem está logado. Como argumento de um handler, recusa com 401 quem não está.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
}

/// A sessão desta requisição: o usuário e o token que a abriu.
pub struct Session {
    pub user: User,
    pub token: String,
}

impl OptionalFromRequestParts<App> for Session {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Option<Self>, Error> {
        let Some(token) = token(&parts.headers, &app.session_secret) else {
            return Ok(None);
        };
        let session = app
            .db
            .run(move |connection| {
                let user = connection
                    .query_row(
                        "SELECT users.id, users.username, users.is_admin
                           FROM sessions JOIN users ON users.id = sessions.user_id
                          WHERE sessions.id = ?1",
                        [&token],
                        |row| {
                            Ok(User {
                                id: row.get(0)?,
                                username: row.get(1)?,
                                is_admin: row.get(2)?,
                            })
                        },
                    )
                    .optional()?;
                Ok(user.map(|user| Self { user, token }))
            })
            .await?;
        Ok(session)
    }
}

impl FromRequestParts<App> for Session {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        <Self as OptionalFromRequestParts<App>>::from_request_parts(parts, app)
            .await?
            .ok_or(Error::Refused(
                StatusCode::UNAUTHORIZED,
                "No active session".into(),
            ))
    }
}

impl FromRequestParts<App> for User {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let session = <Session as FromRequestParts<App>>::from_request_parts(parts, app).await?;
        Ok(session.user)
    }
}

/// Como argumento de um handler, só deixa passar o admin. Sem sessão é 401, e
/// com sessão e sem cargo é 403: essa pessoa entrou certo.
pub struct Admin;

impl FromRequestParts<App> for Admin {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let user = <User as FromRequestParts<App>>::from_request_parts(parts, app).await?;
        if !user.is_admin {
            return Err(Error::Refused(
                StatusCode::FORBIDDEN,
                "This is set by the server admin".into(),
            ));
        }
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assinado pelo servidor Node com este segredo e este token.
    const SECRET: &str = "00112233445566778899aabbccddeeff";
    const SIGNED: &str = "abc123.UY9qIF57O0IvtRW6InNNuq9MuaIiJIv%2FApiQTF5RF8E%3D";

    fn token_in(cookie: &str) -> Option<String> {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        token(&headers, SECRET)
    }

    #[test]
    fn reads_a_cookie_signed_by_the_node_server() {
        let cookie = format!("theme=x; {COOKIE}={SIGNED}; other=1");
        assert_eq!(token_in(&cookie).as_deref(), Some("abc123"));
    }

    #[test]
    fn refuses_a_cookie_that_is_not_ours() {
        let forged = SIGNED.replacen("abc123", "abc124", 1);
        for value in [forged.as_str(), "abc123", "abc123.", ".", ""] {
            assert_eq!(token_in(&format!("{COOKIE}={value}")), None, "{value}");
        }
    }
}
