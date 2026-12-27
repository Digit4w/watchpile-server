use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::{
    App,
    error::Error,
    extract::{Body, Validate},
    password,
    session::{self, Session, User},
};

pub fn router() -> Router<App> {
    Router::new()
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
}

#[derive(Serialize, Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

impl Validate for Credentials {
    fn validate(&self) -> Result<(), String> {
        if self.username.is_empty() {
            return Err("username must not be empty".into());
        }
        // Em unidades UTF-16, que é como o servidor Node conta: uma senha aceita
        // lá continua entrando aqui.
        if self.password.encode_utf16().count() < 8 {
            return Err("password must have at least 8 characters".into());
        }
        Ok(())
    }
}

async fn login(
    State(app): State<App>,
    Body(credentials): Body<Credentials>,
) -> Result<impl IntoResponse, Error> {
    let username = credentials.username;
    let found = app
        .db
        .run(move |connection| {
            Ok(connection
                .query_row(
                    "SELECT id, username, is_admin, password_hash FROM users WHERE username = ?1",
                    [username],
                    |row| {
                        let user = User {
                            id: row.get(0)?,
                            username: row.get(1)?,
                            is_admin: row.get(2)?,
                        };
                        Ok((user, row.get::<_, String>(3)?))
                    },
                )
                .optional()?)
        })
        .await?;

    // Fora do `run`: o scrypt é lento de propósito, e seguraria o banco inteiro.
    let user = tokio::task::spawn_blocking(move || {
        found
            .filter(|(_, hash)| password::verify(&credentials.password, hash))
            .map(|(user, _)| user)
    })
    .await
    .map_err(anyhow::Error::from)?
    .ok_or_else(|| Error::refused(StatusCode::UNAUTHORIZED, "Invalid credentials"))?;

    let (id, secret) = (user.id, app.session_secret.clone());
    let cookie = app
        .db
        .run(move |connection| session::create(connection, &secret, id))
        .await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(user)))
}

async fn logout(
    State(app): State<App>,
    Session { token, .. }: Session,
) -> Result<impl IntoResponse, Error> {
    app.db
        .run(move |connection| {
            Ok(connection.execute("DELETE FROM sessions WHERE id = ?1", [token])?)
        })
        .await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session::expired_cookie())],
    ))
}

async fn me(user: User) -> Json<User> {
    Json(user)
}
