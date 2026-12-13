//! Les gabarits : la forme imposée d'une brique.
//!
//! Un gabarit (`gabarits/<nom>/gabarit.toml` + `modele/`) fixe, pour un genre de
//! brique : la liste exacte de ses fichiers, le contenu des fichiers imposés, les
//! parties imposées du manifeste (contrat, exécution, étapes) et la structure du
//! code. Une brique ne choisit pas sa forme : elle remplit les zones libres.
//!
//! Les gabarits font partie du noyau : ils ne changent que par une PR humaine.

mod rust;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use al_core::{Genre, MANIFEST_FILE, Manifest};
use serde::Deserialize;

/// Dossier des gabarits, à la racine du noyau.
pub const DOSSIER: &str = "gabarits";
/// Le descripteur d'un gabarit.
const DESCRIPTEUR: &str = "gabarit.toml";
/// Les fichiers à recopier, avec `{nom}` et `{crate}` remplacés.
const MODELE: &str = "modele";
/// Dossiers produits par la construction, jamais vérifiés.
const IGNORES: &[&str] = &["target", ".git"];

/// Comment un fichier du gabarit est vérifié.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// `brique.toml` : les parties imposées par le gabarit sont vérifiées.
    Manifeste,
    /// Contenu imposé, vérifié à l'identique.
    Fixe,
    /// Contenu libre (contrat, documentation) ; le fichier doit exister.
    Libre,
    /// Contenu libre dans une structure imposée (règles `structure`).
    Structure,
}

/// Un écart à la forme imposée, avec un code stable (`F001`…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecart {
    pub code: &'static str,
    pub message: String,
}

