//! As escolhas deste aparelho: o que no client web mora no `localStorage`.
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "desktop.json";

#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ViewMode {
    CompactList,
    List,
    CompactGrid,
    #[default]
    Grid,
}

impl ViewMode {
    pub const ALL: [Self; 4] = [Self::CompactList, Self::List, Self::CompactGrid, Self::Grid];
    /// Uma pilha se reconhece pelo nome, e na grade compacta ele não cabe.
    pub const PILES: [Self; 3] = [Self::CompactList, Self::List, Self::Grid];

    pub fn is_list(self) -> bool {
        matches!(self, Self::CompactList | Self::List)
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::CompactList => "view-compact-list.svg",
            Self::List => "view-list.svg",
            Self::CompactGrid => "view-compact-grid.svg",
            Self::Grid => "view-grid.svg",
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    /// A barra lateral só com os ícones.
    pub sidebar_collapsed: bool,
    pub library_view: ViewMode,
    pub piles_view: ViewMode,
    /// Dentro de uma pilha.
    pub pile_view: ViewMode,
    /// Em que tipo se procurou por último.
    pub search_type: Option<String>,
}

impl Prefs {
    /// Arquivo ausente ou ilegível é o padrão: são gostos, e não dados.
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Muda uma escolha, e só ela: cada tela cuida da sua.
    pub fn change(dir: &Path, change: impl FnOnce(&mut Self)) {
        let mut prefs = Self::load(dir);
        change(&mut prefs);
        let saved = serde_json::to_vec_pretty(&prefs)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(dir.join(FILE), bytes));
        if let Err(error) = saved {
            eprintln!("the preferences were not saved: {error}");
        }
    }
}
