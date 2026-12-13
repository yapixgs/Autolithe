//! L'exécuteur sur la vraie brique `briques/bonjour`, construite en WebAssembly.

use std::path::PathBuf;
use std::process::Command;
use std::sync::LazyLock;

use al_core::Manifest;
use al_runtime::{ExecutionError, executer};
use serde_json::json;

/// Construit la brique une seule fois pour tous les tests.
static BRIQUE: LazyLock<(PathBuf, Manifest)> = LazyLock::new(|| {
    let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../briques/bonjour");
    let statut = Command::new("cargo")
        .args(["build", "--release", "--target", "wasm32-wasip2"])
        .current_dir(&dossier)
        .status()
        .expect("cargo introuvable");
    assert!(
        statut.success(),
        "la construction de la brique bonjour a échoué"
    );
    let manifeste = Manifest::charger(&dossier).unwrap();
    (dossier, manifeste)
});

fn appeler(
    fonction: &str,
    entree: &serde_json::Value,
) -> Result<serde_json::Value, ExecutionError> {
    let (dossier, manifeste) = &*BRIQUE;
    executer(dossier, manifeste, fonction, entree)
}

#[test]
fn tuyau_type_aller_retour() {
    let sortie = appeler("saluer", &json!({"qui": {"nom": "Yann", "langue": "fr"}})).unwrap();
    assert_eq!(sortie, json!({"ok": "Bonjour, Yann !"}));
    let sortie = appeler("saluer", &json!({"qui": {"nom": "Yann", "langue": "en"}})).unwrap();
    assert_eq!(sortie, json!({"ok": "Hello, Yann!"}));
}

#[test]
fn erreur_metier_rendue_par_la_brique() {
    let sortie = appeler("saluer", &json!({"qui": {"nom": " ", "langue": "fr"}})).unwrap();
    assert_eq!(sortie, json!({"err": "nom vide"}));
}

#[test]
fn le_contrat_refuse_une_mauvaise_entree() {
    let cas = [
        (
            json!({"qui": {"nom": "Yann", "langue": "de"}}),
            "qui.langue",
        ),
        (
            json!({"qui": {"nom": "Yann"}}),
            "qui.langue : champ manquant",
        ),
        (
            json!({"qui": {"nom": "Yann", "langue": "fr", "age": 15}}),
            "qui.age : champ inconnu",
        ),
        (
            json!({"qui": {"nom": 3, "langue": "fr"}}),
            "qui.nom : attendu une chaîne",
        ),
        (json!({"autre": 1}), "autre : paramètre inconnu"),
        (json!({}), "qui : paramètre manquant"),
    ];
    for (entree, attendu) in cas {
        match appeler("saluer", &entree) {
            Err(ExecutionError::Entree(m)) => assert!(m.contains(attendu), "{entree} → {m}"),
            autre => panic!("{entree} aurait dû être refusée : {autre:?}"),
        }
    }
}

#[test]
fn fonction_inconnue() {
    assert!(matches!(
        appeler("absente", &json!({})),
        Err(ExecutionError::FonctionInconnue(_))
    ));
}

#[test]
fn le_quota_de_carburant_arrete_une_boucle_infinie() {
    assert!(matches!(
        appeler("tourner", &json!({})),
        Err(ExecutionError::Piege(_))
    ));
}

#[test]
fn le_delai_arrete_une_brique_qui_attend() {
    let debut = std::time::Instant::now();
    assert!(matches!(
        appeler("dormir", &json!({})),
        Err(ExecutionError::Delai(5))
    ));
    assert!(debut.elapsed() < std::time::Duration::from_secs(10));
}

/// Une copie de la brique dans un dossier temporaire, pour y poser des pièges.
fn copie() -> (tempfile::TempDir, Manifest) {
    let (dossier, manifeste) = &*BRIQUE;
    let d = tempfile::tempdir().unwrap();
    let composant = manifeste.execution.as_ref().unwrap().composant.clone();
    std::fs::create_dir_all(d.path().join(composant.parent().unwrap())).unwrap();
    std::fs::copy(dossier.join(&composant), d.path().join(&composant)).unwrap();
    (d, manifeste.clone())
}

