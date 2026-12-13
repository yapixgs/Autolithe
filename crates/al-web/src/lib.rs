//! Le pupitre : l'interface web d'Autolithe.
//!
//! Le pupitre est un **client de l'atelier**, exactement comme une IA : il lit
//! le système, vérifie et exécute des briques avec les mêmes outils, et ce qu'il
//! fait est publié dans le même journal. Il ajoute la vue d'ensemble : le graphe
//! des briques, de leurs tuyaux (contrats) et de leurs topics.
//!
//! Il écoute sur 127.0.0.1 par défaut : on y accède par un tunnel SSH.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use al_atelier::Atelier;
use al_core::{Genre, Topic};
use al_store::Journal;
use axum::extract::{Path as Chemin, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

/// Ce dont le pupitre a besoin pour ouvrir un atelier à chaque requête.
#[derive(Debug, Clone)]
pub struct Config {
    pub racine: PathBuf,
    pub journal: PathBuf,
    pub isolation: al_verifier::Isolation,
    /// `modeles.toml` : sans lui, les intentions sont refusées.
    pub modeles: Option<PathBuf>,
}

impl Config {
    fn atelier(&self) -> Result<Atelier, Erreur> {
        let journal = Journal::ouvrir(&self.journal).map_err(|e| Erreur::interne(e.to_string()))?;
        Ok(Atelier::new(
            self.racine.clone(),
            journal,
            self.isolation.clone(),
        ))
    }
}

/// Une erreur d'API : un statut et un message, rendus en JSON.
#[derive(Debug)]
pub struct Erreur(StatusCode, String);

impl Erreur {
    fn interne(m: String) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, m)
    }
    fn requete(m: String) -> Self {
        Self(StatusCode::BAD_REQUEST, m)
    }
}

impl IntoResponse for Erreur {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"erreur": self.1}))).into_response()
    }
}

type Resultat = Result<Json<Value>, Erreur>;

/// Lance `travail` (qui touche au disque et peut construire des briques) hors
/// de la boucle asynchrone.
async fn bloquant<F>(config: Arc<Config>, travail: F) -> Resultat
where
    F: FnOnce(&Atelier) -> Result<Value, Erreur> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let atelier = config.atelier()?;
        travail(&atelier).map(Json)
    })
    .await
    .map_err(|e| Erreur::interne(format!("tâche interrompue : {e}")))?
}

fn outil(atelier: &Atelier, nom: &str, args: &Value) -> Result<Value, Erreur> {
    atelier
        .appeler(nom, args)
        .map(|r| r.valeur)
        .map_err(Erreur::requete)
}

/// Le routeur du pupitre.
pub fn routeur(config: Config) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async {
                statique(
                    "text/html; charset=utf-8",
                    include_str!("../statique/index.html"),
                )
            }),
        )
        .route(
            "/pupitre.js",
            get(|| async {
                statique(
                    "text/javascript; charset=utf-8",
                    include_str!("../statique/pupitre.js"),
                )
            }),
        )
        .route(
            "/pupitre.css",
            get(|| async {
                statique(
                    "text/css; charset=utf-8",
                    include_str!("../statique/pupitre.css"),
                )
            }),
        )
        .route("/api/systeme", get(systeme))
        .route("/api/briques/{nom}", get(brique))
        .route("/api/briques/{nom}/fichier", get(fichier))
        .route("/api/briques/{nom}/verifier", post(verifier))
        .route("/api/briques/{nom}/executer", post(executer))
        .route("/api/journal", get(journal))
        .route("/api/intentions", post(intention))
        .route("/b/{nom}", any(servir_brique))
        .route("/b/{nom}/", any(servir_brique))
        .route("/b/{nom}/{*reste}", any(servir_brique))
        .with_state(Arc::new(config))
}

fn statique(type_mime: &'static str, contenu: &'static str) -> Response {
    ([(header::CONTENT_TYPE, type_mime)], contenu).into_response()
}

