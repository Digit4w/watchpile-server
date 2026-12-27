//! Ler um campo da resposta de um provedor. Campo que não veio é nulo, e nunca
//! erro: catálogo grande tem buraco.

use std::{borrow::Cow, sync::LazyLock};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use serde_json::Value;

use super::{
    definition::{FieldPath, Provider, YearFormat},
    text,
};

fn walk<'a>(source: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(source, |value, part| match value {
        Value::Object(fields) => fields.get(part),
        Value::Array(items) => items.get(part.parse::<usize>().ok()?),
        _ => None,
    })
}

/// Entre vários caminhos, vale o primeiro que traz algo utilizável.
pub fn read<'a>(source: &'a Value, path: &FieldPath) -> Option<&'a Value> {
    match path {
        FieldPath::One(path) => walk(source, path),
        FieldPath::Any(paths) => paths
            .iter()
            .filter_map(|path| walk(source, path))
            .find(|value| !matches!(value, Value::Null | Value::Object(_))),
    }
}

/// Texto preenchido, ou número escrito como texto.
fn as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
        Value::Number(number) => Some(match number.as_f64() {
            Some(float) if number.is_f64() => float.to_string(),
            _ => number.to_string(),
        }),
        _ => None,
    }
}

pub fn text(source: &Value, path: &FieldPath) -> Option<String> {
    as_text(read(source, path)?)
}

/// O número do começo do texto: `24 episodes` é 24.
pub fn integer(source: &Value, path: &FieldPath) -> Option<i64> {
    static INTEGER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[+-]?[0-9]+").unwrap());
    INTEGER.find(&text(source, path)?)?.as_str().parse().ok()
}

pub fn decimal(source: &Value, path: &FieldPath) -> Option<f64> {
    static DECIMAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+\.?[0-9]*|\.[0-9]+)").unwrap());
    DECIMAL.find(&text(source, path)?)?.as_str().parse().ok()
}

pub fn year(source: &Value, path: &FieldPath, format: Option<YearFormat>) -> Option<i64> {
    let text = text(source, path)?;
    match format {
        Some(YearFormat::UnixSeconds) => year_of_timestamp(text.parse().ok()?),
        None => {
            let digits = text.get(..4)?;
            digits
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| digits.parse().ok())?
        }
    }
}

/// O calendário gregoriano se repete a cada 400 anos, que são 146.097 dias. Aqui o
/// ano começa em março, para o dia a mais do bissexto cair no fim.
fn year_of_timestamp(seconds: f64) -> Option<i64> {
    // O alcance da data do JavaScript. Além disso é lixo, e a conta estouraria.
    if seconds.is_nan() || seconds.abs() > 8.64e12 {
        return None;
    }
    let days = (seconds / 86_400.0).floor() as i64 + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    Some(era * 400 + year + i64::from(day_of_year >= 306))
}

/// O endereço completo da arte. Caminho relativo sem molde é arte nenhuma, e não
/// uma imagem quebrada.
pub fn art(source: &Value, path: &FieldPath, provider: &Provider) -> Option<String> {
    let raw = text(source, path)?;
    let scheme = raw.get(..8).unwrap_or(&raw).to_ascii_lowercase();
    if scheme.starts_with("http://") || scheme.starts_with("https://") {
        return Some(raw);
    }
    let template = provider.art_template.as_ref()?;
    Some(template.replacen("{path}", &raw, 1))
}

pub fn prose(source: &Value, path: &FieldPath, provider: &Provider) -> Option<String> {
    let text = text(source, path)?;
    if provider.writes_html() {
        Some(text::from_html(&text)).filter(|text| !text.is_empty())
    } else {
        Some(text)
    }
}

pub fn encode(value: &str) -> Cow<'_, str> {
    /// O que o `encodeURIComponent` deixa passar.
    const UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'!')
        .remove(b'~')
        .remove(b'*')
        .remove(b'\'')
        .remove(b'(')
        .remove(b')');
    utf8_percent_encode(value, UNRESERVED).into()
}

/// O id externo pode ter barra (`works/OL1W`), e ela continua sendo barra. O que
/// ele não pode é subir de pasta.
pub fn path_with_id(template: &str, external_id: &str) -> Option<String> {
    let segments: Vec<&str> = external_id.split('/').collect();
    if segments
        .iter()
        .any(|segment| matches!(*segment, "." | ".."))
    {
        return None;
    }
    let encoded: Vec<_> = segments.into_iter().map(encode).collect();
    Some(template.replacen("{id}", &encoded.join("/"), 1))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn one(path: &str) -> FieldPath {
        FieldPath::One(path.into())
    }

    #[test]
    fn walks_objects_and_lists() {
        let body = json!({ "a": [{ "b": " x " }], "n": 8.5, "zero": 0, "blank": " " });
        assert_eq!(text(&body, &one("a.0.b")).as_deref(), Some("x"));
        assert_eq!(text(&body, &one("n")).as_deref(), Some("8.5"));
        assert_eq!(text(&body, &one("zero")).as_deref(), Some("0"));
        for path in ["a.1.b", "a.b", "n.x", "blank", "nope"] {
            assert_eq!(text(&body, &one(path)), None, "{path}");
        }
    }

    #[test]
    fn takes_the_first_path_that_has_something() {
        let body = json!({ "en": null, "nested": {}, "native": "進撃", "romaji": "Shingeki" });
        let paths = ["nope", "en", "nested", "native", "romaji"].map(String::from);
        assert_eq!(
            text(&body, &FieldPath::Any(paths.into())).as_deref(),
            Some("進撃")
        );
    }

    #[test]
    fn reads_the_number_a_text_starts_with() {
        let body = json!({ "a": "24 episodes", "b": "about 24", "c": 7.9, "d": "8.4/10" });
        assert_eq!(integer(&body, &one("a")), Some(24));
        assert_eq!(integer(&body, &one("b")), None);
        assert_eq!(integer(&body, &one("c")), Some(7));
        assert_eq!(decimal(&body, &one("d")), Some(8.4));
    }

    #[test]
    fn reads_the_year_of_a_date_and_of_a_timestamp() {
        let of = |value: Value, format| year(&json!({ "at": value }), &one("at"), format);
        assert_eq!(of(json!("1999-10-15"), None), Some(1999));
        assert_eq!(of(json!(2004), None), Some(2004));
        assert_eq!(of(json!("Oct 1999"), None), None);
        assert_eq!(of(json!("99é9"), None), None);

        let unix = Some(YearFormat::UnixSeconds);
        for (seconds, year) in [
            (1_431_993_600, 2015),
            (0, 1970),
            (-1, 1969),
            (951_782_400, 2000),   // 29 de fevereiro
            (1_704_067_199, 2023), // o último segundo
            (1_704_067_200, 2024),
            (-2_208_988_801_i64, 1899),
        ] {
            assert_eq!(of(json!(seconds), unix), Some(year), "{seconds}");
        }
        // Jogo sem data de lançamento não é de 1970.
        assert_eq!(of(Value::Null, unix), None);
        for absurd in ["Infinity", "NaN", "12345678901234567890"] {
            assert_eq!(of(json!(absurd), unix), None, "{absurd}");
        }
    }

    #[test]
    fn keeps_the_id_inside_its_folder() {
        let path = |id| path_with_id("/x/{id}.json", id);
        assert_eq!(path("works/OL1W").as_deref(), Some("/x/works/OL1W.json"));
        assert_eq!(path("a?b#c d").as_deref(), Some("/x/a%3Fb%23c%20d.json"));
        assert_eq!(path("../secret"), None);
        assert_eq!(path("a/./b"), None);
    }
}
