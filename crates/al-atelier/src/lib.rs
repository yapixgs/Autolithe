//! L'atelier : les outils que l'IA utilise pour faire grandir le système.
//!
//! Chaque outil agit sur les briques d'une **racine** (la brique noyau et ses
//! sous-briques de `briques/`) et publie ce qu'il fait dans le journal. Les
//! règles de la Constitution sont appliquées ici :
//! - le noyau n'est jamais modifié par un outil (règle 6) ;
//! - une brique ne peut pas élargir ses propres droits (règle 4) ;
//! - toute écriture reste dans le dossier de la brique.
//!
//! Les fonctions des briques exécutables deviennent elles aussi des outils,
//! nommés `<brique>__<fonction>`, avec le schéma JSON de leur contrat WIT.

pub mod mcp;
pub mod nouveau;

use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use al_core::{MANIFEST_FILE, Manifest, Topic};
use al_store::Journal;
use serde_json::{Value, json};

/// Séparateur entre brique et fonction dans le nom d'un outil de brique.
const SEPARATEUR: &str = "__";

/// Un outil : nom, description et schéma JSON de ses arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Outil {
    pub nom: String,
    pub description: String,
    pub schema: Value,
}

/// Le résultat d'un appel d'outil. `modifie` indique que la liste des outils a
/// pu changer (une brique créée, modifiée ou reconstruite).
#[derive(Debug, Clone, PartialEq)]
pub struct Reponse {
    pub valeur: Value,
    pub modifie: bool,
}

pub struct Atelier {
    racine: PathBuf,
    journal: Journal,
    isolation: al_verifier::Isolation,
    /// `<racine>/gabarits`, s'il existe.
    gabarits: Option<PathBuf>,
}

/// Publie le rapport d'une vérification : `brique.verifiee` ou `brique.refusee`.
pub fn publier_verification(
    journal: &Journal,
    rapport: &al_verifier::Rapport,
) -> Result<(), String> {
    let topic = if rapport.reussi() {
        "brique.verifiee"
    } else {
        "brique.refusee"
    };
    publier(
        journal,
        topic,
        rapport.nom.as_deref().unwrap_or("?"),
        &serde_json::to_value(rapport).expect("un rapport se sérialise"),
    )
}

/// Exécute une fonction de brique et publie `brique.executee` ou `brique.echouee`.
pub fn executer_et_publier(
    journal: &Journal,
    dossier: &Path,
    manifeste: &Manifest,
    fonction: &str,
    entree: &Value,
) -> Result<Value, String> {
    let debut = Instant::now();
    let resultat = al_runtime::executer(dossier, manifeste, fonction, entree);
    let duree_ms = debut.elapsed().as_millis();
    let nom = &manifeste.brique.nom;
    match resultat {
        Ok(sortie) => {
            publier(
                journal,
                "brique.executee",
                nom,
                &json!({"fonction": fonction, "entree": entree, "sortie": sortie, "duree_ms": duree_ms}),
            )?;
            Ok(sortie)
        }
        Err(e) => {
            publier(
                journal,
                "brique.echouee",
                nom,
                &json!({"fonction": fonction, "entree": entree, "erreur": e.to_string(), "duree_ms": duree_ms}),
            )?;
            Err(e.to_string())
        }
    }
}

/// Publie un événement du noyau.
pub fn publier(
    journal: &Journal,
    topic: &str,
    source: &str,
    donnees: &Value,
) -> Result<(), String> {
    let topic = Topic::publie(topic).expect("topic du noyau valide");
    journal
        .publier(&topic, source, donnees)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn chaine<'a>(args: &'a Value, cle: &str) -> Result<&'a str, String> {
    args.get(cle)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("argument `{cle}` (chaîne) manquant"))
}

fn schema(proprietes: &Value, requis: &[&str]) -> Value {
    json!({"type": "object", "properties": proprietes, "required": requis, "additionalProperties": false})
}

impl Atelier {
    #[must_use]
    pub fn new(racine: PathBuf, journal: Journal, isolation: al_verifier::Isolation) -> Self {
        let gabarits = Some(racine.join(al_gabarit::DOSSIER)).filter(|g| g.is_dir());
        Self {
            racine,
            journal,
            isolation,
            gabarits,
        }
    }

    fn options(&self) -> al_verifier::Options {
        al_verifier::Options {
            executer: true,
            isolation: self.isolation.clone(),
            gabarits: self.gabarits.clone(),
        }
    }

