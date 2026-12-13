//! Un agent : un modèle dans son harnais.

use std::path::{Path, PathBuf};

use al_atelier::{Atelier, Outil, publier};
use al_core::{Harnais, Manifest};
use serde_json::{Value, json};

use crate::modele::{Message, Modele, Role};

/// Nom de l'outil par lequel l'agent rend son résultat.
pub const RENDRE: &str = "rendre";

/// Règles ajoutées aux consignes de tout agent.
const REGLES: &str = "\n\n## Règles du harnais\n\
- Tu travailles uniquement avec les outils fournis.\n\
- Tu termines en appelant l'outil `rendre` avec un résultat conforme à son schéma ; \
tant que tu ne l'appelles pas, ton travail n'est pas pris en compte.\n\
- Si un outil répond par une erreur, lis-la et corrige ta démarche.\n";

/// Un agent chargé : son manifeste, ses consignes et son schéma de sortie.
#[derive(Debug, Clone)]
pub struct Agent {
    pub nom: String,
    pub dossier: PathBuf,
    pub manifeste: Manifest,
    pub consignes: String,
    pub sortie: Value,
}

impl Agent {
    /// Charge l'agent d'une brique de genre `agent`.
    pub fn charger(dossier: &Path, manifeste: &Manifest) -> Result<Self, String> {
        let harnais = manifeste
            .harnais
            .as_ref()
            .ok_or_else(|| format!("la brique `{}` n'a pas de [harnais]", manifeste.brique.nom))?;
        if let Some(motif) = harnais
            .outils
            .iter()
            .find(|m| !al_verifier::motif_outil_valide(m))
        {
            return Err(format!(
                "agent `{}` : motif d'outil `{motif}` invalide",
                manifeste.brique.nom
            ));
        }
        let lire = |f: &Path| {
            std::fs::read_to_string(dossier.join(f)).map_err(|e| format!("{} : {e}", f.display()))
        };
        let sortie: Value = serde_json::from_str(&lire(&harnais.sortie)?)
            .map_err(|e| format!("schéma de sortie : {e}"))?;
        jsonschema::meta::validate(&sortie).map_err(|e| format!("schéma de sortie : {e}"))?;
        Ok(Self {
            nom: manifeste.brique.nom.clone(),
            dossier: dossier.to_path_buf(),
            manifeste: manifeste.clone(),
            consignes: lire(&harnais.consignes)?,
            sortie,
        })
    }

    #[must_use]
    pub fn harnais(&self) -> &Harnais {
        self.manifeste
            .harnais
            .as_ref()
            .expect("vérifié au chargement")
    }

    /// L'outil `nom` est-il dans la liste blanche du harnais ?
    #[must_use]
    pub fn autorise(&self, nom: &str) -> bool {
        self.harnais()
            .outils
            .iter()
            .any(|motif| match motif.strip_suffix('*') {
                Some("*__") => nom.contains("__"),
                Some(prefixe) => nom.starts_with(prefixe),
                None => motif == nom,
            })
    }

    /// Les outils donnés au modèle : ceux de l'atelier autorisés, plus `rendre`.
    fn outils(&self, atelier: &Atelier) -> Vec<Outil> {
        let mut outils: Vec<Outil> = atelier
            .outils()
            .into_iter()
            .filter(|o| self.autorise(&o.nom))
            .collect();
        // `$schema` décrit le document, pas une valeur : certains fournisseurs le
        // refusent dans les paramètres d'un outil.
        let mut sortie = self.sortie.clone();
        if let Some(objet) = sortie.as_object_mut() {
            objet.remove("$schema");
        }
        outils.push(Outil {
            nom: RENDRE.to_owned(),
            description: "Rend le résultat final de ta mission. Il doit respecter le schéma."
                .to_owned(),
            schema: json!({
                "type": "object",
                "properties": {"resultat": sortie},
                "required": ["resultat"],
                "additionalProperties": false,
            }),
        });
        outils
    }
}

/// Fait travailler `agent` sur `mission` jusqu'à ce qu'il rende un résultat
/// conforme, ou qu'il épuise ses tours.
pub fn executer(
    atelier: &Atelier,
    agent: &Agent,
    modele: &mut dyn Modele,
    mission: &Value,
) -> Result<Value, String> {
    let journal = atelier.journal();
    let tours_max = agent.harnais().tours_max;
    let validateur =
        jsonschema::validator_for(&agent.sortie).map_err(|e| format!("schéma de sortie : {e}"))?;
    let outils = agent.outils(atelier);
    let mut messages = vec![
        Message::texte(Role::Systeme, format!("{}{REGLES}", agent.consignes)),
        Message::texte(
            Role::Utilisateur,
            format!(
                "Mission :\n{}",
                serde_json::to_string_pretty(mission).expect("JSON")
            ),
        ),
    ];
    publier(
        journal,
        "agent.demarre",
        &agent.nom,
        &json!({"mission": mission}),
    )?;

    for tour in 1..=tours_max {
        let reponse = modele.completer(&messages, &outils)?;
        let appels = reponse.appels.clone();
        messages.push(Message {
            role: Role::Assistant,
            contenu: reponse.contenu,
            appels: reponse.appels,
            id_appel: None,
        });
        if appels.is_empty() {
            messages.push(Message::texte(
                Role::Utilisateur,
                "Utilise les outils, et termine en appelant `rendre`.",
            ));
            continue;
        }
        for appel in appels {
            let arguments = match &appel.arguments {
                Ok(a) => a.clone(),
                Err(e) => {
                    messages.push(Message::resultat_outil(&appel.id, format!("ERREUR : {e}")));
                    continue;
                }
            };
            let retour = if appel.nom == RENDRE {
                let resultat = arguments.get("resultat").cloned().unwrap_or(Value::Null);
                let erreurs: Vec<String> = validateur
                    .iter_errors(&resultat)
                    .map(|e| format!("{e} (à {})", e.instance_path()))
                    .collect();
                if erreurs.is_empty() {
                    publier(
                        journal,
                        "agent.termine",
                        &agent.nom,
                        &json!({"tours": tour, "resultat": resultat}),
                    )?;
                    return Ok(resultat);
                }
                format!(
                    "ERREUR : résultat non conforme au schéma : {}",
                    erreurs.join(" ; ")
                )
            } else if !agent.autorise(&appel.nom) {
                format!("ERREUR : outil `{}` non autorisé pour cet agent", appel.nom)
            } else {
                publier(
                    journal,
                    "agent.action",
                    &agent.nom,
                    &json!({"outil": appel.nom, "arguments": arguments}),
                )?;
                match atelier.appeler(&appel.nom, &arguments) {
                    Ok(r) => match r.valeur {
                        Value::String(s) => s,
                        autre => serde_json::to_string_pretty(&autre).expect("JSON"),
                    },
                    Err(e) => format!("ERREUR : {e}"),
                }
            };
            messages.push(Message::resultat_outil(&appel.id, retour));
        }
    }
    publier(
        journal,
        "agent.abandon",
        &agent.nom,
        &json!({"tours": tours_max}),
    )?;
    Err(format!(
        "l'agent `{}` n'a pas rendu de résultat en {tours_max} tours",
        agent.nom
    ))
}
