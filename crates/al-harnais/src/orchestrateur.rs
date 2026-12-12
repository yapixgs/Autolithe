//! L'orchestrateur : une intention devient un plan, puis des tâches, chacune
//! confiée à l'agent qui écoute son topic et vérifiée par le noyau.

use al_atelier::{Atelier, publier};
use al_core::{Genre, Topic};
use serde_json::{Value, json};

use crate::agent::{self, Agent};
use crate::modele::Modele;

/// Nombre d'essais d'une tâche avant de l'abandonner.
pub const ESSAIS: usize = 3;

/// Fournit le modèle de chaque agent (selon son profil `harnais.modele`).
pub trait Fabrique {
    fn modele(&mut self, agent: &Agent) -> Result<Box<dyn Modele>, String>;
}

/// Les agents de la racine.
fn agents(atelier: &Atelier) -> Result<Vec<Agent>, String> {
    atelier
        .briques()
        .into_iter()
        .filter(|(_, _, m)| m.brique.genre == Genre::Agent)
        .map(|(_, dossier, m)| Agent::charger(&dossier, &m))
        .collect()
}

/// Le premier agent qui écoute `topic`.
fn agent_pour<'a>(agents: &'a [Agent], topic: &str) -> Result<&'a Agent, String> {
    let publie = Topic::publie(topic).expect("topic du noyau valide");
    agents
        .iter()
        .find(|a| {
            a.manifeste
                .topics
                .ecoute
                .iter()
                .any(|m| Topic::motif(m).is_ok_and(|m| m.capte(&publie)))
        })
        .ok_or_else(|| format!("aucun agent n'écoute `{topic}`"))
}

fn champ<'a>(tache: &'a Value, nom: &str) -> Result<&'a str, String> {
    tache[nom]
        .as_str()
        .ok_or_else(|| format!("tâche sans champ `{nom}` : {tache}"))
}

/// Réalise `intention` : l'architecte produit un plan, le développeur réalise
/// chaque tâche, le noyau vérifie chaque brique touchée. Rend le bilan.
pub fn demander(
    atelier: &Atelier,
    fabrique: &mut dyn Fabrique,
    intention: &str,
) -> Result<Value, String> {
    let journal = atelier.journal();
    let agents = agents(atelier)?;
    publier(
        journal,
        "intention.recue",
        "orchestrateur",
        &json!({"intention": intention}),
    )?;

    let architecte = agent_pour(&agents, "intention.recue")?;
    let plan = agent::executer(
        atelier,
        architecte,
        fabrique.modele(architecte)?.as_mut(),
        &json!({"intention": intention}),
    )?;
    let taches = plan["taches"]
        .as_array()
        .ok_or_else(|| format!("plan sans `taches` : {plan}"))?
        .clone();
    publier(journal, "plan.produit", &architecte.nom, &plan)?;

    let developpeur = agent_pour(&agents, "tache.assignee")?;
    let mut bilan = Vec::new();
    for tache in &taches {
        let id = champ(tache, "id")?;
        let brique = champ(tache, "brique")?;
        publier(journal, "tache.assignee", "orchestrateur", tache)?;
        let mut retour = Value::Null;
        let mut reussie = false;
        let mut essais = 0;
        while essais < ESSAIS && !reussie {
            essais += 1;
            let mission = json!({"tache": tache, "plan": plan, "retour_de_verification": retour});
            match agent::executer(
                atelier,
                developpeur,
                fabrique.modele(developpeur)?.as_mut(),
                &mission,
            ) {
                Err(e) => retour = json!({"erreur": e}),
                Ok(resultat) => {
                    // Le noyau ne croit pas l'agent sur parole : il vérifie.
                    let rapport = atelier.verifier(brique)?;
                    reussie = rapport.reussi();
                    if reussie {
                        publier(
                            journal,
                            "tache.terminee",
                            "orchestrateur",
                            &json!({"id": id, "resultat": resultat, "essais": essais}),
                        )?;
                    } else {
                        retour = serde_json::to_value(&rapport).expect("un rapport se sérialise");
                        publier(
                            journal,
                            "tache.reprise",
                            "orchestrateur",
                            &json!({"id": id, "essai": essais}),
                        )?;
                    }
                }
            }
        }
        bilan.push(json!({"id": id, "brique": brique, "reussie": reussie, "essais": essais}));
        if !reussie {
            publier(
                journal,
                "tache.echouee",
                "orchestrateur",
                &json!({"id": id, "dernier_retour": retour}),
            )?;
            let resultat = json!({"intention": intention, "reussie": false, "taches": bilan});
            publier(journal, "intention.echouee", "orchestrateur", &resultat)?;
            return Ok(resultat);
        }
    }
    let resultat = json!({"intention": intention, "reussie": true, "taches": bilan});
    publier(journal, "intention.realisee", "orchestrateur", &resultat)?;
    Ok(resultat)
}
