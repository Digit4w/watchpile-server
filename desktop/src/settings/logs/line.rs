//! O que se diz de uma linha do log. A tela e a cópia dizem o mesmo.
use chrono::{DateTime, Local, NaiveDate};
use serde_json::{Map, Value};
use watchpile_server::api::LogLine;

pub struct Line {
    raw: LogLine,
    pub time: String,
    pub day: NaiveDate,
    /// Os campos como `chave=valor`, numa linha só.
    pub fields: String,
    pub open: bool,
}

impl Line {
    pub fn new(raw: LogLine) -> Self {
        let at = DateTime::from_timestamp_millis(raw.at() as i64)
            .unwrap_or_default()
            .with_timezone(&Local);
        let mut fields = Vec::new();
        flatten(&raw.fields, "", &mut fields);
        Self {
            time: at.format("%H:%M:%S").to_string(),
            day: at.date_naive(),
            fields: fields.join(" "),
            open: false,
            raw,
        }
    }

    pub fn at(&self) -> f64 {
        self.raw.at()
    }

    pub fn message(&self) -> &str {
        &self.raw.msg
    }

    pub fn is_error(&self) -> bool {
        self.raw.level >= 50
    }

    pub fn is_warning(&self) -> bool {
        !self.is_error() && self.raw.level >= 40
    }

    /// Não se traduz: é o que quem recebe o log procura.
    pub fn level(&self) -> &'static str {
        match self.raw.level {
            60.. => "FATAL",
            50.. => "ERROR",
            40.. => "WARN",
            30.. => "INFO",
            20.. => "DEBUG",
            _ => "TRACE",
        }
    }

    /// De onde o erro veio.
    pub fn details(&self) -> Option<&str> {
        let error = self.raw.err.as_ref()?;
        error.stack.as_deref().or(error.message.as_deref())
    }

    /// A linha como se lê, sem os detalhes.
    pub fn text(&self) -> String {
        [&self.time, self.level(), self.message(), &self.fields]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `{ req: { path } }` vira `req.path=…`. Uma lista não se abre: índice como nome é ruído.
fn flatten(fields: &Map<String, Value>, prefix: &str, out: &mut Vec<String>) {
    for (key, value) in fields {
        match value {
            Value::Object(inner) => flatten(inner, &format!("{prefix}{key}."), out),
            Value::String(text) => out.push(format!("{prefix}{key}={text}")),
            other => out.push(format!("{prefix}{key}={other}")),
        }
    }
}

/// O que vai para a área de transferência. Os detalhes vão sempre, abertos na tela ou
/// não: quem recebe o trecho precisa deles.
pub fn copied<'a>(lines: impl IntoIterator<Item = &'a Line>) -> String {
    let mut text = Vec::new();
    for line in lines {
        text.push(line.text());
        let details = line.details().unwrap_or_default().lines();
        text.extend(details.map(|row| format!("    {}", row.trim_start())));
    }
    text.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{Line, copied};
    use serde_json::{Value, json};

    fn line(level: i64, msg: &str, fields: Value, err: Value) -> Line {
        let line = json!({
            "time": 1_789_000_000_000_i64, "level": level, "msg": msg, "fields": fields, "err": err,
        });
        Line::new(serde_json::from_value(line).unwrap())
    }

    #[test]
    fn a_line_reads_flat() {
        let request = json!({
            "req": { "method": "GET", "path": "/api" }, "ids": [1, 2], "ok": true, "by": null,
        });
        let line = line(30, "Request completed", request, Value::Null);
        assert_eq!(
            line.fields,
            "req.method=GET req.path=/api ids=[1,2] ok=true by=null"
        );
        assert_eq!(
            line.text(),
            format!("{} INFO Request completed {}", line.time, line.fields)
        );
    }

    #[test]
    fn only_warnings_and_errors_stand_out() {
        let seen = [10, 20, 30, 40, 50, 60].map(|level| {
            let line = line(level, "", json!({}), Value::Null);
            (line.level(), line.is_warning(), line.is_error())
        });
        assert_eq!(
            seen,
            [
                ("TRACE", false, false),
                ("DEBUG", false, false),
                ("INFO", false, false),
                ("WARN", true, false),
                ("ERROR", false, true),
                ("FATAL", false, true),
            ]
        );
    }

    #[test]
    fn what_is_copied_carries_the_details() {
        let failed = line(
            50,
            "It broke",
            json!({}),
            json!({ "type": "Error", "message": "no", "stack": "Error: no\n    at here" }),
        );
        let quiet = line(30, "Fine", json!({ "a": 1 }), Value::Null);
        let time = &failed.time;
        assert_eq!(
            copied([&failed, &quiet]),
            format!("{time} ERROR It broke\n    Error: no\n    at here\n{time} INFO Fine a=1")
        );
    }
}
