//! O log de diagnóstico, no MESMO formato que o servidor Node grava (uma linha
//! JSON do pino): a tela de logs lê os dois, e quem atualizar vai ter um arquivo
//! com linhas dos dois servidores.
//!
//! Cada linha vai para stdout e para o arquivo com rotação, já sem segredo.

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    str::FromStr,
    sync::{LazyLock, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use regex::Regex;
use serde_json::{Map, Value, json};

/// Os números são os do pino, e a tela de logs filtra por eles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace = 10,
    Debug = 20,
    Info = 30,
    Warn = 40,
    Error = 50,
    Fatal = 60,
    Silent = 100,
}

#[derive(Debug)]
pub struct UnknownLevel;

impl std::fmt::Display for UnknownLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("expected fatal, error, warn, info, debug, trace or silent")
    }
}

impl std::error::Error for UnknownLevel {}

impl FromStr for Level {
    type Err = UnknownLevel;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(match value {
            "trace" => Self::Trace,
            "debug" => Self::Debug,
            "info" => Self::Info,
            "warn" => Self::Warn,
            "error" => Self::Error,
            "fatal" => Self::Fatal,
            "silent" => Self::Silent,
            _ => return Err(UnknownLevel),
        })
    }
}

pub struct Log {
    level: Level,
    file: Mutex<RotatingFile>,
    redactor: Redactor,
}

impl Log {
    pub fn open(level: Level, dir: &Path, max_bytes: u64, files: usize) -> io::Result<Self> {
        Ok(Self {
            level,
            file: Mutex::new(RotatingFile::open(dir, max_bytes, files)?),
            redactor: Redactor::default(),
        })
    }

    /// Daqui em diante este valor sai raspado de qualquer linha.
    pub fn hide(&self, secret: &str) {
        self.redactor.register(secret);
    }

    /// O texto sem segredo nenhum que este servidor conheça.
    pub fn redact(&self, text: &str) -> String {
        self.redactor.redact(text)
    }

    /// `fields` é um objeto, e entra na linha antes da mensagem.
    pub fn write(&self, level: Level, message: &str, fields: Value) {
        if level < self.level {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let mut line = Map::new();
        line.insert("level".into(), json!(level as u8));
        line.insert("time".into(), json!(now));
        line.insert("pid".into(), json!(std::process::id()));
        if let Value::Object(fields) = fields {
            line.extend(fields);
        }
        line.insert("msg".into(), json!(message));

        let mut text = self.redact(&Value::Object(line).to_string());
        text.push('\n');
        // Log que não consegue ser escrito não derruba o servidor.
        let _ = io::stdout().write_all(text.as_bytes());
        let _ = self
            .file
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(text.as_bytes());
    }
}

const REDACTED: &str = "[redacted]";
/// Segredo mais curto que isto casaria com qualquer coisa.
const MIN_SECRET_LENGTH: usize = 8;

static SENSITIVE_JSON_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)("(?:cookie|set-cookie|authorization|proxy-authorization|password|client-id|x-mal-client-id|client_secret|access_token)"\s*:\s*)"(?:[^"\\]|\\.)*""#,
    )
    .expect("valid pattern")
});

static SENSITIVE_QUERY_PARAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)([?&](?:api_key|apikey|client_id|client_secret|access_token|token|password)=)[^&\s"'\\]+"#,
    )
    .expect("valid pattern")
});

/// Raspa a linha já serializada, por valor e por nome, como `log-redact.ts`.
#[derive(Default)]
struct Redactor(Mutex<BTreeSet<String>>);

impl Redactor {
    fn register(&self, secret: &str) {
        let secret = secret.trim();
        if secret.len() >= MIN_SECRET_LENGTH {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(secret.to_owned());
        }
    }

    fn redact(&self, line: &str) -> String {
        let mut out = line.to_owned();
        for secret in self.0.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            if out.contains(secret) {
                out = out.replace(secret, REDACTED);
            }
        }
        let out = SENSITIVE_JSON_KEY.replace_all(&out, format!("$1\"{REDACTED}\""));
        SENSITIVE_QUERY_PARAM
            .replace_all(&out, format!("$1{REDACTED}"))
            .into_owned()
    }
}

