//! As mesmas variáveis de ambiente do servidor Node (`src/env.ts`), com os
//! mesmos padrões. Todas são override e nenhuma é requisito.

use std::{
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, Result, bail};

use crate::{features::updates::installer::Installer, log::Level};

#[derive(Debug, Clone)]
pub struct Config {
    /// `0` pede uma porta livre ao sistema.
    pub port: u16,
    /// A porta que se tenta antes, quando outros aparelhos alcançam o servidor: eles
    /// guardam o endereço. Ocupada, vale a de cima. Só quem embute o servidor a pede.
    pub open_port: Option<u16>,
    pub log_level: Level,
    pub db_path: PathBuf,
    /// Endereço imposto pelo ambiente. Vence o que o admin gravou na tela.
    pub host: Option<String>,
    /// Esta instalação oferece na tela o controle de conexões remotas?
    pub host_control: bool,
    pub serve_client: bool,
    pub client_dist: PathBuf,
    /// Desligado, a arte é buscada no provedor toda vez.
    pub art_cache: bool,
    pub art_dir: PathBuf,
    pub art_max_bytes: u64,
    /// Onde saem as versões novas: a lista de releases do repositório, no GitHub.
    pub update_feed: String,
    /// O instalador de uma versão nova espera aqui.
    pub update_dir: PathBuf,
    /// Como se troca esta instalação pela versão nova. Só quem embute o servidor sabe,
    /// e sem isto a tela manda atualizar por fora.
    pub installer: Option<Installer>,
    pub log_dir: PathBuf,
    pub log_max_bytes: u64,
    pub log_files: usize,
}

/// A porta em que se espera achar o Watchpile.
pub const DEFAULT_PORT: u16 = 3210;

impl Config {
    pub fn from_env() -> Result<Self> {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Self> {
        // Vazia conta como ausente: é o que um `compose.yaml` manda quando a
        // variável não está preenchida.
        let var = |name: &str| var(name).filter(|value| !value.trim().is_empty());
        let db_path: PathBuf = var("WATCHPILE_DB_PATH")
            .unwrap_or_else(|| "./data/watchpile.db".into())
            .into();
        let log_max_mb: f64 = parse(var, "WATCHPILE_LOG_MAX_MB", 5.0)?;
        if !(log_max_mb.is_finite() && log_max_mb > 0.0) {
            bail!("WATCHPILE_LOG_MAX_MB must be greater than zero");
        }
        let log_files = parse(var, "WATCHPILE_LOG_FILES", 3)?;
        if log_files == 0 {
            bail!("WATCHPILE_LOG_FILES must be at least 1");
        }

        let art_max_mb: u64 = parse(var, "WATCHPILE_ART_CACHE_MB", 256)?;
        if art_max_mb == 0 {
            bail!("WATCHPILE_ART_CACHE_MB must be at least 1");
        }

        let update_repo =
            var("WATCHPILE_UPDATE_REPO").unwrap_or_else(|| "Digit4w/watchpile-server".into());
        if !is_repository(&update_repo) {
            bail!("WATCHPILE_UPDATE_REPO must look like owner/repository, not \"{update_repo}\"");
        }

        Ok(Self {
            port: parse(var, "PORT", DEFAULT_PORT)?,
            open_port: None,
            log_level: parse(var, "LOG_LEVEL", Level::Info)?,
            host: var("WATCHPILE_HOST").map(|host| host.trim().to_owned()),
            host_control: choice(var, "WATCHPILE_HOST_CONTROL", "off", "ui", false)?,
            serve_client: choice(var, "WATCHPILE_SERVE_CLIENT", "false", "true", true)?,
            client_dist: var("WATCHPILE_CLIENT_DIST_PATH")
                .unwrap_or_else(|| "./client-dist".into())
                .into(),
            art_cache: choice(var, "WATCHPILE_ART_CACHE", "false", "true", true)?,
            art_dir: var("WATCHPILE_ART_CACHE_PATH")
                .map_or_else(|| beside_database(&db_path, "art"), PathBuf::from),
            art_max_bytes: art_max_mb.saturating_mul(1024 * 1024),
            update_feed: format!("https://api.github.com/repos/{update_repo}/releases?per_page=10"),
            update_dir: beside_database(&db_path, "updates"),
            installer: None,
            log_dir: var("WATCHPILE_LOG_PATH")
                .map_or_else(|| beside_database(&db_path, "logs"), PathBuf::from),
            log_max_bytes: (log_max_mb * 1024.0 * 1024.0).round() as u64,
            log_files,
            db_path,
        })
    }
}

/// O banco é o único caminho que o Docker e o desktop declaram, e o resto que
/// precisa sobreviver junto dele mora ao lado.
fn beside_database(db_path: &Path, name: &str) -> PathBuf {
    db_path.parent().unwrap_or(Path::new("")).join(name)
}

fn is_repository(text: &str) -> bool {
    let named = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    };
    text.split_once('/')
        .is_some_and(|(owner, repository)| named(owner) && named(repository))
}

fn parse<T: FromStr>(var: impl Fn(&str) -> Option<String>, name: &str, default: T) -> Result<T>
where
    T::Err: std::error::Error + Send + Sync + 'static,
{
    match var(name) {
        Some(value) => value
            .trim()
            .parse()
            .with_context(|| format!("{name} has an invalid value: {value}")),
        None => Ok(default),
    }
}

fn choice(
    var: impl Fn(&str) -> Option<String>,
    name: &str,
    off: &str,
    on: &str,
    default: bool,
) -> Result<bool> {
    match var(name).as_deref() {
        None => Ok(default),
        Some(value) if value == off => Ok(false),
        Some(value) if value == on => Ok(true),
        Some(value) => bail!("{name} must be \"{off}\" or \"{on}\", not \"{value}\""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(vars: &[(&str, &str)]) -> Result<Config> {
        Config::from_vars(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn boots_without_any_variable() {
        let config = config(&[]).unwrap();
        assert_eq!(config.port, 3210);
        assert_eq!(config.db_path, Path::new("./data/watchpile.db"));
        assert_eq!(config.log_dir, Path::new("./data/logs"));
        assert!(config.serve_client);
        assert!(!config.host_control);
    }

    #[test]
    fn keeps_the_log_beside_the_database() {
        let config = config(&[("WATCHPILE_DB_PATH", "/data/watchpile.db")]).unwrap();
        assert_eq!(config.log_dir, Path::new("/data/logs"));
    }

    #[test]
    fn names_the_variable_that_is_wrong() {
        for (name, value) in [
            ("PORT", "abc"),
            ("LOG_LEVEL", "loud"),
            ("WATCHPILE_SERVE_CLIENT", "yes"),
            ("WATCHPILE_ART_CACHE_MB", "0"),
            ("WATCHPILE_LOG_FILES", "0"),
            ("WATCHPILE_LOG_MAX_MB", "-1"),
            ("WATCHPILE_UPDATE_REPO", "watchpile"),
            ("WATCHPILE_UPDATE_REPO", "a/b/c"),
        ] {
            let error = config(&[(name, value)]).unwrap_err().to_string();
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn reads_an_empty_variable_as_missing() {
        assert_eq!(config(&[("PORT", "")]).unwrap().port, 3210);
    }
}
