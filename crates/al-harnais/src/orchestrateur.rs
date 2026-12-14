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

/// Les agents autorisés par le noyau (`agents` de `modeles.toml`). Une brique
/// de genre agent qui n'est pas dans la liste n'est jamais réveillée.
fn agents(atelier: &Atelier, autorises: &[String]) -> Result<Vec<Agent>, String> {
    autorises
        .iter()
        .map(|nom| {
            let (dossier, m) = atelier.brique(nom)?;
            if m.brique.genre != Genre::Agent {
                return Err(format!("`{nom}` n'est pas une brique de genre agent"));
            }
            Agent::charger(&dossier, &m)
        })
        .collect()
}

/// Tous les agents qui écoutent `topic` : le comité de relecture.
fn agents_pour<'a>(agents: &'a [Agent], topic: &str) -> Vec<&'a Agent> {
    let publie = Topic::publie(topic).expect("topic du noyau valide");
    agents
        .iter()
        .filter(|a| {
            a.manifeste
                .topics
                .ecoute
                .iter()
                .any(|m| Topic::motif(m).is_ok_and(|m| m.capte(&publie)))
        })
        .collect()
}

/// Le comité relit la brique vérifiée : chaque relecteur rend un verdict au
/// format imposé. Rend `None` si tous acceptent, sinon les relectures, qui
/// reviennent au codeur.
fn relire(
    atelier: &Atelier,
    fabrique: &mut dyn Fabrique,
    comite: &[&Agent],
    tache: &Value,
    resultat: &Value,
) -> Result<Option<Value>, String> {
    if comite.is_empty() {
        return Ok(None);
    }
    let journal = atelier.journal();
    let brique = champ(tache, "brique")?;
    publier(
        journal,
        "brique.a_relire",
        "orchestrateur",
        &json!({"brique": brique, "tache": tache}),
    )?;
    let mut refus = Vec::new();
    for relecteur in comite {
        let mission = json!({"tache": tache, "brique": brique, "travail_du_codeur": resultat});
        let mut modele = fabrique.modele(relecteur)?;
        let verdict = match agent::executer(atelier, relecteur, modele.as_mut(), &mission) {
            Ok(v) => v,
            // Un relecteur qui ne rend rien n'accepte pas.
            Err(e) => json!({"verdict": "refuse", "resume": e, "problemes": []}),
        };
        publier(
            journal,
            "relecture.rendue",
            &relecteur.nom,
            &json!({"brique": brique, "verdict": verdict}),
        )?;
        if verdict["verdict"] != "accepte" {
            refus.push(json!({"relecteur": relecteur.nom, "verdict": verdict}));
        }
    }
    Ok((!refus.is_empty()).then(|| json!({"relectures_refusees": refus})))
}

/// L'agent qui écoute `topic`. Deux agents sur le même topic sont une erreur :
/// on ne choisit pas au hasard qui travaille.
fn agent_pour<'a>(agents: &'a [Agent], topic: &str) -> Result<&'a Agent, String> {
    let publie = Topic::publie(topic).expect("topic du noyau valide");
    let mut ecoutent = agents.iter().filter(|a| {
        a.manifeste
            .topics
            .ecoute
            .iter()
            .any(|m| Topic::motif(m).is_ok_and(|m| m.capte(&publie)))
    });
    match (ecoutent.next(), ecoutent.next()) {
        (Some(agent), None) => Ok(agent),
        (None, _) => Err(format!("aucun agent n'écoute `{topic}`")),
        (Some(a), Some(b)) => Err(format!(
            "`{}` et `{}` écoutent tous deux `{topic}`",
            a.nom, b.nom
        )),
    }
}

fn champ<'a>(tache: &'a Value, nom: &str) -> Result<&'a str, String> {
    tache[nom]
        .as_str()
        .ok_or_else(|| format!("tâche sans champ `{nom}` : {tache}"))
}

