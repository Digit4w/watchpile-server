//! A definição de um provedor, e a receita de cada par (tipo, provedor), como
//! estão gravadas no banco.

use std::{collections::HashMap, time::Duration};

use indexmap::IndexMap;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::json;

#[derive(Deserialize)]
#[serde(
    tag = "style",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Auth {
    None,
    QueryKey {
        param: String,
        credential: String,
    },
    HeaderKey {
        header: String,
        #[serde(default)]
        prefix: String,
        credential: String,
    },
    OauthClientCredentials {
        token_url: String,
        header: String,
        #[serde(default)]
        prefix: String,
        /// O client id viaja também num cabeçalho dele.
        id_header: Option<String>,
        credentials: OauthKeys,
    },
    /// Estilo que esta versão não conhece.
    #[serde(other)]
    Unsupported,
}

/// O nome das duas credenciais, e não o valor delas.
#[derive(Deserialize)]
pub struct OauthKeys {
    pub id: String,
    pub secret: String,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    pub per_second: f64,
    pub burst: f64,
}

#[derive(Deserialize)]
pub struct CredentialSpec {
    pub key: String,
    pub label: String,
    pub help: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct OptionSpec {
    pub key: String,
    /// `boolean` ou `string`.
    #[serde(rename = "type")]
    pub kind: String,
    pub label: String,
    pub default: Value,
}

/// O corpo do pedido, para quem só responde a `POST`.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    Json { value: Value },
    Apicalypse { template: String },
}

