//! L'atelier et son serveur MCP, sur une vraie racine dans un dossier temporaire.

use std::io::Cursor;

use al_atelier::{Atelier, mcp};
use al_store::Journal;
use serde_json::{Value, json};

const NOYAU: &str = r#"[brique]
nom = "noyau-essai"
version = "0.1.0"
genre = "noyau"
description = "Noyau d'essai."

[topics]
publie = []
ecoute = []

[droits]
fichiers = []
reseau = []
secrets = []

[etapes]
environnement = "localhost/autolithe-rust:1.100.1"
preparation = []
proprete = [["true"]]
verification = [["true"]]
"#;

fn atelier() -> (tempfile::TempDir, Atelier) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("brique.toml"), NOYAU).unwrap();
    std::fs::write(d.path().join("README.md"), "# noyau\n").unwrap();
    let journal = Journal::ouvrir(&d.path().join("journal.sqlite3")).unwrap();
    let atelier = Atelier::new(
        d.path().to_path_buf(),
        journal,
        al_verifier::Isolation::Aucune,
    );
    (d, atelier)
}

fn erreur(atelier: &Atelier, outil: &str, args: &Value) -> String {
    atelier
        .appeler(outil, args)
        .expect_err(&format!("{outil} {args} aurait dû échouer"))
}

#[test]
fn creer_ecrire_verifier() {
    let (d, a) = atelier();
    assert!(
        a.appeler("brique_creer", &json!({"nom": "essai"}))
            .unwrap()
            .modifie
    );
    a.appeler(
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "src/notes.txt", "contenu": "bonjour"}),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join("briques/essai/src/notes.txt")).unwrap(),
        "bonjour"
    );
    let rapport = a
        .appeler("brique_verifier", &json!({"brique": "essai"}))
        .unwrap()
        .valeur;
    assert_eq!(rapport["etapes"][0]["statut"], "reussie", "{rapport}");

    let fichiers = a
        .appeler("brique_lister_fichiers", &json!({"brique": "essai"}))
        .unwrap()
        .valeur;
    assert_eq!(
        fichiers,
        json!(["README.md", "brique.toml", "src/notes.txt", "wit/monde.wit"])
    );

    let noms: Vec<Value> = a
        .appeler("briques_lister", &json!({}))
        .unwrap()
        .valeur
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["nom"].clone())
        .collect();
    assert_eq!(noms, [json!("noyau-essai"), json!("essai")]);

    let topics: Vec<Value> = a
        .appeler("journal_lire", &json!({"topic": "brique.>"}))
        .unwrap()
        .valeur
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["topic"].clone())
        .collect();
    assert_eq!(
        topics,
        [
            json!("brique.creee"),
            json!("brique.modifiee"),
            json!("brique.verifiee")
        ]
    );
}

#[test]
fn la_constitution_est_appliquee() {
    let (d, a) = atelier();
    a.appeler("brique_creer", &json!({"nom": "essai"})).unwrap();

    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "noyau-essai", "chemin": "README.md", "contenu": "x"}),
    );
    assert!(e.contains("règle 6"), "{e}");

    for chemin in ["../../brique.toml", "/etc/passwd", "./a", "target/x", ""] {
        let e = erreur(
            &a,
            "brique_ecrire_fichier",
            &json!({"brique": "essai", "chemin": chemin, "contenu": "x"}),
        );
        assert!(
            e.contains("sort de la brique") || e.contains("réservé"),
            "{chemin} : {e}"
        );
    }

    std::os::unix::fs::symlink(d.path(), d.path().join("briques/essai/lien")).unwrap();
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "lien/README.md", "contenu": "x"}),
    );
    assert!(e.contains("lien symbolique"), "{e}");
    let e = erreur(
        &a,
        "brique_lire_fichier",
        &json!({"brique": "essai", "chemin": "lien/brique.toml"}),
    );
    assert!(e.contains("lien symbolique"), "{e}");

    let manifeste = std::fs::read_to_string(d.path().join("briques/essai/brique.toml")).unwrap();
    let avide = manifeste.replace("secrets = []", "secrets = [\"PROD_KEY\"]");
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "brique.toml", "contenu": avide}),
    );
    assert!(e.contains("règle 4"), "{e}");
    let noyau = manifeste.replace("genre = \"outil\"", "genre = \"noyau\"");
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "brique.toml", "contenu": noyau}),
    );
    assert!(e.contains("noyau"), "{e}");

    let renomme = manifeste.replace("nom = \"essai\"", "nom = \"bonjour\"");
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "brique.toml", "contenu": renomme}),
    );
    assert!(e.contains("ne change pas de nom"), "{e}");
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "briques/x/brique.toml", "contenu": manifeste}),
    );
    assert!(e.contains("sous-brique"), "{e}");
    let harnache = format!(
        "{manifeste}\n[harnais]\nrole = \"x\"\nmodele = \"x\"\nconsignes = \"README.md\"\noutils = []\nsortie = \"x\"\ntours_max = 1\n"
    );
    let e = erreur(
        &a,
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "brique.toml", "contenu": harnache}),
    );
    assert!(e.contains("harnais"), "{e}");

    assert!(erreur(&a, "brique_creer", &json!({"nom": "../evasion"})).contains("kebab-case"));
    assert!(erreur(&a, "brique_creer", &json!({"nom": "essai"})).contains("existe déjà"));
    assert!(erreur(&a, "outil_inconnu", &json!({})).contains("inconnu"));
}

fn dialogue(atelier: &Atelier, messages: &[Value]) -> Vec<Value> {
    let entree = messages
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let mut sortie = Vec::new();
    mcp::servir(atelier, Cursor::new(entree), &mut sortie).unwrap();
    String::from_utf8(sortie)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn protocole_mcp() {
    let (_d, a) = atelier();
    let reponses = dialogue(
        &a,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "brique_creer", "arguments": {"nom": "essai"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "brique_creer", "arguments": {"nom": "essai"}}}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "inexistante"}),
        ],
    );
    assert_eq!(reponses[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(
        reponses[0]["result"]["capabilities"]["tools"]["listChanged"],
        true
    );
    // La notification `initialized` n'a pas de réponse : la suivante est le tools/list.
    assert_eq!(reponses[1]["id"], 2);
    assert!(reponses[1]["result"]["tools"].as_array().unwrap().len() >= 9);
    assert_eq!(reponses[2]["result"]["isError"], false);
    assert_eq!(reponses[3]["method"], "notifications/tools/list_changed");
    assert_eq!(reponses[4]["result"]["isError"], true);
    assert_eq!(reponses[5]["error"]["code"], -32601);
}
