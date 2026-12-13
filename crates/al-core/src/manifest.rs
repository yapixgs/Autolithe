//! Le manifeste d'une brique : `brique.toml`.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Nom du fichier manifeste à la racine de chaque brique.
pub const MANIFEST_FILE: &str = "brique.toml";

/// Le contenu de `brique.toml`. Toutes les sections sont obligatoires, sauf
/// `contrat` qui n'est facultatif que pour une brique de genre `noyau`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub brique: Identite,
    pub contrat: Option<Contrat>,
    pub execution: Option<Execution>,
    pub harnais: Option<Harnais>,
    pub topics: Topics,
    pub droits: Droits,
    pub etapes: Etapes,
}

/// Identité et empreinte de la brique.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identite {
    /// Identifiant unique, en kebab-case (`verificateur-wit`).
    pub nom: String,
    /// Version `SemVer`. Un contrat cassé impose une nouvelle version majeure.
    pub version: semver::Version,
    pub genre: Genre,
    /// Le gabarit dont la brique suit la forme (`outil-rust`). Obligatoire pour
    /// les genres qui contiennent du code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gabarit: Option<String>,
    /// Une phrase : ce que fait la brique.
    pub description: String,
}

/// Le genre d'une brique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Genre {
    /// Le noyau lui-même (la brique racine du dépôt).
    Noyau,
    /// Une fonction pure ou un outil appelé par tuyau.
    Outil,
    /// Une page, une route ou une API : un composant `wasi:http/proxy` qui
    /// reçoit une requête HTTP et rend une réponse.
    Web,
    /// Un agent IA (harnais + modèle).
    Agent,
    /// Un service qui tourne en continu.
    Service,
    /// Une couche anti-corruption vers un système externe.
    Traduction,
    /// Un élément d'infrastructure (stockage, forge…).
    Infra,
}

impl std::fmt::Display for Genre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Genre::Noyau => "noyau",
            Genre::Outil => "outil",
            Genre::Web => "web",
            Genre::Agent => "agent",
            Genre::Service => "service",
            Genre::Traduction => "traduction",
            Genre::Infra => "infra",
        })
    }
}

/// Contrat des tuyaux : un monde WIT décrit ce que la brique reçoit et produit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Contrat {
    /// Chemin du dossier ou du fichier WIT, relatif à la brique.
    pub wit: PathBuf,
    /// Nom du monde WIT que la brique implémente.
    pub monde: String,
}

/// Comment le noyau exécute la brique.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    /// Le composant WebAssembly construit par `etapes.verification`, relatif à la brique.
    pub composant: PathBuf,
    /// Plafond de mémoire, en Mio.
    pub memoire_mio: u32,
    /// Plafond de calcul, en millions d'unités de carburant wasmtime.
    pub carburant_millions: u64,
    /// Plafond de temps réel, en secondes (une brique qui attend ne brûle pas de carburant).
    pub duree_max_s: u32,
}

/// Le harnais d'un agent IA (genre `agent`) : son rôle, son modèle, ses
/// consignes, les outils de l'atelier qu'il a le droit d'utiliser et la forme
/// obligatoire de son résultat. Un agent se réveille sur les topics qu'il écoute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Harnais {
    /// Rôle, en une phrase (`architecte : découpe une intention en tâches`).
    pub role: String,
    /// Profil de modèle, défini dans `modeles.toml` à la racine du système.
    pub modele: String,
    /// Fichier Markdown des consignes (le message système), relatif à la brique.
    pub consignes: PathBuf,
    /// Outils de l'atelier autorisés. `<brique>__*` autorise les fonctions d'une
    /// brique, `*__*` celles de toutes les briques.
    pub outils: Vec<String>,
    /// Schéma JSON du résultat, relatif à la brique : l'agent ne peut rendre
    /// qu'une valeur conforme.
    pub sortie: PathBuf,
    /// Nombre maximal d'échanges avec le modèle avant abandon.
    pub tours_max: u32,
}

