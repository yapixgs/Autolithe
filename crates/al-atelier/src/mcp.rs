//! Le serveur MCP (Model Context Protocol) de l'atelier, sur stdio.
//!
//! JSON-RPC 2.0, un message par ligne. Méthodes : `initialize`, `ping`,
//! `tools/list`, `tools/call`. Quand un outil a pu changer la liste des outils
//! (brique créée, modifiée, reconstruite), le serveur envoie
//! `notifications/tools/list_changed`.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::Atelier;

/// Versions du protocole acceptées ; la première est celle proposée par défaut.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Sert l'atelier jusqu'à la fin de `entree`.
pub fn servir(
    atelier: &Atelier,
    entree: impl BufRead,
    mut sortie: impl Write,
) -> std::io::Result<()> {
    for ligne in entree.lines() {
        let ligne = ligne?;
        if ligne.trim().is_empty() {
            continue;
        }
        let (reponse, notification) = match serde_json::from_str::<Value>(&ligne) {
            Ok(message) => traiter(atelier, &message),
            Err(e) => (
                Some(erreur(
                    &Value::Null,
                    -32700,
                    &format!("JSON invalide : {e}"),
                )),
                false,
            ),
        };
        if let Some(reponse) = reponse {
            writeln!(sortie, "{reponse}")?;
        }
        if notification {
            writeln!(
                sortie,
                "{}",
                json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"})
            )?;
        }
        sortie.flush()?;
    }
    Ok(())
}

fn erreur(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn resultat(id: &Value, valeur: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": valeur})
}

/// Rend la réponse (aucune pour une notification) et s'il faut annoncer un
/// changement de la liste des outils.
fn traiter(atelier: &Atelier, message: &Value) -> (Option<Value>, bool) {
    let methode = message
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(id) = message.get("id") else {
        // Notification (`notifications/initialized`…) : pas de réponse.
        return (None, false);
    };
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    match methode {
        "initialize" => {
            let demandee = params.get("protocolVersion").and_then(Value::as_str);
            let version = demandee
                .filter(|v| VERSIONS.contains(v))
                .unwrap_or(VERSIONS[0]);
            let reponse = json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": true}},
                "serverInfo": {"name": "autolithe", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Autolithe : tout est une brique. Lis `briques_lister`, crée ou modifie une brique, \
                                 puis `brique_verifier` jusqu'à ce que la boucle conformité → propreté → vérification réussisse. \
                                 Les fonctions des briques construites sont des outils `<brique>__<fonction>`.",
            });
            (Some(resultat(id, &reponse)), false)
        }
        "ping" => (Some(resultat(id, &json!({}))), false),
        "tools/list" => {
            let outils: Vec<Value> = atelier
                .outils()
                .into_iter()
                .map(|o| json!({"name": o.nom, "description": o.description, "inputSchema": o.schema}))
                .collect();
            (Some(resultat(id, &json!({"tools": outils}))), false)
        }
        "tools/call" => {
            let Some(nom) = params.get("name").and_then(Value::as_str) else {
                return (Some(erreur(id, -32602, "params.name manquant")), false);
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match atelier.appeler(nom, &args) {
                Ok(r) => {
                    let texte = match &r.valeur {
                        Value::String(s) => s.clone(),
                        autre => serde_json::to_string_pretty(autre).expect("JSON sérialisable"),
                    };
                    let contenu =
                        json!({"content": [{"type": "text", "text": texte}], "isError": false});
                    (Some(resultat(id, &contenu)), r.modifie)
                }
                Err(e) => {
                    let contenu =
                        json!({"content": [{"type": "text", "text": e}], "isError": true});
                    (Some(resultat(id, &contenu)), false)
                }
            }
        }
        autre => (
            Some(erreur(id, -32601, &format!("méthode `{autre}` inconnue"))),
            false,
        ),
    }
}