    fn gabarits(&self) -> Result<&Path, String> {
        self.gabarits
            .as_deref()
            .ok_or_else(|| format!("pas de dossier `{}` à la racine", al_gabarit::DOSSIER))
    }

    #[must_use]
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// Les briques de la racine : (nom, dossier, manifeste). Celles dont le
    /// manifeste est illisible sont ignorées (`al verifier` les signale).
    #[must_use]
    pub fn briques(&self) -> Vec<(String, PathBuf, Manifest)> {
        let mut dossiers = vec![self.racine.clone()];
        let sous = self.racine.join(al_verifier::SOUS_BRIQUES);
        if let Ok(entrees) = std::fs::read_dir(&sous) {
            let mut liste: Vec<PathBuf> = entrees
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(MANIFEST_FILE).is_file())
                .collect();
            liste.sort();
            dossiers.extend(liste);
        }
        dossiers
            .into_iter()
            .filter_map(|d| {
                Manifest::charger(&d)
                    .ok()
                    .map(|m| (m.brique.nom.clone(), d, m))
            })
            .collect()
    }

    /// La brique `nom`. Deux briques du même nom sont une erreur : on ne sait
    /// pas laquelle est la vraie.
    pub fn brique(&self, nom: &str) -> Result<(PathBuf, Manifest), String> {
        let mut trouvees: Vec<_> = self
            .briques()
            .into_iter()
            .filter(|(n, _, _)| n == nom)
            .collect();
        match trouvees.len() {
            0 => Err(format!("brique `{nom}` introuvable")),
            1 => {
                let (_, d, m) = trouvees.remove(0);
                Ok((d, m))
            }
            _ => Err(format!(
                "plusieurs briques s'appellent `{nom}` : corrigez les manifestes"
            )),
        }
    }

    /// Une brique que les outils ont le droit de modifier : ni le noyau, ni un agent.
    pub fn brique_modifiable(&self, nom: &str) -> Result<(PathBuf, Manifest), String> {
        let (dossier, manifeste) = self.brique(nom)?;
        match manifeste.brique.genre {
            al_core::Genre::Noyau => {
                return Err("le noyau ne se modifie que par une PR validée par un humain (Constitution, règle 6)".into());
            }
            al_core::Genre::Agent => {
                return Err("un agent ne modifie pas les agents : leurs consignes se changent par une PR humaine (Constitution, règle 6)".into());
            }
            _ => {}
        }
        Ok((dossier, manifeste))
    }

    /// La liste complète des outils : ceux de l'atelier, puis une entrée par
    /// fonction de brique exécutable déjà construite.
    #[must_use]
    pub fn outils(&self) -> Vec<Outil> {
        let mut outils = outils_fixes();
        for (nom, dossier, manifeste) in self.briques() {
            let Ok(signatures) = al_runtime::signatures(&dossier, &manifeste) else {
                continue;
            };
            for s in signatures {
                outils.push(Outil {
                    nom: format!("{nom}{SEPARATEUR}{}", s.fonction),
                    description: format!(
                        "Brique `{nom}` : {} Fonction `{}`. Sortie : {}",
                        manifeste.brique.description, s.fonction, s.sortie
                    ),
                    schema: s.entree,
                });
            }
        }
        outils
    }

    /// Vérifie la brique `nom` (boucle complète, avec l'isolation de l'atelier)
    /// et publie le résultat.
    pub fn verifier(&self, nom: &str) -> Result<al_verifier::Rapport, String> {
        let (dossier, _) = self.brique(nom)?;
        let rapport = al_verifier::verifier(&dossier, &self.options());
        publier_verification(&self.journal, &rapport)?;
        Ok(rapport)
    }

    /// Appelle l'outil `nom` avec les arguments `args` (un objet JSON).
    pub fn appeler(&self, nom: &str, args: &Value) -> Result<Reponse, String> {
        let lecture = |valeur| {
            Ok(Reponse {
                valeur,
                modifie: false,
            })
        };
        let ecriture = |valeur| {
            Ok(Reponse {
                valeur,
                modifie: true,
            })
        };
        match nom {
            "briques_lister" => lecture(self.lister()),
            "brique_lire_fichier" => {
                lecture(self.lire_fichier(chaine(args, "brique")?, chaine(args, "chemin")?)?)
            }
            "brique_lister_fichiers" => lecture(self.lister_fichiers(chaine(args, "brique")?)?),
            "journal_lire" => lecture(self.journal_lire(args)?),
            "gabarits_lister" => lecture(self.gabarits_lister()?),
            "besoin_publier" => {
                publier(
                    &self.journal,
                    "besoin.capacite",
                    "atelier",
                    &json!({"besoin": chaine(args, "description")?}),
                )?;
                lecture(json!("besoin publié sur besoin.capacite"))
            }
            "brique_creer" => {
                let nom = chaine(args, "nom")?;
                let gabarit = chaine(args, "gabarit")?;
                let dossier = nouveau::creer(&self.racine, self.gabarits()?, gabarit, nom)?;
                publier(
                    &self.journal,
                    "brique.creee",
                    nom,
                    &json!({"chemin": dossier, "gabarit": gabarit}),
                )?;
                ecriture(json!(format!("brique créée dans {}", dossier.display())))
            }
            "brique_ecrire_fichier" => ecriture(self.ecrire_fichier(
                chaine(args, "brique")?,
                chaine(args, "chemin")?,
                chaine(args, "contenu")?,
            )?),
            "brique_verifier" => {
                let rapport = self.verifier(chaine(args, "brique")?)?;
                ecriture(serde_json::to_value(&rapport).expect("un rapport se sérialise"))
            }
            "brique_executer" => {
                let (dossier, manifeste) = self.brique(chaine(args, "brique")?)?;
                let entree = args.get("entree").cloned().unwrap_or_else(|| json!({}));
                lecture(executer_et_publier(
                    &self.journal,
                    &dossier,
                    &manifeste,
                    chaine(args, "fonction")?,
                    &entree,
                )?)
            }
            autre => {
                let (brique, fonction) = autre
                    .split_once(SEPARATEUR)
                    .ok_or_else(|| format!("outil `{autre}` inconnu"))?;
                let (dossier, manifeste) = self.brique(brique)?;
                lecture(executer_et_publier(
                    &self.journal,
                    &dossier,
                    &manifeste,
                    fonction,
                    args,
                )?)
            }
        }
    }

    /// Une écriture doit respecter le gabarit de la brique : seulement ses
    /// fichiers, jamais un fichier imposé, et un manifeste dont les parties
    /// imposées ne changent pas.
    fn respecter_gabarit(
        &self,
        nom_gabarit: &str,
        brique: &str,
        chemin: &str,
        contenu: &str,
    ) -> Result<(), String> {
        let g = al_gabarit::Gabarit::charger(self.gabarits()?, nom_gabarit)?;
        match g.mode(chemin) {
            None => Err(format!(
                "`{chemin}` ne fait pas partie du gabarit `{nom_gabarit}` : fichiers permis {:?}",
                g.fichiers.keys().collect::<Vec<_>>()
            )),
            Some(al_gabarit::Mode::Fixe) => Err(format!(
                "`{chemin}` est imposé par le gabarit `{nom_gabarit}`"
            )),
            Some(al_gabarit::Mode::Manifeste) => {
                let nouveau = Manifest::depuis_texte(contenu)
                    .map_err(|e| format!("brique.toml invalide : {e}"))?;
                let attendu = g
                    .rendre(brique)?
                    .into_iter()
                    .find(|(f, _)| f == MANIFEST_FILE)
                    .map(|(_, c)| c)
                    .expect("le gabarit a un manifeste");
                let ecarts = g.verifier_manifeste(&nouveau, &attendu);
                if ecarts.is_empty() {
                    Ok(())
                } else {
                    Err(ecarts
                        .into_iter()
                        .map(|e| e.message)
                        .collect::<Vec<_>>()
                        .join(" ; "))
                }
            }
            Some(
                al_gabarit::Mode::Libre | al_gabarit::Mode::Structure | al_gabarit::Mode::Contrat,
            ) => Ok(()),
        }
    }

    fn gabarits_lister(&self) -> Result<Value, String> {
        let gabarits = al_gabarit::Gabarit::lister(self.gabarits()?)?;
        Ok(Value::Array(
            gabarits
                .into_iter()
                .map(|g| {
                    let fichiers: serde_json::Map<String, Value> = g
                        .fichiers
                        .iter()
                        .map(|(chemin, mode)| {
                            (chemin.clone(), json!(format!("{mode:?}").to_lowercase()))
                        })
                        .collect();
                    json!({
                        "nom": g.nom,
                        "version": g.version.to_string(),
                        "genre": g.genre.to_string(),
                        "description": g.description,
                        "structure": g.structure,
                        "fichiers": fichiers,
                    })
                })
                .collect(),
        ))
    }

    fn lister(&self) -> Value {
        Value::Array(
            self.briques()
                .into_iter()
                .map(|(nom, dossier, m)| {
                    let wit = m.contrat.as_ref().map(|c| lire_wit(&dossier.join(&c.wit)));
                    json!({
                        "nom": nom,
                        "version": m.brique.version.to_string(),
                        "genre": m.brique.genre.to_string(),
                        "description": m.brique.description,
                        "contrat_wit": wit,
                        "topics": {"publie": m.topics.publie, "ecoute": m.topics.ecoute},
                        "executable": m.execution.is_some(),
                    })
                })
                .collect(),
        )
    }

    fn lire_fichier(&self, brique: &str, chemin: &str) -> Result<Value, String> {
        let (dossier, _) = self.brique(brique)?;
        let cible = confiner(&dossier, chemin)?;
        std::fs::read_to_string(&cible)
            .map(Value::String)
            .map_err(|e| format!("{chemin} : {e}"))
    }

    fn lister_fichiers(&self, brique: &str) -> Result<Value, String> {
        let (dossier, _) = self.brique(brique)?;
        let mut fichiers = Vec::new();
        lister(&dossier, &dossier, &mut fichiers);
        fichiers.sort();
        Ok(json!(fichiers))
    }

    fn journal_lire(&self, args: &Value) -> Result<Value, String> {
        let motif = args
            .get("topic")
            .and_then(Value::as_str)
            .map(Topic::motif)
            .transpose()
            .map_err(|e| e.to_string())?;
        let limite = args.get("limite").and_then(Value::as_u64).unwrap_or(20);
        let evenements = self
            .journal
            .lire(
                motif.as_ref(),
                usize::try_from(limite).unwrap_or(usize::MAX),
            )
            .map_err(|e| e.to_string())?;
        Ok(serde_json::to_value(evenements).expect("des événements se sérialisent"))
    }

    fn ecrire_fichier(&self, brique: &str, chemin: &str, contenu: &str) -> Result<Value, String> {
        let (dossier, manifeste) = self.brique_modifiable(brique)?;
        let cible = confiner(&dossier, chemin)?;
        if Path::new(chemin)
            .file_name()
            .is_some_and(|f| f == MANIFEST_FILE)
            && Path::new(chemin) != Path::new(MANIFEST_FILE)
        {
            return Err("une brique ne crée pas de sous-brique : c'est à l'architecte de prévoir une brique à part".into());
        }
        if let Some(nom_gabarit) = &manifeste.brique.gabarit {
            self.respecter_gabarit(nom_gabarit, &manifeste.brique.nom, chemin, contenu)?;
        }
        if Path::new(chemin) == Path::new(MANIFEST_FILE) {
            let nouveau: Manifest = Manifest::depuis_texte(contenu)
                .map_err(|e| format!("brique.toml invalide : {e}"))?;
            if nouveau.brique.nom != manifeste.brique.nom {
                return Err(format!(
                    "une brique ne change pas de nom (`{}`)",
                    manifeste.brique.nom
                ));
            }
            if nouveau.harnais.is_some() {
                return Err("une brique ne se donne pas de harnais".into());
            }
            if nouveau.droits != manifeste.droits {
                return Err("une brique ne peut pas modifier ses propres droits ; un humain les accorde (Constitution, règle 4)".into());
            }
            if matches!(
                nouveau.brique.genre,
                al_core::Genre::Noyau | al_core::Genre::Agent
            ) {
                return Err("une brique ne peut pas se déclarer noyau ni agent".into());
            }
        }
        std::fs::create_dir_all(cible.parent().expect("un fichier a un dossier parent"))
            .and_then(|()| std::fs::write(&cible, contenu))
            .map_err(|e| format!("{chemin} : {e}"))?;
        publier(
            &self.journal,
            "brique.modifiee",
            brique,
            &json!({"fichier": chemin, "octets": contenu.len()}),
        )?;
        Ok(json!(format!("{chemin} écrit ({} octets)", contenu.len())))
    }
}

