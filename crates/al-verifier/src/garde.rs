//! La garde des manifestes : une commande d'étape qui réécrit un `brique.toml`
//! est un échec, et le manifeste est remis tel quel.

use std::path::{Path, PathBuf};

use al_core::MANIFEST_FILE;

use crate::Probleme;

/// Dossiers où l'on ne cherche pas de manifeste (produits de construction).
const IGNORES: &[&str] = &["target", ".git"];

pub(crate) struct Manifestes {
    racine: PathBuf,
    contenus: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Manifestes {
    /// Le contenu de chaque `brique.toml` sous `racine`.
    pub(crate) fn photographier(racine: &Path) -> Self {
        let mut chemins = Vec::new();
        chercher(racine, &mut chemins);
        Self {
            racine: racine.to_path_buf(),
            contenus: chemins
                .into_iter()
                .map(|c| {
                    let contenu = std::fs::read(&c).ok();
                    (c, contenu)
                })
                .collect(),
        }
    }

    /// Remet chaque manifeste dans son état photographié et signale ceux qui
    /// avaient changé, ainsi que les manifestes apparus.
    pub(crate) fn restaurer_si_modifies(&self) -> Vec<Probleme> {
        let mut problemes = Vec::new();
        for (chemin, avant) in &self.contenus {
            let apres = std::fs::read(chemin).ok();
            if &apres != avant {
                match avant {
                    Some(contenu) => std::fs::write(chemin, contenu),
                    None => std::fs::remove_file(chemin),
                }
                .unwrap_or_else(|e| panic!("restauration de {} : {e}", chemin.display()));
                problemes.push(Probleme {
                    code: "E003",
                    message: format!(
                        "une commande a modifié {} : remis tel quel",
                        chemin.display()
                    ),
                });
            }
        }
        let mut maintenant = Vec::new();
        chercher(&self.racine, &mut maintenant);
        for nouveau in maintenant
            .into_iter()
            .filter(|c| self.contenus.iter().all(|(a, _)| a != c))
        {
            std::fs::remove_file(&nouveau)
                .unwrap_or_else(|e| panic!("suppression de {} : {e}", nouveau.display()));
            problemes.push(Probleme {
                code: "E003",
                message: format!("une commande a créé {} : supprimé", nouveau.display()),
            });
        }
        problemes
    }
}

fn chercher(dossier: &Path, sortie: &mut Vec<PathBuf>) {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return;
    };
    for entree in entrees.filter_map(Result::ok) {
        let chemin = entree.path();
        let nom = entree.file_name();
        if chemin.is_symlink() || IGNORES.iter().any(|i| nom == *i) {
            continue;
        }
        if chemin.is_dir() {
            chercher(&chemin, sortie);
        } else if nom == MANIFEST_FILE {
            sortie.push(chemin);
        }
    }
    sortie.sort();
}
