//! O texto que o provedor escreveu, pronto para a tela.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

pub fn from_html(raw: &str) -> String {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</p\s*>").unwrap());
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
    static ENTITY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)&(nbsp|quot|apos|#0*39|lt|gt|amp);").unwrap());
    static TRAILING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+\n").unwrap());
    static GAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());

    let text = BREAK.replace_all(raw, "\n");
    let text = TAG.replace_all(&text, "");
    // Uma passada só: `&amp;lt;` é o texto `&lt;`, e não um `<`.
    let text = ENTITY.replace_all(&text, |entity: &Captures| {
        match entity[1].to_ascii_lowercase().as_str() {
            "nbsp" => " ",
            "quot" => "\"",
            "lt" => "<",
            "gt" => ">",
            "amp" => "&",
            _ => "'",
        }
    });
    let text = TRAILING.replace_all(&text, "\n");
    GAP.replace_all(&text, "\n\n").trim().to_owned()
}

/// `ONE_SHOT` vira `One Shot`. Uma palavra curta já em maiúsculas é sigla e fica
/// como está, e as outras siglas a definição declara.
pub fn subtype_label(raw: &str, acronyms: &[String]) -> Option<String> {
    let words: Vec<&str> = raw
        .split(|letter: char| letter.is_whitespace() || letter == '_')
        .filter(|word| !word.is_empty())
        .collect();
    let alone = words.len() == 1;
    let label: Vec<String> = words
        .into_iter()
        .map(|word| {
            let lower = word.to_lowercase();
            if acronyms
                .iter()
                .any(|acronym| acronym.to_lowercase() == lower)
            {
                return word.to_uppercase();
            }
            if alone && word.chars().count() <= 4 && word == word.to_uppercase() {
                return word.to_owned();
            }
            let mut letters = word.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.collect::<String>() + &letters.as_str().to_lowercase()
        })
        .collect();
    Some(label.join(" ")).filter(|label| !label.is_empty())
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(text: String, max: usize, kept: usize) -> String {
    if text.chars().count() <= max {
        return text;
    }
    let head: String = text.chars().take(kept).collect();
    format!("{}…", head.trim_end())
}

/// A frase que o provedor escreveu ao recusar, em qualquer dos lugares onde as
/// APIs costumam pôr.
pub fn refusal_message(body: &str) -> Option<String> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());

    let found = match serde_json::from_str(body) {
        Ok(Value::Object(fields)) => [
            "message",
            "error",
            "error_description",
            "status_message",
            "detail",
            "title",
            "errors",
        ]
        .iter()
        .find_map(|key| match fields.get(*key)? {
            Value::String(text) if *key != "errors" => filled(text),
            Value::Array(items) => match items.first()? {
                Value::String(text) if *key != "errors" => filled(text),
                Value::Object(first) => filled(first.get("message")?.as_str()?),
                _ => None,
            },
            _ => None,
        })?,
        Ok(Value::String(text)) => short(text)?,
        Ok(_) => return None,
        Err(_) => short(body.to_owned())?,
    };
    let clean = collapse(&TAG.replace_all(&found, " "));
    Some(cut(clean, 180, 179)).filter(|text| !text.is_empty())
}

fn filled(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// Uma página inteira não é uma frase.
fn short(text: String) -> Option<String> {
    (text.chars().count() <= 400).then_some(text)
}

/// O corpo cru da recusa, para o admin que está testando a conexão. Sem as chaves
/// que ele acabou de digitar.
pub fn raw_detail<'a>(body: &str, secrets: impl Iterator<Item = &'a String>) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.starts_with('<') {
        return None;
    }
    let text = secrets
        .filter(|secret| secret.len() >= 8)
        .fold(collapse(trimmed), |text, secret| text.replace(secret, "…"));
    Some(cut(text, 400, 400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_html_as_text() {
        assert_eq!(
            from_html(
                "<p>A &quot;b&quot; <i>c</i>&nbsp;</p>\n\n\n<BR/>d &#039;e&#39; &amp;lt; &lt;f&gt;"
            ),
            "A \"b\" c\n\nd 'e' &lt; <f>"
        );
        assert_eq!(from_html(" <br> "), "");
    }

    #[test]
    fn writes_the_constant_of_a_catalog_as_a_label() {
        let label = |raw| subtype_label(raw, &["ova".into(), "tv".into()]);
        for (raw, expected) in [
            ("ONE_SHOT", "One Shot"),
            ("Main Game", "Main Game"),
            ("manga", "Manga"),
            ("ONA", "ONA"),
            ("ova", "OVA"),
            ("TV_SHORT", "TV Short"),
            ("MOVIE", "Movie"),
        ] {
            assert_eq!(label(raw).as_deref(), Some(expected));
        }
        assert_eq!(label(" _ "), None);
    }

    #[test]
    fn finds_the_sentence_of_a_refusal() {
        for (body, expected) in [
            (r#"{"status_message":"Invalid API key"}"#, "Invalid API key"),
            (r#"{"message":" ","error":"bad"}"#, "bad"),
            (r#"{"errors":[{"message":"disabled"}]}"#, "disabled"),
            (r#"{"message":["a","b"]}"#, "a"),
            ("<b>Too</b>\n many", "Too many"),
            (r#""quoted""#, "quoted"),
        ] {
            assert_eq!(refusal_message(body).as_deref(), Some(expected), "{body}");
        }
        for body in ["", "{}", "[1]", r#"{"errors":["x"]}"#, &"x".repeat(401)] {
            assert_eq!(refusal_message(body), None, "{body}");
        }
        let long = format!(r#"{{"message":"{}"}}"#, "é".repeat(200));
        assert_eq!(refusal_message(&long).unwrap().chars().count(), 180);
    }

    #[test]
    fn hides_the_key_the_provider_repeats() {
        let secrets = ["my-secret-key".to_owned(), "short".to_owned()];
        let detail = |body| raw_detail(body, secrets.iter());
        assert_eq!(
            detail("bad key\n my-secret-key short").as_deref(),
            Some("bad key … short")
        );
        assert_eq!(detail("<html>"), None);
        assert_eq!(detail("  "), None);
        assert_eq!(detail(&"x".repeat(500)).unwrap().chars().count(), 401);
    }
}
