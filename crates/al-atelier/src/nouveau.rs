//! `al nouveau` : le Base-Kit d'une brique, conforme dès sa création.

use std::path::{Path, PathBuf};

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
environnement = "localhost/autolithe-rust:1.100.1"
preparation = []
proprete = [["true"]]
verification = [["true"]]
"#;

const WIT: &str = r"package autolithe:{nom}@0.1.0;

world {nom} {
  export executer: func(entree: string) -> result<string, string>;
}
";

const README: &str = "# {nom}\n\nTODO : ce que fait la brique, son entrée, sa sortie.\n";

/// Crée `briques/<nom>` dans la brique `parent`. Refuse d'écraser et refuse un
/// nom qui n'est pas en kebab-case.
pub fn creer(parent: &Path, nom: &str) -> Result<PathBuf, String> {
    if !al_verifier::nom_valide(nom) {
        return Err(format!("nom `{nom}` : attendu en kebab-case (`mon-outil`)"));
    }
    let dossier = parent.join(al_verifier::SOUS_BRIQUES).join(nom);
    if dossier.exists() {
        return Err(format!("{} existe déjà", dossier.display()));
    }
    let ecrire = |fichier: &str, modele: &str| {
        let chemin = dossier.join(fichier);
        std::fs::create_dir_all(chemin.parent().expect("chemin dans la brique"))
            .and_then(|()| std::fs::write(&chemin, modele.replace("{nom}", nom)))
            .map_err(|e| format!("écriture de {} : {e}", chemin.display()))
    };
    ecrire(al_core::MANIFEST_FILE, MANIFESTE)?;
    ecrire("wit/monde.wit", WIT)?;
    ecrire("README.md", README)?;
    Ok(dossier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_brique_creee_est_conforme() {
        let racine = tempfile::tempdir().unwrap();
        let dossier = creer(racine.path(), "bonjour").unwrap();
        let rapport = al_verifier::verifier(
            &dossier,
            &al_verifier::Options {
                executer: true,
                isolation: al_verifier::Isolation::Aucune,
            },
        );
        assert!(rapport.reussi(), "{rapport:#?}");
    }

    #[test]
    fn refuse_un_mauvais_nom() {
        let racine = tempfile::tempdir().unwrap();
        assert!(creer(racine.path(), "../evasion").is_err());
        assert!(creer(racine.path(), "Majuscules").is_err());
    }

    #[test]
    fn refuse_d_ecraser() {
        let racine = tempfile::tempdir().unwrap();
        creer(racine.path(), "bonjour").unwrap();
        assert!(creer(racine.path(), "bonjour").is_err());
    }
}
