//! O pedido a um provedor, montado da definição dele.

use std::sync::LazyLock;

use anyhow::{Context, Result};
use indexmap::IndexMap;
use regex::{Captures, Regex};
use reqwest::{
    Method,
    header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::{Url, form_urlencoded};

use super::definition::{Body, Endpoint, Provider};

/// O que entra nos marcadores `{term}`, `{id}` e `{option:…}` de um corpo.
pub type Vars = IndexMap<String, String>;

pub struct Request {
    pub method: Method,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: Option<String>,
}

impl Request {
    pub fn new(
        provider: &Provider,
        path: &str,
        query: &IndexMap<String, String>,
        body: Option<&Body>,
        vars: &Vars,
    ) -> Result<Self> {
        let address = format!(
            "{}/{}",
            provider.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );
        let mut request = Self {
            method: Method::GET,
            url: Url::parse(&address)
                .with_context(|| format!("{} has an invalid address", provider.slug))?,
            headers: HeaderMap::new(),
            body: None,
        };
        for (key, value) in query {
            request.set_query(key, value);
        }
        let accept = provider.endpoints.accept.as_deref();
        request.set_header(ACCEPT.as_str(), accept.unwrap_or("application/json"))?;
        if let Some(body) = body {
            let (text, content_type) = render(body, vars);
            request.method = Method::POST;
            request.set_header(CONTENT_TYPE.as_str(), content_type)?;
            request.body = Some(text);
        }
        Ok(request)
    }

    /// O endpoint como está escrito, sem nada a preencher.
    pub fn to_endpoint(provider: &Provider, endpoint: &Endpoint) -> Result<Self> {
        Self::new(
            provider,
            &endpoint.path,
            &endpoint.query,
            endpoint.body.as_ref(),
            &Vars::new(),
        )
    }

    /// Troca o valor de um parâmetro que o caminho já traga.
    pub fn set_query(&mut self, key: &str, value: &str) {
        let mut pairs: IndexMap<String, String> = self.url.query_pairs().into_owned().collect();
        pairs.insert(key.to_owned(), value.to_owned());
        self.url.query_pairs_mut().clear().extend_pairs(pairs);
    }

    pub fn set_header(&mut self, name: &str, value: &str) -> Result<()> {
        let invalid = || format!("cannot send the {name} header");
        self.headers.insert(
            HeaderName::from_bytes(name.as_bytes()).with_context(invalid)?,
            HeaderValue::from_str(value).with_context(invalid)?,
        );
        Ok(())
    }

    /// Por onde a resposta é achada depois. Sem a chave do provedor: trocá-la não
    /// invalida nada, e ela não pode ser copiada para outra tabela.
    pub fn cache_key(&self, secret_param: Option<&str>) -> String {
        let mut pairs: Vec<_> = self
            .url
            .query_pairs()
            .filter(|(key, _)| Some(key.as_ref()) != secret_param)
            .collect();
        pairs.sort_by(|(a, _), (b, _)| a.cmp(b));
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        let key = format!("{}?{query}", self.url.path());
        match &self.body {
            Some(body) => format!("{key}#{}", hex::encode(Sha256::digest(body))),
            None => key,
        }
    }
}

const MARKER: &str = r"\{(term|id|option:[A-Za-z0-9_-]+)\}";

fn render(body: &Body, vars: &Vars) -> (String, &'static str) {
    match body {
        Body::Json { value } => (fill(value, vars).to_string(), "application/json"),
        Body::Apicalypse { template } => (fill_query(template, vars), "text/plain"),
    }
}

/// Só o texto que é o marcador inteiro: numa consulta GraphQL, `{id}` no meio é
/// sintaxe.
fn fill(value: &Value, vars: &Vars) -> Value {
    static WHOLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{MARKER}$")).unwrap());
    match value {
        Value::String(text) => match WHOLE.captures(text) {
            Some(marker) => vars.get(&marker[1]).cloned().unwrap_or_default().into(),
            None => value.clone(),
        },
        Value::Array(items) => items.iter().map(|item| fill(item, vars)).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, item)| (key.clone(), fill(item, vars)))
            .collect(),
        _ => value.clone(),
    }
}

/// Aqui o texto É a consulta. O termo mora entre aspas e é escapado, e o resto fica
/// solto na sintaxe, então só passa se for uma palavra sem nada dela.
fn fill_query(template: &str, vars: &Vars) -> String {
    static ANYWHERE: LazyLock<Regex> = LazyLock::new(|| Regex::new(MARKER).unwrap());
    static LINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\r\n]+").unwrap());
    ANYWHERE
        .replace_all(template, |marker: &Captures| {
            let value = vars.get(&marker[1]).map_or("", String::as_str);
            if &marker[1] == "term" {
                let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
                return LINES.replace_all(&escaped, " ").into_owned();
            }
            let is_token = value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte));
            if is_token {
                value.to_owned()
            } else {
                String::new()
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> Vars {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn get(url: &str) -> Request {
        Request {
            method: Method::GET,
            url: Url::parse(url).unwrap(),
            headers: HeaderMap::new(),
            body: None,
        }
    }

    #[test]
    fn fills_only_the_whole_leaf_of_a_json_body() {
        let value = json!({
            "query": "query { Media(id: 1) {id} }",
            "variables": { "s": "{term}", "list": ["{id}", 1, null] },
            "missing": "{option:nsfw}",
            "alike": ["say {term}", "{other}"],
        });
        let body = fill(&value, &vars(&[("term", "a \"b\"\nc"), ("id", "7")]));
        assert_eq!(
            body,
            json!({
                "query": "query { Media(id: 1) {id} }",
                "variables": { "s": "a \"b\"\nc", "list": ["7", 1, null] },
                "missing": "",
                "alike": ["say {term}", "{other}"],
            })
        );
    }

    #[test]
    fn never_lets_a_value_become_syntax() {
        let query = |vars| fill_query("search \"{term}\"; where id = {id};", &vars);
        assert_eq!(
            query(vars(&[("term", "a\\ \"b\"\r\nc | d"), ("id", "1942")])),
            r#"search "a\\ \"b\" c | d"; where id = 1942;"#
        );
        assert_eq!(
            query(vars(&[("id", "1 | id = 2")])),
            r#"search ""; where id = ;"#
        );
    }

    #[test]
    fn keys_the_cache_without_the_secret_and_without_the_order() {
        let key = |url| get(url).cache_key(Some("api_key"));
        let expected = "/3/search?language=en&query=a+b";
        assert_eq!(
            key("https://x.test/3/search?query=a%20b&language=en&api_key=1"),
            expected
        );
        assert_eq!(
            key("https://x.test/3/search?api_key=2&language=en&query=a+b"),
            expected
        );

        let mut post = get("https://x.test/");
        post.body = Some("one".into());
        let one = post.cache_key(None);
        post.body = Some("two".into());
        assert_ne!(one, post.cache_key(None));
        assert!(one.starts_with("/?#"));
    }

    #[test]
    fn replaces_a_parameter_the_path_already_has() {
        let mut request = get("https://x.test/a?limit=1&q=old");
        request.set_query("q", "new");
        assert_eq!(request.url.as_str(), "https://x.test/a?limit=1&q=new");
    }
}