#[test]
fn un_lien_symbolique_ne_fait_pas_sortir_de_la_brique() {
    let (d, mut manifeste) = copie();
    std::os::unix::fs::symlink("/", d.path().join("donnees")).unwrap();
    manifeste.droits.fichiers = vec!["donnees".into()];
    let r = executer(d.path(), &manifeste, "saluer", &json!({}));
    assert!(matches!(r, Err(ExecutionError::Droit(_))), "{r:?}");

    std::fs::create_dir(d.path().join("vrai")).unwrap();
    manifeste.droits.fichiers = vec!["vrai".into()];
    let r = executer(
        d.path(),
        &manifeste,
        "saluer",
        &json!({"qui": {"nom": "Yann", "langue": "fr"}}),
    );
    assert_eq!(r.unwrap(), json!({"ok": "Bonjour, Yann !"}));
}

#[test]
fn un_composant_hors_de_la_brique_est_refuse() {
    let (d, mut manifeste) = copie();
    let execution = manifeste.execution.as_mut().unwrap();
    execution.composant = BRIQUE.0.join(&execution.composant);
    let r = executer(d.path(), &manifeste, "saluer", &json!({}));
    assert!(matches!(r, Err(ExecutionError::Droit(_))), "{r:?}");
}

#[test]
fn brique_sans_execution() {
    let (dossier, manifeste) = &*BRIQUE;
    let mut sans = manifeste.clone();
    sans.execution = None;
    assert!(matches!(
        executer(dossier, &sans, "saluer", &json!({})),
        Err(ExecutionError::PasExecutable(_))
    ));
}

#[test]
fn un_droit_hors_de_la_brique_est_refuse() {
    let (dossier, manifeste) = &*BRIQUE;
    let mut avide = manifeste.clone();
    avide.droits.fichiers = vec!["../..".into()];
    assert!(matches!(
        executer(dossier, &avide, "saluer", &json!({})),
        Err(ExecutionError::Droit(_))
    ));
}

#[test]
fn signatures_des_tuyaux() {
    let (dossier, manifeste) = &*BRIQUE;
    let signatures = al_runtime::signatures(dossier, manifeste).unwrap();
    let noms: Vec<_> = signatures.iter().map(|s| s.fonction.as_str()).collect();
    assert_eq!(noms, ["saluer", "tourner", "dormir"]);
    assert_eq!(
        signatures[0].entree,
        json!({
            "type": "object",
            "properties": {"qui": {
                "type": "object",
                "properties": {
                    "nom": {"type": "string"},
                    "langue": {"type": "string", "enum": ["fr", "en"]},
                },
                "required": ["nom", "langue"],
                "additionalProperties": false,
            }},
            "required": ["qui"],
            "additionalProperties": false,
        })
    );
    assert_eq!(signatures[1].sortie, serde_json::Value::Null);
}

/// La brique web `accueil`, construite une seule fois.
static ACCUEIL: LazyLock<(PathBuf, Manifest)> = LazyLock::new(|| {
    let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../briques/accueil");
    let statut = Command::new("cargo")
        .args(["build", "--release", "--target", "wasm32-wasip2"])
        .current_dir(&dossier)
        .status()
        .expect("cargo introuvable");
    assert!(
        statut.success(),
        "la construction de la brique accueil a échoué"
    );
    let manifeste = Manifest::charger(&dossier).unwrap();
    (dossier, manifeste)
});

fn requete(chemin: &str) -> hyper::Request<bytes::Bytes> {
    hyper::Request::builder()
        .uri(format!("http://accueil.brique{chemin}"))
        .body(bytes::Bytes::new())
        .unwrap()
}

#[test]
fn une_brique_web_repond_en_http_dans_son_bac_a_sable() {
    let (dossier, manifeste) = &*ACCUEIL;
    let brique = al_runtime::web::BriqueWeb::charger(dossier, manifeste).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let page = rt.block_on(brique.repondre(requete("/"))).unwrap();
    assert_eq!(page.statut, 200);
    assert!(String::from_utf8_lossy(&page.corps).contains("AUTOLITHE"));
    let etat = rt.block_on(brique.repondre(requete("/etat?x=1"))).unwrap();
    assert_eq!(&etat.corps[..], br#"{"etat":"nominal"}"#);
    assert_eq!(
        rt.block_on(brique.repondre(requete("/rien")))
            .unwrap()
            .statut,
        404
    );
}
