//! De onde sai cada chave de provedor: ambiente, arquivo, o que o admin gravou, e
//! por último a que o produto embarca.

use std::{collections::HashMap, env, fs};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::log::{Level, Log};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Env,
    File,
    Stored,
    Embedded,
    None,
}

pub struct Credential {
    pub value: String,
    pub source: Source,
}

/// Entram na compilação, pelo CI. Num build local não existem, e a instalação
/// pede a própria chave em Settings.
fn embedded(provider: &str, key: &str) -> Option<&'static str> {
    match (provider, key) {
        ("tmdb", "api_key") => option_env!("EMBED_TMDB_API_KEY"),
        ("mal", "client_id") => option_env!("EMBED_MAL_CLIENT_ID"),
        _ => None,
    }
}

/// `WATCHPILE_PROVIDER_TMDB_API_KEY`.
pub fn variable(provider: &str, key: &str) -> String {
    let part = |text: &str| {
        text.split(|letter: char| !letter.is_ascii_alphanumeric())
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_uppercase()
    };
    format!("WATCHPILE_PROVIDER_{}_{}", part(provider), part(key))
}

/// Toda chave resolvida passa a sair raspada do log.
pub fn resolve(
    log: &Log,
    provider: &str,
    key: &str,
    stored: &HashMap<String, String>,
) -> Credential {
    let credential = lookup(log, provider, key, stored, |name| env::var(name).ok());
    log.hide(&credential.value);
    credential
}

fn lookup(
    log: &Log,
    provider: &str,
    key: &str,
    stored: &HashMap<String, String>,
    var: impl Fn(&str) -> Option<String>,
) -> Credential {
    let name = variable(provider, key);
    let file_variable = format!("{name}_FILE");
    let read = |path: String| match fs::read_to_string(path.trim()) {
        Ok(contents) => Some(contents),
        Err(error) => {
            log.write(
                Level::Warn,
                "credential file unreadable",
                json!({ "variable": file_variable, "path": path, "code": error.to_string() }),
            );
            None
        }
    };
    let filled = |value: String| Some(value.trim().to_owned()).filter(|value| !value.is_empty());

    var(&name)
        .and_then(filled)
        .map(|value| (value, Source::Env))
        .or_else(|| {
            let value = var(&file_variable).and_then(filled).and_then(read);
            Some((filled(value?)?, Source::File))
        })
        .or_else(|| Some((filled(stored.get(key)?.clone())?, Source::Stored)))
        .or_else(|| Some((filled(embedded(provider, key)?.into())?, Source::Embedded)))
        .map_or(
            Credential {
                value: String::new(),
                source: Source::None,
            },
            |(value, source)| Credential { value, source },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::TempDir;

    #[test]
    fn follows_the_chain_and_skips_what_is_blank() {
        let dir = TempDir::new();
        let log = Log::open(Level::Info, dir.path(), 1024, 1).unwrap();
        let file = dir.path().join("key");
        fs::write(&file, " from-file\n").unwrap();
        let file = file.to_str().unwrap();
        let find = |vars: &[(&str, &str)], stored: &str| {
            let stored = HashMap::from([("client_id".to_owned(), stored.to_owned())]);
            let found = lookup(&log, "my-igdb", "client_id", &stored, |name| {
                vars.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            });
            (found.value, found.source)
        };
        const NAME: &str = "WATCHPILE_PROVIDER_MY_IGDB_CLIENT_ID";
        const FILE: &str = "WATCHPILE_PROVIDER_MY_IGDB_CLIENT_ID_FILE";

        assert_eq!(
            find(&[(NAME, " a "), (FILE, file)], "saved"),
            ("a".into(), Source::Env)
        );
        assert_eq!(
            find(&[(NAME, " "), (FILE, file)], "saved"),
            ("from-file".into(), Source::File)
        );
        assert_eq!(
            find(&[(FILE, "/nope")], "saved"),
            ("saved".into(), Source::Stored)
        );
        assert_eq!(find(&[], " "), (String::new(), Source::None));
    }
}