fn lire_wit(chemin: &Path) -> Value {
    let mut textes = Vec::new();
    if chemin.is_dir() {
        let mut fichiers: Vec<_> = std::fs::read_dir(chemin)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "wit"))
            .collect();
        fichiers.sort();
        for f in fichiers {
            textes.push(std::fs::read_to_string(f).unwrap_or_default());
        }
    } else {
        textes.push(std::fs::read_to_string(chemin).unwrap_or_default());
    }
    Value::String(textes.join("\n"))
}

/// Dossiers ignorés par la liste des fichiers : produits de construction.
const IGNORES: &[&str] = &["target", ".git"];

fn lister(racine: &Path, dossier: &Path, sortie: &mut Vec<String>) {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return;
    };
    for entree in entrees.filter_map(Result::ok) {
        let chemin = entree.path();
        let nom = entree.file_name();
        if IGNORES.iter().any(|i| nom == *i) || nom == al_verifier::SOUS_BRIQUES {
            continue;
        }
        if chemin.is_dir() {
            lister(racine, &chemin, sortie);
        } else if let Ok(relatif) = chemin.strip_prefix(racine) {
            sortie.push(relatif.display().to_string());
        }
    }
}

/// Un chemin relatif dans la brique : ni absolu, ni `..`, ni dans `target/`,
/// ni à travers un lien symbolique.
fn confiner(dossier: &Path, chemin: &str) -> Result<PathBuf, String> {
    let relatif = Path::new(chemin);
    let sort = || format!("`{chemin}` sort de la brique");
    if chemin.is_empty()
        || relatif.is_absolute()
        || relatif
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(sort());
    }
    if relatif
        .components()
        .next()
        .is_some_and(|c| IGNORES.iter().any(|i| c.as_os_str() == *i))
    {
        return Err(format!("`{chemin}` : dossier réservé"));
    }
    let mut courant = dossier.to_path_buf();
    for composant in relatif.components() {
        courant.push(composant);
        if courant.is_symlink() {
            return Err(format!("`{chemin}` passe par un lien symbolique"));
        }
    }
    Ok(courant)
}

