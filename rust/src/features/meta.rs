use axum::{Json, response::Html};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{VERSION, error::Error, session::User};

/// Público, porque é o que o Docker chama sem sessão.
pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

#[derive(Serialize, Deserialize)]
pub struct Meta {
    pub version: String,
}

/// Pede sessão: publicar a versão antes do login ajudaria quem procura
/// instalação desatualizada.
pub async fn meta(_: User) -> Json<Meta> {
    Json(Meta {
        version: VERSION.to_owned(),
    })
}

/// O contrato inteiro, inclusive o que este servidor ainda não responde.
pub async fn openapi() -> Result<Json<Value>, Error> {
    let mut document: Value =
        serde_json::from_str(include_str!("../../../openapi.json")).map_err(anyhow::Error::from)?;
    document["info"]["version"] = json!(VERSION);
    Ok(Json(document))
}

pub async fn reference() -> Html<&'static str> {
    Html(
        r#"<!doctype html>
<html>
  <head>
    <title>Watchpile API</title>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
  </head>
  <body>
    <script id="api-reference" data-url="/doc"></script>
    <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
  </body>
</html>
"#,
    )
}
