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
