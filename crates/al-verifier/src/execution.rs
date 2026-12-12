//! Étapes 2 et 3 : lancer les commandes déclarées par la brique.

use std::path::Path;
use std::process::Command;

use crate::Probleme;

/// Nombre de lignes de sortie gardées dans le rapport quand une commande échoue.
const LIGNES_GARDEES: usize = 30;

/// Lance les commandes dans l'ordre, depuis le dossier de la brique. S'arrête à
/// la première qui échoue.
pub(crate) fn lancer(chemin: &Path, commandes: &[Vec<String>]) -> Vec<Probleme> {
    for argv in commandes {
        let affichee = argv.join(" ");
        let (programme, args) = argv
            .split_first()
            .expect("commande vide refusée par la conformité");
        let sortie = match Command::new(programme)
            .args(args)
            .current_dir(chemin)
            .output()
        {
            Ok(sortie) => sortie,
            Err(e) => {
                return vec![Probleme {
                    code: "E001",
                    message: format!("`{affichee}` n'a pas pu démarrer : {e}"),
                }];
            }
        };
        if !sortie.status.success() {
            let texte = format!(
                "{}{}",
                String::from_utf8_lossy(&sortie.stdout),
                String::from_utf8_lossy(&sortie.stderr)
            );
            let lignes: Vec<&str> = texte.lines().collect();
            let fin = lignes[lignes.len().saturating_sub(LIGNES_GARDEES)..].join("\n");
            return vec![Probleme {
                code: "E002",
                message: format!("`{affichee}` a échoué ({}) :\n{fin}", sortie.status),
            }];
        }
    }
    vec![]
}