fn ecart(code: &'static str, message: impl Into<String>) -> Ecart {
    Ecart {
        code,
        message: message.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Descripteur {
    nom: String,
    version: semver::Version,
    genre: Genre,
    description: String,
    structure: String,
    fichiers: BTreeMap<String, Mode>,
}

/// Un gabarit chargé.
#[derive(Debug, Clone)]
pub struct Gabarit {
    pub nom: String,
    pub version: semver::Version,
    pub genre: Genre,
    pub description: String,
    /// Le jeu de règles qui vérifie les fichiers de mode `structure`.
    pub structure: String,
    pub fichiers: BTreeMap<String, Mode>,
    dossier: PathBuf,
}

/// Les jeux de règles de structure connus du noyau.
const STRUCTURES: &[&str] = &["rust-outil"];

impl Gabarit {
    /// Charge le gabarit `nom` du dossier `gabarits`.
    pub fn charger(gabarits: &Path, nom: &str) -> Result<Self, String> {
        let dossier = gabarits.join(nom);
        let chemin = dossier.join(DESCRIPTEUR);
        let texte =
            std::fs::read_to_string(&chemin).map_err(|e| format!("gabarit `{nom}` : {e}"))?;
        let d: Descripteur =
            toml::from_str(&texte).map_err(|e| format!("gabarit `{nom}` : {e}"))?;
        if d.nom != nom {
            return Err(format!(
                "gabarit `{nom}` : son descripteur s'appelle `{}`",
                d.nom
            ));
        }
        if !STRUCTURES.contains(&d.structure.as_str()) {
            return Err(format!(
                "gabarit `{nom}` : structure `{}` inconnue du noyau",
                d.structure
            ));
        }
        if d.fichiers.get(MANIFEST_FILE) != Some(&Mode::Manifeste) {
            return Err(format!(
                "gabarit `{nom}` : `{MANIFEST_FILE}` doit être en mode manifeste"
            ));
        }
        for chemin in d.fichiers.keys() {
            if !dossier.join(MODELE).join(chemin).is_file() {
                return Err(format!("gabarit `{nom}` : modèle `{chemin}` absent"));
            }
        }
        Ok(Self {
            nom: d.nom,
            version: d.version,
            genre: d.genre,
            description: d.description,
            structure: d.structure,
            fichiers: d.fichiers,
            dossier,
        })
    }

    /// Les gabarits disponibles, triés par nom.
    pub fn lister(gabarits: &Path) -> Result<Vec<Self>, String> {
        let entrees =
            std::fs::read_dir(gabarits).map_err(|e| format!("{} : {e}", gabarits.display()))?;
        let mut noms: Vec<String> = entrees
            .filter_map(Result::ok)
            .filter(|e| e.path().join(DESCRIPTEUR).is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        noms.sort();
        noms.iter().map(|n| Self::charger(gabarits, n)).collect()
    }

    /// Le contenu de chaque fichier pour une brique nommée `nom`.
    pub fn rendre(&self, nom: &str) -> Result<Vec<(String, String)>, String> {
        self.fichiers
            .keys()
            .map(|chemin| {
                let modele = std::fs::read_to_string(self.dossier.join(MODELE).join(chemin))
                    .map_err(|e| format!("modèle `{chemin}` : {e}"))?;
                Ok((chemin.clone(), remplacer(&modele, nom)))
            })
            .collect()
    }

    /// Le mode d'un fichier de la brique, s'il fait partie du gabarit.
    #[must_use]
    pub fn mode(&self, chemin: &str) -> Option<Mode> {
        self.fichiers.get(chemin).copied()
    }

    /// Vérifie que la brique du dossier `brique`, de manifeste `manifeste`, suit
    /// le gabarit : genre, fichiers exacts, fichiers imposés, parties imposées du
    /// manifeste, structure du code.
    #[must_use]
    pub fn verifier(&self, brique: &Path, manifeste: &Manifest) -> Vec<Ecart> {
        let nom = &manifeste.brique.nom;
        let mut ecarts = Vec::new();
        if manifeste.brique.genre != self.genre {
            ecarts.push(ecart(
                "F001",
                format!(
                    "le gabarit `{}` est pour le genre `{}`, pas `{}`",
                    self.nom, self.genre, manifeste.brique.genre
                ),
            ));
        }
        let rendus = match self.rendre(nom) {
            Ok(r) => r,
            Err(e) => return vec![ecart("F001", e)],
        };

        let mut presents = Vec::new();
        lister(brique, brique, &mut presents);
        for chemin in &presents {
            if !self.fichiers.contains_key(chemin) {
                ecarts.push(ecart(
                    "F002",
                    format!("`{chemin}` ne fait pas partie du gabarit `{}`", self.nom),
                ));
            }
        }
        for (chemin, attendu) in &rendus {
            let Ok(contenu) = std::fs::read_to_string(brique.join(chemin)) else {
                ecarts.push(ecart(
                    "F002",
                    format!("`{chemin}` manque (gabarit `{}`)", self.nom),
                ));
                continue;
            };
            match self.fichiers[chemin] {
                Mode::Fixe if &contenu != attendu => ecarts.push(ecart(
                    "F003",
                    format!("`{chemin}` est imposé par le gabarit et ne doit pas être modifié"),
                )),
                Mode::Libre | Mode::Fixe => {}
                Mode::Manifeste => ecarts.extend(self.verifier_manifeste(manifeste, attendu)),
                Mode::Structure => ecarts.extend(match self.structure.as_str() {
                    "rust-outil" => rust::verifier_outil(&contenu, nom, chemin),
                    autre => unreachable!("structure `{autre}` refusée au chargement"),
                }),
            }
        }
        ecarts
    }

    /// Les parties du manifeste imposées par le gabarit : gabarit, genre,
    /// contrat, composant et étapes. Le reste (description, version, topics,
    /// droits, quotas) appartient à la brique.
    #[must_use]
    pub fn verifier_manifeste(&self, manifeste: &Manifest, attendu: &str) -> Vec<Ecart> {
        let modele = match Manifest::depuis_texte(attendu) {
            Ok(m) => m,
            Err(e) => return vec![ecart("F001", format!("modèle de manifeste invalide : {e}"))],
        };
        let mut ecarts = Vec::new();
        let mut comparer = |partie: &str, egal: bool| {
            if !egal {
                ecarts.push(ecart(
                    "F004",
                    format!("`{partie}` est imposé par le gabarit `{}`", self.nom),
                ));
            }
        };
        comparer(
            "brique.gabarit",
            manifeste.brique.gabarit == modele.brique.gabarit,
        );
        comparer("[contrat]", manifeste.contrat == modele.contrat);
        comparer(
            "execution.composant",
            manifeste.execution.as_ref().map(|e| &e.composant)
                == modele.execution.as_ref().map(|e| &e.composant),
        );
        comparer("[etapes]", manifeste.etapes == modele.etapes);
        ecarts
    }
}

/// Le nom de crate Rust d'une brique : tirets remplacés par des soulignés.
#[must_use]
pub fn nom_crate(nom: &str) -> String {
    nom.replace('-', "_")
}

fn remplacer(modele: &str, nom: &str) -> String {
    modele
        .replace("{nom}", nom)
        .replace("{crate}", &nom_crate(nom))
}

/// Les fichiers d'une brique, relatifs, sans les produits de construction ni les
/// sous-briques.
fn lister(racine: &Path, dossier: &Path, sortie: &mut Vec<String>) {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return;
    };
    for entree in entrees.filter_map(Result::ok) {
        let chemin = entree.path();
        let nom = entree.file_name();
        if IGNORES.iter().any(|i| nom == *i) {
            continue;
        }
        if chemin.is_dir() && !chemin.is_symlink() {
            lister(racine, &chemin, sortie);
        } else if let Ok(relatif) = chemin.strip_prefix(racine) {
            sortie.push(relatif.to_string_lossy().into_owned());
        }
    }
    sortie.sort();
}

/// Le dossier des gabarits du noyau qui contient `chemin` : on remonte jusqu'à
/// une brique de genre `noyau` qui a un dossier `gabarits/`.
#[must_use]
pub fn trouver(chemin: &Path) -> Option<PathBuf> {
    let depart = chemin.canonicalize().ok()?;
    depart.ancestors().find_map(|d| {
        let noyau = Manifest::charger(d).is_ok_and(|m| m.brique.genre == Genre::Noyau);
        let gabarits = d.join(DOSSIER);
        (noyau && gabarits.is_dir()).then_some(gabarits)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gabarits() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gabarits")
    }

    /// Écrit une brique rendue par le gabarit dans un dossier temporaire.
    fn brique(nom: &str) -> (tempfile::TempDir, Gabarit) {
        let g = Gabarit::charger(&gabarits(), "outil-rust").unwrap();
        let d = tempfile::tempdir().unwrap();
        for (chemin, contenu) in g.rendre(nom).unwrap() {
            let f = d.path().join(&chemin);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, contenu).unwrap();
        }
        (d, g)
    }

    fn codes(d: &Path, g: &Gabarit) -> Vec<&'static str> {
        let m = Manifest::charger(d).unwrap();
        g.verifier(d, &m).into_iter().map(|e| e.code).collect()
    }

    #[test]
    fn une_brique_rendue_est_conforme() {
        let (d, g) = brique("compteur-mots");
        assert_eq!(codes(d.path(), &g), Vec::<&str>::new());
        let cargo = std::fs::read_to_string(d.path().join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"compteur-mots\""));
        let m = Manifest::charger(d.path()).unwrap();
        assert_eq!(
            m.execution.unwrap().composant,
            Path::new("target/wasm32-wasip2/release/compteur_mots.wasm")
        );
    }

    #[test]
    fn fichiers_en_trop_manquants_ou_modifies() {
        let (d, g) = brique("essai");
        std::fs::write(d.path().join("notes.txt"), "x").unwrap();
        std::fs::remove_file(d.path().join("README.md")).unwrap();
        std::fs::write(d.path().join("Cargo.toml"), "[package]\nname = \"essai\"\n").unwrap();
        std::fs::create_dir_all(d.path().join("target/x")).unwrap();
        std::fs::write(d.path().join("target/x/y"), "ignoré").unwrap();
        let mut c = codes(d.path(), &g);
        c.sort_unstable();
        assert_eq!(c, ["F002", "F002", "F003"]);
    }

    #[test]
    fn les_parties_imposees_du_manifeste() {
        let (d, g) = brique("essai");
        let chemin = d.path().join(MANIFEST_FILE);
        let texte = std::fs::read_to_string(&chemin).unwrap();
        // Les parties libres peuvent changer.
        let libre = texte
            .replace(
                "À écrire : une phrase qui dit ce que fait la brique.",
                "Compte.",
            )
            .replace("memoire_mio = 16", "memoire_mio = 32");
        std::fs::write(&chemin, &libre).unwrap();
        assert_eq!(codes(d.path(), &g), Vec::<&str>::new());
        // Les étapes ne peuvent pas être affaiblies.
        std::fs::write(
            &chemin,
            libre.replace("[\"cargo\", \"test\", \"--offline\"],\n", ""),
        )
        .unwrap();
        assert_eq!(codes(d.path(), &g), ["F004"]);
    }

    #[test]
    fn charger_refuse_un_gabarit_inconnu() {
        assert!(Gabarit::charger(&gabarits(), "inexistant").is_err());
        assert_eq!(
            Gabarit::lister(&gabarits())
                .unwrap()
                .iter()
                .map(|g| g.nom.as_str())
                .collect::<Vec<_>>(),
            ["outil-rust"]
        );
    }

    #[test]
    fn trouver_les_gabarits_depuis_une_brique() {
        let bonjour = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../briques/bonjour");
        assert_eq!(trouver(&bonjour), Some(gabarits().canonicalize().unwrap()));
        assert_eq!(trouver(Path::new("/")), None);
    }
}
