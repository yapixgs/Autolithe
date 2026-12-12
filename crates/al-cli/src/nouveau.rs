//! `al nouveau` : le Base-Kit d'une brique, conforme dès sa création.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

const MANIFESTE: &str = r#"[brique]
nom = "{nom}"
version = "0.1.0"
genre = "outil"
description = "TODO : une phrase qui dit ce que fait la brique."

[contrat]
wit = "wit"
monde = "{nom}"

[topics]
publie = []
ecoute = []

[droits]
fichiers = []
reseau = []
secrets = []

[etapes]
proprete = [["true"]]
verification = [["true"]]
"#;

const WIT: &str = r"package autolithe:{nom}@0.1.0;

world {nom} {
  export executer: func(entree: string) -> result<string, string>;
}
";

const README: &str = "# {nom}\n\nTODO : ce que fait la brique, son entrée, sa sortie.\n";

/// Crée `briques/<nom>` dans la brique `parent`. Refuse d'écraser.
pub fn creer(parent: &Path, nom: &str) -> anyhow::Result<PathBuf> {
    let dossier = parent.join(al_verifier::SOUS_BRIQUES).join(nom);
    if dossier.exists() {
        bail!("{} existe déjà", dossier.display());
    }
    std::fs::create_dir_all(dossier.join("wit"))
        .with_context(|| format!("création de {}", dossier.display()))?;
    for (fichier, modele) in [
        (al_core::MANIFEST_FILE, MANIFESTE),
        ("wit/monde.wit", WIT),
        ("README.md", README),
    ] {
        std::fs::write(dossier.join(fichier), modele.replace("{nom}", nom))?;
    }
    Ok(dossier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_brique_creee_est_conforme() {
        let racine = tempfile::tempdir().unwrap();
        let dossier = creer(racine.path(), "bonjour").unwrap();
        let rapport = al_verifier::verifier(&dossier, al_verifier::Options { executer: true });
        assert!(rapport.reussi(), "{rapport:#?}");
    }

    #[test]
    fn refuse_d_ecraser() {
        let racine = tempfile::tempdir().unwrap();
        creer(racine.path(), "bonjour").unwrap();
        assert!(creer(racine.path(), "bonjour").is_err());
    }
}
