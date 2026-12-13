//! La garde des fichiers : une commande d'étape (un test, un script de
//! construction) qui modifie, crée ou supprime un fichier de la brique — son
//! manifeste comme son code — est un échec, et tout est remis tel quel. Sinon,
//! un test pourrait réécrire le code après la vérification de sa forme.

use std::path::{Path, PathBuf};

use crate::Probleme;

/// Dossiers que les étapes ont le droit d'écrire (produits de construction),
/// à toute profondeur, et le journal du noyau.
const IGNORES: &[&str] = &["target", ".git", ".autolithe"];

pub(crate) struct Fichiers {
    racine: PathBuf,
    contenus: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Fichiers {
    /// Le contenu de chaque fichier sous `racine`.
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

    /// Remet chaque fichier dans son état photographié et signale ceux qui
    /// avaient changé ou disparu, ainsi que les fichiers apparus.
    pub(crate) fn restaurer_si_modifies(&self) -> Vec<Probleme> {
        let mut problemes = Vec::new();
        for (chemin, avant) in &self.contenus {
            let apres = std::fs::read(chemin).ok();
            if &apres != avant {
                if chemin.is_symlink() {
                    let _ = std::fs::remove_file(chemin);
                }
                match avant {
                    Some(contenu) => {
                        std::fs::create_dir_all(chemin.parent().expect("un fichier a un dossier"))
                            .and_then(|()| std::fs::write(chemin, contenu))
                    }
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
        if IGNORES.iter().any(|i| entree.file_name() == *i) {
            continue;
        }
        // Un lien symbolique est un fichier comme un autre : on ne le suit pas.
        if chemin.is_dir() && !chemin.is_symlink() {
            chercher(&chemin, sortie);
        } else {
            sortie.push(chemin);
        }
    }
    sortie.sort();
}
