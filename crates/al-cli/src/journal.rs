//! Ouverture du journal d'événements de la ligne de commande.

use std::path::Path;

use al_store::Journal;
use anyhow::Context;

/// Ouvre le journal, en créant son dossier au besoin.
pub fn ouvrir(chemin: &Path) -> anyhow::Result<Journal> {
    if let Some(dossier) = chemin.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dossier)
            .with_context(|| format!("création de {}", dossier.display()))?;
    }
    Ok(Journal::ouvrir(chemin)?)
}