/// Prépare la brique d'une tâche. Une tâche ne vise jamais le noyau ni un agent
/// (leur vérification passerait sans travail, et ils ne se modifient que par une
/// PR humaine). La brique naît de son gabarit, créée par le noyau : le codeur ne
/// choisit jamais la forme, il remplit l'intérieur. Rend la raison d'un refus.
fn preparer_brique(atelier: &Atelier, tache: &Value) -> Result<Option<String>, String> {
    let brique = champ(tache, "brique")?;
    let gabarit = champ(tache, "gabarit")?;
    Ok(match atelier.brique(brique) {
        Ok((_, m)) => atelier.brique_modifiable(brique).err().or_else(|| {
            (m.brique.gabarit.as_deref() != Some(gabarit)).then(|| {
                format!(
                    "la brique `{brique}` suit le gabarit {:?}, pas `{gabarit}`",
                    m.brique.gabarit
                )
            })
        }),
        Err(_) => atelier
            .appeler("brique_creer", &json!({"nom": brique, "gabarit": gabarit}))
            .err(),
    })
}

/// Réalise `intention` : l'architecte produit un plan, le développeur réalise
/// chaque tâche, le noyau vérifie chaque brique touchée. Rend le bilan.
pub fn demander(
    atelier: &Atelier,
    fabrique: &mut dyn Fabrique,
    agents_autorises: &[String],
    intention: &str,
) -> Result<Value, String> {
    let journal = atelier.journal();
    let agents = agents(atelier, agents_autorises)?;
    // Les deux rôles sont résolus avant tout travail.
    let architecte = agent_pour(&agents, "intention.recue")?;
    let developpeur = agent_pour(&agents, "tache.assignee")?;
    let comite = agents_pour(&agents, "brique.a_relire");
    publier(
        journal,
        "intention.recue",
        "orchestrateur",
        &json!({"intention": intention}),
    )?;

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

    let mut bilan = Vec::new();
    for tache in &taches {
        let id = champ(tache, "id")?;
        let brique = champ(tache, "brique")?;
        publier(journal, "tache.assignee", "orchestrateur", tache)?;
        let mut retour = Value::Null;
        let mut reussie = false;
        let mut essais = 0;
        let interdite = preparer_brique(atelier, tache)?;
        if let Some(raison) = interdite {
            retour = json!({"erreur": raison});
            essais = ESSAIS;
        }
        while essais < ESSAIS && !reussie {
            essais += 1;
            let mission = json!({"tache": tache, "plan": plan, "retour_de_verification": retour});
            let mut modele = fabrique.modele(developpeur)?;
            retour = match agent::executer(atelier, developpeur, modele.as_mut(), &mission) {
                Err(e) => json!({"erreur": e}),
                Ok(resultat) if resultat["brique"] != brique => {
                    json!({"erreur": format!("le résultat porte sur `{}`, la tâche sur `{brique}`", resultat["brique"])})
                }
                // Le noyau ne croit pas l'agent sur parole : il vérifie.
                Ok(resultat) => match atelier.verifier(brique) {
                    Err(e) => json!({"erreur": e}),
                    // Vérifiée : au tour du comité de relecture.
                    Ok(rapport) if rapport.reussi() => {
                        if let Some(refus) = relire(atelier, fabrique, &comite, tache, &resultat)? {
                            refus
                        } else {
                            reussie = true;
                            publier(
                                journal,
                                "tache.terminee",
                                "orchestrateur",
                                &json!({"id": id, "resultat": resultat, "essais": essais}),
                            )?;
                            Value::Null
                        }
                    }
                    Ok(rapport) => serde_json::to_value(&rapport).expect("un rapport se sérialise"),
                },
            };
            if !reussie {
                publier(
                    journal,
                    "tache.reprise",
                    "orchestrateur",
                    &json!({"id": id, "essai": essais, "retour": retour}),
                )?;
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