fn outils_fixes() -> Vec<Outil> {
    let brique = json!({"type": "string", "description": "Nom de la brique"});
    let outil = |nom: &str, description: &str, schema: Value| Outil {
        nom: nom.to_owned(),
        description: description.to_owned(),
        schema,
    };
    vec![
        outil(
            "briques_lister",
            "Liste les briques du système : nom, genre, description, contrat WIT, topics. À lire en premier.",
            schema(&json!({}), &[]),
        ),
        outil(
            "brique_lister_fichiers",
            "Liste les fichiers d'une brique (sans target/ ni sous-briques).",
            schema(&json!({"brique": brique}), &["brique"]),
        ),
        outil(
            "brique_lire_fichier",
            "Lit un fichier d'une brique.",
            schema(
                &json!({"brique": brique, "chemin": {"type": "string"}}),
                &["brique", "chemin"],
            ),
        ),
        outil(
            "gabarits_lister",
            "Liste les gabarits : pour chacun, le genre de brique, ses fichiers et leur mode (manifeste, fixe, libre, structure).",
            schema(&json!({}), &[]),
        ),
        outil(
            "brique_creer",
            "Crée une nouvelle brique dans briques/<nom> à partir d'un gabarit : elle est conforme dès sa création. Nom en kebab-case.",
            schema(
                &json!({"nom": {"type": "string"}, "gabarit": {"type": "string"}}),
                &["nom", "gabarit"],
            ),
        ),
        outil(
            "brique_ecrire_fichier",
            "Écrit un fichier dans une brique (pas le noyau). Une brique ne peut pas changer ses propres droits.",
            schema(
                &json!({"brique": brique, "chemin": {"type": "string"}, "contenu": {"type": "string"}}),
                &["brique", "chemin", "contenu"],
            ),
        ),
        outil(
            "brique_verifier",
            "Lance la boucle conformité → propreté → vérification d'une brique (et la construit). Rend le rapport.",
            schema(&json!({"brique": brique}), &["brique"]),
        ),
        outil(
            "brique_executer",
            "Exécute une fonction d'une brique dans son bac à sable. `entree` : {\"paramètre\": valeur}.",
            schema(
                &json!({"brique": brique, "fonction": {"type": "string"}, "entree": {"type": "object"}}),
                &["brique", "fonction"],
            ),
        ),
        outil(
            "journal_lire",
            "Lit les derniers événements du journal. `topic` : motif (`brique.>`).",
            schema(
                &json!({"topic": {"type": "string"}, "limite": {"type": "integer", "minimum": 0}}),
                &[],
            ),
        ),
        outil(
            "besoin_publier",
            "Déclare une capacité qui manque au système (topic besoin.capacite).",
            schema(
                &json!({"description": {"type": "string"}}),
                &["description"],
            ),
        ),
    ]
}
