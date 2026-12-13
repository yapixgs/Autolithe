//! `al nouveau` / `brique_creer` : une brique naît de son gabarit, déjà conforme.

use std::path::{Path, PathBuf};

use al_gabarit::Gabarit;

/// Crée `briques/<nom>` dans la brique `parent`, à partir du gabarit `gabarit`
/// du dossier `gabarits`. Refuse d'écraser et refuse un nom qui n'est pas en
/// kebab-case.
pub fn creer(parent: &Path, gabarits: &Path, gabarit: &str, nom: &str) -> Result<PathBuf, String> {
    if !al_verifier::nom_valide(nom) {
        return Err(format!("nom `{nom}` : attendu en kebab-case (`mon-outil`)"));
    }
    let dossier = parent.join(al_verifier::SOUS_BRIQUES).join(nom);
    if dossier.exists() {
        return Err(format!("{} existe déjà", dossier.display()));
    }
    let g = Gabarit::charger(gabarits, gabarit)?;
    for (fichier, contenu) in g.rendre(nom)? {
        let chemin = dossier.join(&fichier);
        std::fs::create_dir_all(chemin.parent().expect("chemin dans la brique"))
            .and_then(|()| std::fs::write(&chemin, contenu))
            .map_err(|e| format!("écriture de {} : {e}", chemin.display()))?;
    }
    Ok(dossier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gabarits() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gabarits")
    }

    #[test]
    fn la_brique_creee_est_conforme_a_son_gabarit() {
        let racine = tempfile::tempdir().unwrap();
        let dossier = creer(racine.path(), &gabarits(), "outil-rust", "compteur-mots").unwrap();
        let rapport = al_verifier::verifier(
            &dossier,
            &al_verifier::Options {
                executer: false,
                isolation: al_verifier::Isolation::Aucune,
                gabarits: Some(gabarits()),
            },
        );
        assert!(rapport.reussi(), "{rapport:#?}");
    }

    #[test]
    fn refuse_un_mauvais_nom_un_gabarit_inconnu_et_d_ecraser() {
        let racine = tempfile::tempdir().unwrap();
        assert!(creer(racine.path(), &gabarits(), "outil-rust", "../evasion").is_err());
        assert!(creer(racine.path(), &gabarits(), "outil-rust", "Majuscules").is_err());
        assert!(creer(racine.path(), &gabarits(), "inexistant", "essai").is_err());
        creer(racine.path(), &gabarits(), "outil-rust", "essai").unwrap();
        assert!(creer(racine.path(), &gabarits(), "outil-rust", "essai").is_err());
    }
}
