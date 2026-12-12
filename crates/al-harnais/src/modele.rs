//! Les modèles : une interface commune et un client compatible OpenAI.

use std::collections::BTreeMap;
use std::path::Path;

use al_atelier::Outil;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Systeme,
    Utilisateur,
    Assistant,
    Outil,
}

/// Un appel d'outil demandé par le modèle.
#[derive(Debug, Clone, PartialEq)]
pub struct AppelOutil {
    pub id: String,
    pub nom: String,
    /// Les arguments, ou l'erreur de lecture à renvoyer au modèle.
    pub arguments: Result<Value, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub role: Role,
    pub contenu: String,
    /// Appels d'outils (messages `Assistant`).
    pub appels: Vec<AppelOutil>,
    /// L'appel auquel ce message répond (messages `Outil`).
    pub id_appel: Option<String>,
}

impl Message {
    #[must_use]
    pub fn texte(role: Role, contenu: impl Into<String>) -> Self {
        Self {
            role,
            contenu: contenu.into(),
            appels: vec![],
            id_appel: None,
        }
    }

    #[must_use]
    pub fn resultat_outil(id_appel: &str, contenu: impl Into<String>) -> Self {
        Self {
            role: Role::Outil,
            contenu: contenu.into(),
            appels: vec![],
            id_appel: Some(id_appel.to_owned()),
        }
    }
}

/// La réponse d'un modèle : du texte et/ou des appels d'outils.
#[derive(Debug, Clone, PartialEq)]
pub struct Reponse {
    pub contenu: String,
    pub appels: Vec<AppelOutil>,
}

pub trait Modele {
    fn completer(&mut self, messages: &[Message], outils: &[Outil]) -> Result<Reponse, String>;
}

/// Un profil de `modeles.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profil {
    /// Base de l'API compatible OpenAI (`https://openrouter.ai/api/v1`).
    pub url: String,
    pub modele: String,
    /// Nom de la variable d'environnement qui contient la clé : une référence,
    /// jamais la clé elle-même.
    pub cle: String,
}

/// `modeles.toml` : les profils de modèles, lus par le noyau seul.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profils {
    /// Les agents que le noyau accepte de réveiller. Une brique de genre agent
    /// absente de cette liste n'est jamais utilisée.
    pub agents: Vec<String>,
    pub profils: BTreeMap<String, Profil>,
}

impl Profils {
    pub fn charger(chemin: &Path) -> Result<Self, String> {
        let texte =
            std::fs::read_to_string(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
        toml::from_str(&texte).map_err(|e| format!("{} : {e}", chemin.display()))
    }

    /// Le client du profil `nom`. La clé est lue dans l'environnement du noyau.
    pub fn client(&self, nom: &str) -> Result<OpenAi, String> {
        let profil = self
            .profils
            .get(nom)
            .ok_or_else(|| format!("profil de modèle `{nom}` inconnu"))?;
        let cle = std::env::var(&profil.cle).map_err(|_| {
            format!(
                "profil `{nom}` : variable d'environnement {} absente",
                profil.cle
            )
        })?;
        let client: ureq::Agent = ureq::Agent::config_builder()
            .proxy(ureq::Proxy::try_from_env())
            .timeout_global(Some(DELAI))
            .http_status_as_error(false)
            .build()
            .into();
        Ok(OpenAi {
            url: profil.url.trim_end_matches('/').to_owned(),
            modele: profil.modele.clone(),
            cle,
            client,
        })
    }
}

/// Les profils fournissent le modèle de chaque agent, selon `harnais.modele`.
impl crate::Fabrique for Profils {
    fn modele(&mut self, agent: &crate::Agent) -> Result<Box<dyn Modele>, String> {
        Ok(Box::new(self.client(&agent.harnais().modele)?))
    }
}

/// Client de l'API `chat/completions` (OpenAI, OpenRouter, Mistral, Groq, Ollama…).
pub struct OpenAi {
    url: String,
    modele: String,
    cle: String,
    client: ureq::Agent,
}

/// Délai maximal d'un appel au modèle.
const DELAI: std::time::Duration = std::time::Duration::from_secs(300);

impl std::fmt::Debug for OpenAi {
    /// Jamais la clé dans un journal ou un message d'erreur.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAi")
            .field("url", &self.url)
            .field("modele", &self.modele)
            .field("cle", &"***")
            .finish_non_exhaustive()
    }
}

fn role_openai(role: Role) -> &'static str {
    match role {
        Role::Systeme => "system",
        Role::Utilisateur => "user",
        Role::Assistant => "assistant",
        Role::Outil => "tool",
    }
}

fn message_openai(m: &Message) -> Value {
    let mut v = json!({"role": role_openai(m.role), "content": m.contenu});
    if !m.appels.is_empty() {
        if m.contenu.is_empty() {
            v["content"] = Value::Null;
        }
        v["tool_calls"] = m
            .appels
            .iter()
            .map(|a| {
                let arguments = a.arguments.as_ref().map_or_else(|_| "{}".to_owned(), Value::to_string);
                json!({"id": a.id, "type": "function", "function": {"name": a.nom, "arguments": arguments}})
            })
            .collect();
    }
    if let Some(id) = &m.id_appel {
        v["tool_call_id"] = json!(id);
    }
    v
}

