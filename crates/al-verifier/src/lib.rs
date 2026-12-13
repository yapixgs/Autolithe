//! La boucle **conformité → propreté → vérification**.
//!
//! 1. **Conformité** : le noyau contrôle la forme de la brique (manifeste,
//!    arborescence, topics, droits, contrat WIT).
//! 2. **Propreté** : les commandes `etapes.preparation` (avec réseau), puis
//!    `etapes.proprete` de la brique (format, lint).
//! 3. **Vérification** : les commandes `etapes.verification` (tests).
//!
//! Les étapes s'enchaînent dans cet ordre ; la première qui échoue arrête la
//! boucle et les suivantes sont marquées `sautee`. Les sous-briques (dossiers de
//! `briques/` qui contiennent un `brique.toml`) sont vérifiées de la même façon :
//! la norme est fractale.

mod conformite;
mod execution;
mod garde;

pub use conformite::{motif_outil_valide, nom_valide};

use std::path::{Path, PathBuf};

use al_core::MANIFEST_FILE;
use serde::Serialize;

/// Dossier des sous-briques d'une brique.
pub const SOUS_BRIQUES: &str = "briques";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Etape {
    Conformite,
    Proprete,
    Verification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Statut {
    Reussie,
    Echouee,
    Sautee,
}

/// Un écart à la norme, identifié par un code stable (`C001`…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Probleme {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RapportEtape {
    pub etape: Etape,
    pub statut: Statut,
    pub problemes: Vec<Probleme>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rapport {
    pub chemin: PathBuf,
    /// Nom de la brique, si le manifeste a pu être lu.
    pub nom: Option<String>,
    pub etapes: Vec<RapportEtape>,
    pub sous_briques: Vec<Rapport>,
}

impl Rapport {
    /// Aucune étape n'a échoué, ni ici ni dans les sous-briques. Une étape
    /// sautée parce qu'elle n'était pas demandée (`executer: false`) ne compte
    /// pas comme un échec ; après un échec, les étapes suivantes sont sautées
    /// mais l'échec, lui, est bien là.
    #[must_use]
    pub fn reussi(&self) -> bool {
        self.etapes.iter().all(|e| e.statut != Statut::Echouee)
            && self.sous_briques.iter().all(Rapport::reussi)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Lancer les commandes de propreté et de vérification. Sans cela, seule la
    /// conformité est contrôlée et les autres étapes sont `sautee`.
    pub executer: bool,
    pub isolation: Isolation,
    /// Le dossier des gabarits du noyau. Sans lui, une brique qui déclare un
    /// gabarit est refusée (on ne peut pas vérifier sa forme).
    pub gabarits: Option<PathBuf>,
}

/// Où tournent les commandes d'une brique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Isolation {
    /// Dans un conteneur `etapes.environnement`, lancé par `moteur` (podman) :
    /// seul le dossier de la brique est monté, pas de réseau hors préparation,
    /// aucune capacité, mémoire et processus bornés. C'est le mode par défaut.
    Conteneur { moteur: String },
    /// Directement sur la machine. Réservé au code de confiance (et à
    /// l'intérieur d'un conteneur déjà isolé).
    Aucune,
}

/// Vérifie la brique du dossier `chemin` et ses sous-briques.
#[must_use]
pub fn verifier(chemin: &Path, options: &Options) -> Rapport {
    let (manifeste, conformite) = conformite::controler(chemin, options.gabarits.as_deref());
    let mut etapes = vec![rapport_etape(Etape::Conformite, conformite)];
    // Les commandes d'une brique ne modifient aucun de ses fichiers : ni ses
    // manifestes (genre, droits, harnais), ni son code après la vérification
    // de sa forme. Ce serait contourner l'atelier, le gabarit et la Constitution.
    let fichiers_avant = garde::Fichiers::photographier(chemin);

    for etape in [Etape::Proprete, Etape::Verification] {
        let precedente_ok = etapes.iter().all(|e| e.statut == Statut::Reussie);
        let commandes = manifeste.as_ref().map(|m| match etape {
            Etape::Proprete => &m.etapes.proprete,
            Etape::Verification => &m.etapes.verification,
            Etape::Conformite => unreachable!(),
        });
        etapes.push(match commandes {
            Some(commandes) if precedente_ok && options.executer => {
                let m = manifeste
                    .as_ref()
                    .expect("commandes lues dans le manifeste");
                let mut problemes = Vec::new();
                if etape == Etape::Proprete {
                    problemes = execution::lancer(
                        chemin,
                        m,
                        &m.etapes.preparation,
                        &options.isolation,
                        true,
                    );
                }
                if problemes.is_empty() {
                    problemes = execution::lancer(chemin, m, commandes, &options.isolation, false);
                }
                problemes.extend(fichiers_avant.restaurer_si_modifies());
                rapport_etape(etape, problemes)
            }
            _ => RapportEtape {
                etape,
                statut: Statut::Sautee,
                problemes: vec![],
            },
        });
    }

    Rapport {
        chemin: chemin.to_path_buf(),
        nom: manifeste.map(|m| m.brique.nom),
        etapes,
        sous_briques: sous_briques(chemin)
            .iter()
            .map(|sous| verifier(sous, options))
            .collect(),
    }
}

fn rapport_etape(etape: Etape, problemes: Vec<Probleme>) -> RapportEtape {
    RapportEtape {
        etape,
        statut: if problemes.is_empty() {
            Statut::Reussie
        } else {
            Statut::Echouee
        },
        problemes,
    }
}

/// Les dossiers de `briques/` qui contiennent un manifeste, triés par nom.
fn sous_briques(chemin: &Path) -> Vec<PathBuf> {
    let dossier = chemin.join(SOUS_BRIQUES);
    if !dossier.is_dir() {
        return vec![];
    }
    let mut sous: Vec<PathBuf> = std::fs::read_dir(&dossier)
        .unwrap_or_else(|e| panic!("lecture de {}: {e}", dossier.display()))
        .map(|entree| entree.expect("entrée de dossier illisible").path())
        .filter(|p| p.join(MANIFEST_FILE).is_file())
        .collect();
    sous.sort();
    sous
}