/// Les topics publiés et écoutés sur le bus d'événements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Topics {
    /// Topics que la brique publie. Pas de joker.
    pub publie: Vec<String>,
    /// Topics que la brique écoute. Jokers : `*` (un segment), `>` (la fin).
    pub ecoute: Vec<String>,
}

/// Liste blanche des droits. Tout ce qui n'est pas listé est refusé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Droits {
    /// Chemins accessibles, relatifs à la brique.
    pub fichiers: Vec<String>,
    /// Hôtes réseau joignables.
    pub reseau: Vec<String>,
    /// Références de secrets utilisables (`PROD_DEPLOY_KEY`). Jamais les valeurs.
    pub secrets: Vec<String>,
}

/// Les commandes de la boucle « conformité → propreté → vérification ».
///
/// La conformité est contrôlée par le noyau. La propreté (format, lint) et la
/// vérification (tests) sont déclarées par la brique, dans son langage.
/// Chaque commande est un tableau d'arguments, lancé sans shell depuis le
/// dossier de la brique. Isolées, elles tournent dans un conteneur
/// `environnement`, sans réseau sauf pour la `preparation`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Etapes {
    /// Image OCI dans laquelle tournent les commandes quand elles sont isolées
    /// (`localhost/autolithe-rust:1.100.1`).
    pub environnement: String,
    /// Commandes de préparation, les seules à avoir le réseau (télécharger les
    /// dépendances : `cargo fetch`). Elles ne doivent exécuter aucun code de la brique.
    pub preparation: Vec<Vec<String>>,
    pub proprete: Vec<Vec<String>>,
    pub verification: Vec<Vec<String>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("impossible de lire {chemin}: {source}")]
    Lecture {
        chemin: PathBuf,
        source: std::io::Error,
    },
    #[error("{chemin} n'est pas un brique.toml valide: {source}")]
    Format {
        chemin: PathBuf,
        source: Box<toml::de::Error>,
    },
}

impl Manifest {
    /// Désérialise le texte d'un `brique.toml`.
    pub fn depuis_texte(texte: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(texte)
    }

    /// Lit et désérialise `brique.toml` dans le dossier `brique`.
    pub fn charger(brique: &Path) -> Result<Self, ManifestError> {
        let chemin = brique.join(MANIFEST_FILE);
        let texte = std::fs::read_to_string(&chemin).map_err(|source| ManifestError::Lecture {
            chemin: chemin.clone(),
            source,
        })?;
        toml::from_str(&texte).map_err(|source| ManifestError::Format {
            chemin,
            source: Box::new(source),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
[brique]
nom = "bonjour"
version = "0.1.0"
genre = "outil"
description = "Dit bonjour."

[contrat]
wit = "wit"
monde = "bonjour"

[topics]
publie = ["bonjour.dit"]
ecoute = []

[droits]
fichiers = []
reseau = []
secrets = []

[etapes]
environnement = "localhost/autolithe-rust:1.100.1"
preparation = [["cargo", "fetch"]]
proprete = [["cargo", "fmt", "--check"]]
verification = [["cargo", "test"]]
"#;

    #[test]
    fn lit_un_manifeste_minimal() {
        let m: Manifest = toml::from_str(MINIMAL).unwrap();
        assert_eq!(m.brique.nom, "bonjour");
        assert_eq!(m.brique.genre, Genre::Outil);
        assert_eq!(m.brique.version, semver::Version::new(0, 1, 0));
        assert_eq!(m.etapes.proprete, vec![vec!["cargo", "fmt", "--check"]]);
    }

    #[test]
    fn refuse_un_champ_inconnu() {
        let texte = MINIMAL.replace("[droits]", "[droits]\nroot = true");
        assert!(toml::from_str::<Manifest>(&texte).is_err());
    }

    #[test]
    fn refuse_une_section_manquante() {
        let texte = MINIMAL.replace("[droits]\nfichiers = []\nreseau = []\nsecrets = []\n", "");
        assert!(toml::from_str::<Manifest>(&texte).is_err());
    }

    #[test]
    fn refuse_une_version_non_semver() {
        let texte = MINIMAL.replace("0.1.0", "v1");
        assert!(toml::from_str::<Manifest>(&texte).is_err());
    }
}