/// Sert le pupitre sur `adresse` jusqu'à l'arrêt du processus.
pub async fn servir(config: Config, adresse: SocketAddr) -> std::io::Result<()> {
    let ecoute = tokio::net::TcpListener::bind(adresse).await?;
    axum::serve(ecoute, routeur(config)).await
}

/// Le système vu d'en haut : les briques (niveau 0/1) et leurs liens.
async fn systeme(State(config): State<Arc<Config>>) -> Resultat {
    bloquant(config, |atelier| Ok(vue_systeme(atelier))).await
}

/// Les briques et deux sortes de liens : `contient` (la brique racine contient
/// ses sous-briques, la norme est fractale) et `topic` (une brique publie un
/// topic qu'une autre écoute).
#[must_use]
pub fn vue_systeme(atelier: &Atelier) -> Value {
    let briques = atelier.briques();
    let racine = briques.first().map(|(n, _, _)| n.clone());
    let mut liens = Vec::new();
    for (nom, _, m) in &briques {
        if Some(nom) != racine.as_ref() {
            liens.push(json!({"de": racine, "vers": nom, "sorte": "contient"}));
        }
        for publie in &m.topics.publie {
            let Ok(topic) = Topic::publie(publie) else {
                continue;
            };
            for (autre, _, m2) in &briques {
                if m2
                    .topics
                    .ecoute
                    .iter()
                    .any(|e| Topic::motif(e).is_ok_and(|e| e.capte(&topic)))
                {
                    liens
                        .push(json!({"de": nom, "vers": autre, "sorte": "topic", "topic": publie}));
                }
            }
        }
    }
    let vue: Vec<Value> = briques
        .iter()
        .map(|(nom, _, m)| {
            json!({
                "nom": nom,
                "version": m.brique.version.to_string(),
                "genre": m.brique.genre.to_string(),
                "description": m.brique.description,
                "racine": Some(nom) == racine.as_ref(),
                // Niveau 0 : le noyau et ce qu'il embarque (ses agents) ; le reste est au moins niveau 1.
                "niveau": u8::from(!matches!(m.brique.genre, Genre::Noyau | Genre::Agent)),
                "executable": m.execution.is_some(),
                "role": m.harnais.as_ref().map(|h| h.role.clone()),
                "topics": {"publie": m.topics.publie, "ecoute": m.topics.ecoute},
                "droits": {"fichiers": m.droits.fichiers, "reseau": m.droits.reseau, "secrets": m.droits.secrets},
            })
        })
        .collect();
    json!({"briques": vue, "liens": liens})
}

/// Une brique en détail (niveau 2) : manifeste, contrat, fichiers, fonctions.
async fn brique(State(config): State<Arc<Config>>, Chemin(nom): Chemin<String>) -> Resultat {
    bloquant(config, move |atelier| {
        let (_, m) = atelier.brique(&nom).map_err(|e| Erreur(StatusCode::NOT_FOUND, e))?;
        let fichiers = outil(atelier, "brique_lister_fichiers", &json!({"brique": nom}))?;
        let contrat = match &m.contrat {
            Some(c) if m.brique.genre != Genre::Agent => {
                let wit = c.wit.join("monde.wit");
                let chemin = if fichiers.as_array().is_some_and(|f| f.iter().any(|x| x == &json!(wit.display().to_string()))) {
                    wit
                } else {
                    c.wit.clone()
                };
                outil(atelier, "brique_lire_fichier", &json!({"brique": nom, "chemin": chemin}))
                    .unwrap_or(Value::Null)
            }
            _ => Value::Null,
        };
        let prefixe = format!("{nom}__");
        let fonctions: Vec<Value> = atelier
            .outils()
            .into_iter()
            .filter(|o| o.nom.starts_with(&prefixe))
            .map(|o| json!({"nom": &o.nom[prefixe.len()..], "description": o.description, "entree": o.schema}))
            .collect();
        Ok(json!({
            "manifeste": serde_json::to_value(&m).expect("un manifeste se sérialise"),
            "contrat": contrat,
            "fichiers": fichiers,
            "fonctions": fonctions,
        }))
    })
    .await
}