impl Modele for OpenAi {
    fn completer(&mut self, messages: &[Message], outils: &[Outil]) -> Result<Reponse, String> {
        let corps = json!({
            "model": self.modele,
            "messages": messages.iter().map(message_openai).collect::<Vec<_>>(),
            "tools": outils.iter().map(|o| json!({
                "type": "function",
                "function": {"name": o.nom, "description": o.description, "parameters": o.schema},
            })).collect::<Vec<_>>(),
        });
        let mut reponse = self
            .client
            .post(format!("{}/chat/completions", self.url))
            .header("Authorization", &format!("Bearer {}", self.cle))
            .send_json(&corps)
            .map_err(|e| format!("appel du modèle : {e}"))?;
        let statut = reponse.status();
        let texte = reponse
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("réponse du modèle illisible : {e}"))?;
        if !statut.is_success() {
            return Err(format!("le modèle a répondu {statut} : {texte}"));
        }
        let v: Value = serde_json::from_str(&texte)
            .map_err(|e| format!("réponse du modèle illisible : {e}"))?;
        lire_reponse_openai(&v)
    }
}

/// Lit `choices[0].message` d'une réponse `chat/completions`.
pub fn lire_reponse_openai(v: &Value) -> Result<Reponse, String> {
    let message = &v["choices"][0]["message"];
    if message.is_null() {
        return Err(format!("réponse du modèle sans message : {v}"));
    }
    let appels = message["tool_calls"]
        .as_array()
        .map(|appels| {
            appels
                .iter()
                .enumerate()
                .map(|(i, a)| AppelOutil {
                    // Un identifiant manquant est remplacé : les résultats doivent
                    // pouvoir être rattachés à leur appel.
                    id: a["id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map_or_else(|| format!("appel-{i}"), str::to_owned),
                    nom: a["function"]["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    arguments: lire_arguments(&a["function"]["arguments"]),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Reponse {
        contenu: message["content"].as_str().unwrap_or_default().to_owned(),
        appels,
    })
}

/// Les arguments d'un appel : une chaîne JSON (OpenAI), un objet (Ollama), ou
/// rien. Une chaîne illisible devient une erreur renvoyée au modèle.
fn lire_arguments(brut: &Value) -> Result<Value, String> {
    match brut {
        Value::Null => Ok(json!({})),
        Value::String(s) if s.trim().is_empty() => Ok(json!({})),
        Value::String(s) => {
            serde_json::from_str(s).map_err(|e| format!("arguments illisibles ({s}) : {e}"))
        }
        Value::Object(_) => Ok(brut.clone()),
        autre => Err(format!("arguments inattendus : {autre}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_une_reponse_avec_appels() {
        let v = json!({"choices": [{"message": {
            "role": "assistant",
            "content": null,
            "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "briques_lister", "arguments": "{}"}}],
        }}]});
        let r = lire_reponse_openai(&v).unwrap();
        assert_eq!(
            r.appels,
            [AppelOutil {
                id: "c1".into(),
                nom: "briques_lister".into(),
                arguments: Ok(json!({}))
            }]
        );
        assert_eq!(r.contenu, "");
    }

    #[test]
    fn arguments_tolerants_et_erreurs_renvoyees() {
        let v = json!({"choices": [{"message": {"tool_calls": [
            {"id": "c1", "function": {"name": "x", "arguments": "{pas du json"}},
            {"function": {"name": "y", "arguments": ""}},
            {"id": "", "function": {"name": "z", "arguments": {"a": 1}}},
        ]}}]});
        let r = lire_reponse_openai(&v).unwrap();
        assert!(r.appels[0].arguments.is_err());
        assert_eq!(r.appels[1].arguments, Ok(json!({})));
        assert_eq!(r.appels[1].id, "appel-1");
        assert_eq!(r.appels[2].arguments, Ok(json!({"a": 1})));
        assert_eq!(r.appels[2].id, "appel-2");
    }

    #[test]
    fn contenu_nul_avec_des_appels() {
        let m = message_openai(&Message {
            role: Role::Assistant,
            contenu: String::new(),
            appels: vec![AppelOutil {
                id: "c1".into(),
                nom: "x".into(),
                arguments: Ok(json!({})),
            }],
            id_appel: None,
        });
        assert_eq!(m["content"], Value::Null);
        assert_eq!(m["tool_calls"][0]["function"]["arguments"], "{}");
    }

    #[test]
    fn message_outil_au_format_openai() {
        let m = message_openai(&Message::resultat_outil("c1", "ok"));
        assert_eq!(
            m,
            json!({"role": "tool", "content": "ok", "tool_call_id": "c1"})
        );
    }

    #[test]
    fn profils() {
        let p: Profils = toml::from_str(
            "agents = []\n[profils.defaut]\nurl = \"https://x/v1/\"\nmodele = \"m\"\ncle = \"AL_CLE_QUI_N_EXISTE_PAS\"\n",
        )
        .unwrap();
        assert!(
            p.client("defaut")
                .unwrap_err()
                .contains("AL_CLE_QUI_N_EXISTE_PAS")
        );
        assert!(p.client("autre").unwrap_err().contains("inconnu"));
    }
}
