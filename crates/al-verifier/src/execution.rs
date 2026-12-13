//! Étapes 2 et 3 : lancer les commandes déclarées par la brique.

use std::path::Path;
use std::process::Command;

use al_core::Manifest;

use crate::{Isolation, Probleme};

/// Plafonds d'un conteneur d'étape.
const MEMOIRE: &str = "2g";
const PROCESSUS: &str = "1024";
/// Variables transmises aux commandes lancées sans conteneur.
const ENVIRONNEMENT_TRANSMIS: &[&str] = &[
    "PATH",
    "HOME",
    "TMPDIR",
    "LANG",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
];
/// Où la brique est montée dans le conteneur.
const MONTAGE: &str = "/brique";

/// La commande à lancer pour `argv` : directe, ou enveloppée dans un conteneur.
fn commande(
    chemin: &Path,
    m: &Manifest,
    argv: &[String],
    isolation: &Isolation,
    reseau: bool,
) -> Command {
    match isolation {
        Isolation::Aucune => {
            let (programme, arguments) = argv
                .split_first()
                .expect("commande vide refusée par la conformité");
            let mut c = Command::new(programme);
            // Même sans conteneur, la brique n'hérite pas de l'environnement du
            // noyau (clés de modèles, jetons…) : seulement le strict nécessaire.
            c.args(arguments).current_dir(chemin).env_clear();
            for variable in ENVIRONNEMENT_TRANSMIS {
                if let Some(valeur) = std::env::var_os(variable) {
                    c.env(variable, valeur);
                }
            }
            c
        }
        Isolation::Conteneur { moteur } => {
            let brique = chemin
                .canonicalize()
                .expect("le dossier de la brique existe");
            let mut c = Command::new(moteur);
            c.args(["run", "--rm", "--pull=never", "--userns=keep-id"])
                .args(["--cap-drop=all", "--security-opt=no-new-privileges"])
                .args([
                    format!("--memory={MEMOIRE}"),
                    format!("--pids-limit={PROCESSUS}"),
                ])
                // Avec réseau : le réseau par défaut du moteur (pasta pour podman 5,
                // slirp4netns avant) ; sans réseau : aucune interface.
                .args(if reseau {
                    vec!["--env=CARGO_NET_OFFLINE=false"]
                } else {
                    vec!["--network=none", "--env=CARGO_NET_OFFLINE=true"]
                })
                .arg(format!("--volume={}:{MONTAGE}:Z", brique.display()))
                // Un cache de dépendances par brique : une brique ne peut pas
                // empoisonner celui d'une autre.
                .arg(format!("--volume=al-cache-{}:/cache:Z", m.brique.nom))
                .args([
                    "--env=CARGO_HOME=/cache/cargo",
                    "--env=HOME=/tmp",
                    "--env=CARGO_BUILD_JOBS=2",
                ])
                .arg(format!("--workdir={MONTAGE}"))
                .arg(&m.etapes.environnement)
                .args(argv);
            c
        }
    }
}

/// Nombre de lignes de sortie gardées dans le rapport quand une commande échoue.
const LIGNES_GARDEES: usize = 30;

/// Lance les commandes dans l'ordre, depuis le dossier de la brique. S'arrête à
/// la première qui échoue.
pub(crate) fn lancer(
    chemin: &Path,
    m: &Manifest,
    commandes: &[Vec<String>],
    isolation: &Isolation,
    reseau: bool,
) -> Vec<Probleme> {
    for argv in commandes {
        let affichee = argv.join(" ");
        let sortie = match commande(chemin, m, argv, isolation, reseau).output() {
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