/// `0` é o atual, e os outros vão do mais novo ao mais velho.
pub fn log_file_name(index: usize) -> String {
    match index {
        0 => "watchpile.log".into(),
        _ => format!("watchpile.{index}.log"),
    }
}

struct RotatingFile {
    dir: PathBuf,
    max_bytes: u64,
    files: usize,
    current: File,
    size: u64,
}

impl RotatingFile {
    fn open(dir: &Path, max_bytes: u64, files: usize) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let current = Self::append(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
            max_bytes,
            files,
            // O teto não recomeça do zero num servidor que reinicia muito.
            size: current.metadata()?.len(),
            current,
        })
    }

    fn append(dir: &Path) -> io::Result<File> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(log_file_name(0)))
    }

    fn write(&mut self, line: &[u8]) -> io::Result<()> {
        // `size > 0`: linha maior que o teto vai assim mesmo, num arquivo só dela.
        if self.size > 0 && self.size + line.len() as u64 > self.max_bytes {
            self.rotate()?;
        }
        self.current.write_all(line)?;
        self.size += line.len() as u64;
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        let path = |index| self.dir.join(log_file_name(index));
        if self.files == 1 {
            self.current.set_len(0)?;
        } else {
            for index in (0..self.files - 1).rev() {
                if path(index).exists() {
                    fs::rename(path(index), path(index + 1))?;
                }
            }
        }
        self.current = Self::append(&self.dir)?;
        self.size = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::TempDir;

    fn read(dir: &TempDir, index: usize) -> String {
        fs::read_to_string(dir.path().join(log_file_name(index))).unwrap()
    }

    #[test]
    fn rotates_before_the_line_that_would_not_fit() {
        let dir = TempDir::new();
        let mut file = RotatingFile::open(dir.path(), 4, 3).unwrap();
        for line in ["one\n", "two\n", "thr\n", "fou\n"] {
            file.write(line.as_bytes()).unwrap();
        }
        assert_eq!(
            [read(&dir, 0), read(&dir, 1), read(&dir, 2)],
            ["fou\n", "thr\n", "two\n"]
        );
        assert!(!dir.path().join(log_file_name(3)).exists());
    }

    #[test]
    fn counts_what_the_file_already_had() {
        let dir = TempDir::new();
        let open = || RotatingFile::open(dir.path(), 10, 2).unwrap();
        open().write(b"12345678\n").unwrap();
        open().write(b"abc\n").unwrap();
        assert_eq!([read(&dir, 0), read(&dir, 1)], ["abc\n", "12345678\n"]);
    }

    #[test]
    fn keeps_a_single_file_under_the_ceiling() {
        let dir = TempDir::new();
        let mut file = RotatingFile::open(dir.path(), 4, 1).unwrap();
        file.write(b"one\n").unwrap();
        file.write(b"two\n").unwrap();
        assert_eq!(read(&dir, 0), "two\n");
    }

    #[test]
    fn hides_secrets_by_value_and_by_name() {
        let redactor = Redactor::default();
        redactor.register("tmdb-key-0123456789");
        redactor.register("abc");
        let line = json!({
            "msg": "GET /movie?q=x&k=tmdb-key-0123456789 abcdef",
            "url": "https://api.x/token?client_id=idv&grant_type=cc",
            "headers": { "Cookie": "a\"b\\c", "accept": "*/*" },
        })
        .to_string();

        let out: Value = serde_json::from_str(&redactor.redact(&line)).unwrap();
        assert_eq!(out["msg"], "GET /movie?q=x&k=[redacted] abcdef");
        assert_eq!(
            out["url"],
            "https://api.x/token?client_id=[redacted]&grant_type=cc"
        );
        assert_eq!(out["headers"]["Cookie"], REDACTED);
        assert_eq!(out["headers"]["accept"], "*/*");
    }

    #[test]
    fn writes_the_shape_the_logs_screen_reads() {
        let dir = TempDir::new();
        let log = Log::open(Level::Info, dir.path(), 1024, 1).unwrap();
        log.write(Level::Debug, "quiet", json!({}));
        log.write(Level::Warn, "loud", json!({ "port": 1 }));
        let line: Value = serde_json::from_str(&read(&dir, 0)).unwrap();
        assert_eq!(
            (&line["level"], &line["port"], &line["msg"]),
            (&json!(40), &json!(1), &json!("loud"))
        );
        assert!(line["time"].is_u64());
    }
}
