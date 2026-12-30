//! O que se faz com o instalador baixado, que muda de sistema para sistema. O servidor
//! não sabe em qual está: quem o embute diz.

use std::{fmt, path::Path, sync::Arc};

use anyhow::Result;

type Apply = dyn Fn(&Path) -> Result<()> + Send + Sync;

#[derive(Clone)]
pub struct Installer {
    /// Como a atualização termina, na tela de quem a pede.
    pub hint: &'static str,
    apply: Arc<Apply>,
}

impl Installer {
    /// `apply` roda numa thread que pode esperar, e volta antes de o programa fechar.
    pub fn new(
        hint: &'static str,
        apply: impl Fn(&Path) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        let apply = Arc::new(apply);
        Self { hint, apply }
    }

    pub(super) fn apply(&self, file: &Path) -> Result<()> {
        (self.apply)(file)
    }
}

impl fmt::Debug for Installer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Installer")
            .field("hint", &self.hint)
            .finish_non_exhaustive()
    }
}