#[derive(Deserialize, Default)]
pub struct Endpoint {
    pub path: String,
    #[serde(default)]
    pub query: IndexMap<String, String>,
    pub body: Option<Body>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchEndpoint {
    #[serde(flatten)]
    pub endpoint: Endpoint,
    pub query_param: String,
    pub results_path: Option<FieldPath>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoints {
    pub search: SearchEndpoint,
    #[serde(default)]
    pub detail: Endpoint,
    #[serde(default)]
    pub test: Endpoint,
    pub accept: Option<String>,
    text_format: Option<String>,
}

/// Onde o campo está na resposta: um caminho com pontos, ou vários para tentar em
/// ordem.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum FieldPath {
    One(String),
    Any(Vec<String>),
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum YearFormat {
    UnixSeconds,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldMap {
    pub external_id: FieldPath,
    pub title: FieldPath,
    pub year: Option<FieldPath>,
    pub year_format: Option<YearFormat>,
    pub total: Option<FieldPath>,
    pub art: Option<FieldPath>,
    pub synopsis: Option<FieldPath>,
    pub subtype: Option<FieldPath>,
    #[serde(default)]
    pub subtype_acronyms: Vec<String>,
    pub relations: Option<RelationMap>,
    pub recommendations: Option<RelationMap>,
    pub score: Option<FieldPath>,
    pub votes: Option<FieldPath>,
    #[serde(default)]
    pub links: Vec<LinkMap>,
    pub unit_groups: Option<UnitGroupMap>,
}

#[derive(Deserialize)]
pub struct LinkMap {
    pub label: String,
    pub path: FieldPath,
    pub template: Option<String>,
}

#[derive(Deserialize)]
pub struct UnitGroupMap {
    pub path: FieldPath,
    pub number: FieldPath,
    pub name: FieldPath,
    pub count: Option<FieldPath>,
    pub art: Option<FieldPath>,
    pub label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationMap {
    pub path: FieldPath,
    pub kind: Option<FieldPath>,
    pub kind_const: Option<String>,
    pub id: FieldPath,
    pub title: FieldPath,
    pub art: Option<FieldPath>,
    pub year: Option<FieldPath>,
    pub year_format: Option<YearFormat>,
    pub type_token: Option<FieldPath>,
    /// Em JSON:API o vínculo só aponta, e a obra vem em outra lista do corpo.
    pub include_ref: Option<FieldPath>,
    pub include_path: Option<FieldPath>,
}

#[derive(Deserialize)]
pub struct UnitMap {
    pub number: FieldPath,
    pub title: Option<FieldPath>,
    pub synopsis: Option<FieldPath>,
    pub art: Option<FieldPath>,
    pub date: Option<FieldPath>,
    pub runtime: Option<FieldPath>,
}

pub struct Provider {
    pub slug: String,
    pub name: String,
    pub base_url: String,
    pub attribution: Option<String>,
    pub art_template: Option<String>,
    pub auth: Auth,
    /// O estilo como está escrito, que é o que a tela mostra.
    pub auth_style: String,
    pub rate_limit: Option<RateLimit>,
    pub timeout: Duration,
    pub endpoints: Endpoints,
    pub field_map: FieldMap,
    pub credentials: Vec<CredentialSpec>,
    pub options: Vec<OptionSpec>,
    pub credential_values: HashMap<String, String>,
    pub option_values: IndexMap<String, Value>,
}

impl Provider {
    const COLUMNS: &str = "slug, name, base_url, attribution, art_template, auth,
        auth ->> 'style', rate_limit, timeout_ms, endpoints, field_map, credentials,
        options, credential_values, option_values";

    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            slug: row.get(0)?,
            name: row.get(1)?,
            base_url: row.get(2)?,
            attribution: row.get(3)?,
            art_template: row.get(4)?,
            auth: json(row, 5)?,
            auth_style: row.get(6)?,
            rate_limit: json(row, 7)?,
            timeout: Duration::from_millis(row.get::<_, u32>(8)?.into()),
            endpoints: json(row, 9)?,
            field_map: json(row, 10)?,
            credentials: json(row, 11)?,
            options: json(row, 12)?,
            credential_values: json(row, 13)?,
            option_values: json(row, 14)?,
        })
    }

    pub fn find(connection: &Connection, slug: &str) -> rusqlite::Result<Option<Self>> {
        connection
            .prepare_cached(&format!(
                "SELECT {} FROM providers WHERE slug = ?1",
                Self::COLUMNS
            ))?
            .query_row([slug], Self::from_row)
            .optional()
    }

    pub fn all(connection: &Connection) -> rusqlite::Result<Vec<Self>> {
        connection
            .prepare_cached(&format!(
                "SELECT {} FROM providers ORDER BY id",
                Self::COLUMNS
            ))?
            .query_map([], Self::from_row)?
            .collect()
    }

    /// O valor de cada opção declarada: o que o admin gravou, ou o padrão.
    pub fn effective_options(&self) -> IndexMap<&str, &Value> {
        self.options
            .iter()
            .map(|spec| {
                let value = self.option_values.get(&spec.key).unwrap_or(&spec.default);
                (spec.key.as_str(), value)
            })
            .collect()
    }

    pub fn writes_html(&self) -> bool {
        self.endpoints.text_format.as_deref() == Some("html")
    }
}

/// O que muda de um tipo para outro no mesmo provedor. Vazio vale o do provedor.
#[derive(Default)]
pub struct Binding {
    pub search_path: Option<String>,
    pub search_body: Option<Body>,
    pub field_map: Option<FieldMap>,
    pub detail_path: Option<String>,
    pub detail_body: Option<Body>,
    pub detail_field_map: Option<FieldMap>,
    /// Vazio é ler os vínculos do próprio detalhe.
    pub relations_path: Option<String>,
    pub units_path: Option<String>,
    pub unit_map: Option<UnitMap>,
}

impl Binding {
    pub fn find(
        connection: &Connection,
        media_type: &str,
        provider: &str,
    ) -> rusqlite::Result<Option<Self>> {
        connection
            .prepare_cached(
                "SELECT search_path, search_body, field_map, detail_path, detail_body,
                        detail_field_map, relations_path, units_path, unit_map
                   FROM media_type_providers
                  WHERE media_type_slug = ?1 AND provider_slug = ?2",
            )?
            .query_row([media_type, provider], |row| {
                Ok(Self {
                    search_path: row.get(0)?,
                    search_body: json(row, 1)?,
                    field_map: json(row, 2)?,
                    detail_path: row.get(3)?,
                    detail_body: json(row, 4)?,
                    detail_field_map: json(row, 5)?,
                    relations_path: row.get(6)?,
                    units_path: row.get(7)?,
                    unit_map: json(row, 8)?,
                })
            })
            .optional()
    }

    pub fn detail_fields<'a>(&'a self, provider: &'a Provider) -> &'a FieldMap {
        self.detail_field_map
            .as_ref()
            .or(self.field_map.as_ref())
            .unwrap_or(&provider.field_map)
    }
}
