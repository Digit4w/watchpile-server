//! Qual arquivo de uma release serve esta máquina.
//!
//! A extensão separa os sistemas. Um arquivo sem a arquitetura no nome é o de x64, e
//! fora dele só serve o que a declara: Mac Intel e Linux ARM não têm arquivo hoje.

use std::env::consts::{ARCH, OS};

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    /// `sha256:…`, calculado pelo GitHub quando o arquivo subiu.
    #[serde(default)]
    pub digest: Option<String>,
}

pub fn for_this_machine(assets: Vec<Asset>) -> Option<Asset> {
    choose(assets, OS, ARCH)
}

fn choose(assets: Vec<Asset>, os: &str, arch: &str) -> Option<Asset> {
    let extension = match os {
        "macos" => ".dmg",
        "windows" => ".exe",
        "linux" => ".AppImage",
        _ => return None,
    };
    // Como as releases escrevem.
    let arch = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let mut fitting: Vec<_> = assets
        .into_iter()
        .filter(|asset| asset.name.ends_with(extension))
        .collect();
    let tagged = |tag: &str| fitting.iter().position(|asset| has_tag(&asset.name, tag));
    let found = tagged(arch).or_else(|| {
        let untagged = |asset: &Asset| {
            !["arm64", "x64", "ia32", "armv7l"]
                .iter()
                .any(|tag| has_tag(&asset.name, tag))
        };
        fitting.iter().position(untagged).filter(|_| arch == "x64")
    })?;
    Some(fitting.swap_remove(found))
}

fn has_tag(name: &str, tag: &str) -> bool {
    // A primeira parte é o nome do produto, e a última a extensão.
    let mut parts = name.split(['-', '.', '_']).skip(1).peekable();
    while let Some(part) = parts.next() {
        if part == tag && parts.peek().is_some() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_file_that_runs_here() {
        let pick = |names: &[&str], os, arch| {
            let assets = names.iter().map(|name| Asset {
                name: (*name).into(),
                url: String::new(),
                digest: None,
            });
            choose(assets.collect(), os, arch).map(|asset| asset.name)
        };
        let released = [
            "Watchpile-0.3.0-arm64.dmg",
            "Watchpile-0.3.0.AppImage",
            "Watchpile.Setup.0.3.0.exe",
        ];
        for (os, arch, name) in [
            ("macos", "aarch64", Some("Watchpile-0.3.0-arm64.dmg")),
            ("macos", "x86_64", None),
            ("windows", "x86_64", Some("Watchpile.Setup.0.3.0.exe")),
            ("windows", "aarch64", None),
            ("linux", "x86_64", Some("Watchpile-0.3.0.AppImage")),
            ("linux", "aarch64", None),
            ("freebsd", "x86_64", None),
        ] {
            let found = pick(&released, os, arch);
            assert_eq!(found.as_deref(), name, "{os} {arch}");
        }
        // O que declara a arquitetura vence o que não diz nada, em qualquer ordem.
        let both = ["W-1.0.0.exe", "W-1.0.0-x64.exe"];
        let found = pick(&both, "windows", "x86_64");
        assert_eq!(found.as_deref(), Some("W-1.0.0-x64.exe"));
        // Parecer com a etiqueta não basta.
        assert_eq!(pick(&["W-arm64x-1.0.0.dmg"], "macos", "aarch64"), None);
    }
}