#[derive(Deserialize)]
struct ParamFichier {
    chemin: String,
}

async fn fichier(
    State(config): State<Arc<Config>>,
    Chemin(nom): Chemin<String>,
    Query(p): Query<ParamFichier>,
) -> Resultat {
    bloquant(config, move |atelier| {
        outil(
            atelier,
            "brique_lire_fichier",
            &json!({"brique": nom, "chemin": p.chemin}),
        )
    })
    .await
}

async fn verifier(State(config): State<Arc<Config>>, Chemin(nom): Chemin<String>) -> Resultat {
    bloquant(config, move |atelier| {
        outil(atelier, "brique_verifier", &json!({"brique": nom}))
    })
    .await
}

#[derive(Deserialize)]
struct ParamExecuter {
    fonction: String,
    entree: Value,
}

async fn executer(
    State(config): State<Arc<Config>>,
    Chemin(nom): Chemin<String>,
    Json(p): Json<ParamExecuter>,
) -> Resultat {
    bloquant(config, move |atelier| {
        outil(
            atelier,
            "brique_executer",
            &json!({"brique": nom, "fonction": p.fonction, "entree": p.entree}),
        )
    })
    .await
}

#[derive(Deserialize)]
struct ParamJournal {
    /// Les événements d'identifiant supérieur (suivi en direct).
    apres: Option<i64>,
    limite: Option<usize>,
}

/// Plafond d'événements par requête.
const LIMITE_JOURNAL: usize = 200;

async fn journal(State(config): State<Arc<Config>>, Query(p): Query<ParamJournal>) -> Resultat {
    bloquant(config, move |atelier| {
        let limite = p.limite.unwrap_or(50).min(LIMITE_JOURNAL);
        let evenements = match p.apres {
            Some(apres) => atelier.journal().depuis(apres, limite),
            None => atelier.journal().lire(None, limite),
        }
        .map_err(|e| Erreur::interne(e.to_string()))?;
        Ok(serde_json::to_value(evenements).expect("des événements se sérialisent"))
    })
    .await
}

#[derive(Deserialize)]
struct ParamIntention {
    intention: String,
}

/// Dépose une intention : les agents travaillent en arrière-plan, on suit leur
/// travail dans le journal.
async fn intention(State(config): State<Arc<Config>>, Json(p): Json<ParamIntention>) -> Resultat {
    let texte = p.intention.trim().to_owned();
    if texte.is_empty() {
        return Err(Erreur::requete("intention vide".into()));
    }
    let chemin = config.modeles.clone().ok_or_else(|| {
        Erreur(
            StatusCode::SERVICE_UNAVAILABLE,
            "aucun modèle configuré (modeles.toml)".into(),
        )
    })?;
    let profils = al_harnais::Profils::charger(&chemin)
        .map_err(|e| Erreur(StatusCode::SERVICE_UNAVAILABLE, e))?;
    // Refuser tout de suite si un modèle n'est pas utilisable (clé absente…),
    // plutôt que d'accepter une intention qui échouera aussitôt.
    for nom in profils.profils.keys() {
        profils
            .client(nom)
            .map_err(|e| Erreur(StatusCode::SERVICE_UNAVAILABLE, e))?;
    }
    let config = Arc::clone(&config);
    std::thread::spawn(move || {
        let atelier = match config.atelier() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("pupitre : intention « {texte} » abandonnée : {}", e.1);
                return;
            }
        };
        let agents = profils.agents.clone();
        let mut fabrique = profils;
        // Le résultat (réussite ou échec) est publié dans le journal par l'orchestrateur.
        if let Err(e) = al_harnais::demander(&atelier, &mut fabrique, &agents, &texte) {
            let _ = al_atelier::publier(
                atelier.journal(),
                "intention.echouee",
                "pupitre",
                &json!({"intention": texte, "erreur": e}),
            );
        }
    });
    Ok(Json(json!({"acceptee": true})))
}

/// Les briques web compilées, par composant : recompilées quand le fichier change.
type CacheWeb = HashMap<PathBuf, (SystemTime, Arc<al_runtime::web::BriqueWeb>)>;
static BRIQUES_WEB: LazyLock<Mutex<CacheWeb>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// La brique web `nom`, compilée (depuis le cache si son composant n'a pas changé).
fn brique_web(config: &Config, nom: &str) -> Result<Arc<al_runtime::web::BriqueWeb>, Erreur> {
    let atelier = config.atelier()?;
    let (dossier, manifeste) = atelier
        .brique(nom)
        .map_err(|e| Erreur(StatusCode::NOT_FOUND, e))?;
    if manifeste.brique.genre != Genre::Web {
        return Err(Erreur(
            StatusCode::NOT_FOUND,
            format!("`{nom}` n'est pas une brique web"),
        ));
    }
    let execution = manifeste.execution.as_ref().ok_or_else(|| {
        Erreur(
            StatusCode::NOT_FOUND,
            format!("`{nom}` n'est pas construite"),
        )
    })?;
    let composant = dossier.join(&execution.composant);
    let date = std::fs::metadata(&composant)
        .and_then(|m| m.modified())
        .map_err(|_| {
            Erreur(
                StatusCode::SERVICE_UNAVAILABLE,
                format!("`{nom}` n'est pas encore construite (Vérifier)"),
            )
        })?;
    let mut cache = BRIQUES_WEB.lock().expect("cache non empoisonné");
    if let Some((d, b)) = cache.get(&composant)
        && *d == date
    {
        return Ok(Arc::clone(b));
    }
    let brique = Arc::new(
        al_runtime::web::BriqueWeb::charger(&dossier, &manifeste)
            .map_err(|e| Erreur(StatusCode::BAD_GATEWAY, e.to_string()))?,
    );
    cache.insert(composant, (date, Arc::clone(&brique)));
    Ok(brique)
}

/// `/b/<brique>/<chemin>` : la requête est confiée à la brique web, dans son
/// bac à sable ; elle voit le chemin à partir de `/`.
async fn servir_brique(
    State(config): State<Arc<Config>>,
    Chemin(parametres): Chemin<HashMap<String, String>>,
    requete: axum::extract::Request,
) -> Result<Response, Erreur> {
    let nom = parametres.get("nom").cloned().unwrap_or_default();
    let reste = parametres.get("reste").cloned().unwrap_or_default();
    let config_bloquante = Arc::clone(&config);
    let nom_bloquant = nom.clone();
    let brique = tokio::task::spawn_blocking(move || brique_web(&config_bloquante, &nom_bloquant))
        .await
        .map_err(|e| Erreur::interne(e.to_string()))??;

    let (parties, corps) = requete.into_parts();
    let corps = axum::body::to_bytes(corps, al_runtime::web::CORPS_MAX)
        .await
        .map_err(|e| Erreur(StatusCode::PAYLOAD_TOO_LARGE, e.to_string()))?;
    let requete_unique = parties
        .uri
        .query()
        .map_or_else(|| format!("/{reste}"), |q| format!("/{reste}?{q}"));
    let mut vers_brique = hyper::Request::builder()
        .method(parties.method)
        .uri(format!("http://{nom}.brique{requete_unique}"));
    for (cle, valeur) in &parties.headers {
        // Les en-têtes de la connexion unique restent au pupitre.
        if !cle.as_str().starts_with("x-auth-request")
            && cle != header::COOKIE
            && cle != header::AUTHORIZATION
        {
            vers_brique = vers_brique.header(cle, valeur);
        }
    }
    let vers_brique = vers_brique
        .body(corps)
        .map_err(|e| Erreur::requete(e.to_string()))?;
    let reponse = brique
        .repondre(vers_brique)
        .await
        .map_err(|e| Erreur(StatusCode::BAD_GATEWAY, e.to_string()))?;
    let mut sortie = Response::builder().status(reponse.statut);
    for (cle, valeur) in reponse.entetes {
        sortie = sortie.header(cle, valeur);
    }
    sortie
        .body(axum::body::Body::from(reponse.corps))
        .map_err(|e| Erreur::interne(e.to_string()))
}
