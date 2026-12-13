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

/// Un gabarit d'essai : un outil sans code (étapes `true`), pour tester vite.
fn gabarit_d_essai(racine: &std::path::Path) {
    let g = racine.join("gabarits/essai");
    let fichiers = [
        (
            "gabarit.toml",
            "nom = \"essai\"\nversion = \"1.0.0\"\ngenre = \"outil\"\ndescription = \"Essai.\"\nstructure = \"rust-outil\"\n\n[fichiers]\n\"brique.toml\" = \"manifeste\"\n\"README.md\" = \"libre\"\n\"wit/monde.wit\" = \"libre\"\n\".gitignore\" = \"fixe\"\n\"src/lib.rs\" = \"structure\"\n",
        ),
        (
            "modele/brique.toml",
            "[brique]\nnom = \"{nom}\"\nversion = \"0.1.0\"\ngenre = \"outil\"\ngabarit = \"essai\"\ndescription = \"Essai.\"\n\n[contrat]\nwit = \"wit\"\nmonde = \"{nom}\"\n\n[topics]\npublie = []\necoute = []\n\n[droits]\nfichiers = []\nreseau = []\nsecrets = []\n\n[etapes]\nenvironnement = \"localhost/autolithe-rust:1.100.1\"\npreparation = []\nproprete = [[\"true\"]]\nverification = [[\"true\"]]\n",
        ),
        ("modele/README.md", "# {nom}\n"),
        ("modele/.gitignore", "target/\n"),
        (
            "modele/wit/monde.wit",
            "package essai:{crate}@0.1.0;\n\nworld {nom} {\n  export executer: func(entree: string) -> string;\n}\n",
        ),
    ];
    let lib = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../gabarits/outil-rust/modele/src/lib.rs"),
    )
    .unwrap();
    for (chemin, contenu) in fichiers
        .into_iter()
        .chain([("modele/src/lib.rs", lib.as_str())])
    {
        let f = g.join(chemin);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, contenu).unwrap();
    }
}

fn atelier() -> (tempfile::TempDir, Atelier) {
    let d = tempfile::tempdir().unwrap();
    gabarit_d_essai(d.path());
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
        a.appeler("brique_creer", &json!({"nom": "essai", "gabarit": "essai"}))
            .unwrap()
            .modifie
    );
    a.appeler(
        "brique_ecrire_fichier",
        &json!({"brique": "essai", "chemin": "README.md", "contenu": "# essai\n\nbonjour\n"}),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join("briques/essai/README.md")).unwrap(),
        "# essai\n\nbonjour\n"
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
        json!([
            ".gitignore",
            "README.md",
            "brique.toml",
            "src/lib.rs",
            "wit/monde.wit"
        ])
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
    a.appeler("brique_creer", &json!({"nom": "essai", "gabarit": "essai"}))
        .unwrap();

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

    assert!(
        erreur(
            &a,
            "brique_creer",
            &json!({"nom": "../evasion", "gabarit": "essai"})
        )
        .contains("kebab-case")
    );
    assert!(
        erreur(
            &a,
            "brique_creer",
            &json!({"nom": "essai", "gabarit": "essai"})
        )
        .contains("existe déjà")
    );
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
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "brique_creer", "arguments": {"nom": "essai", "gabarit": "essai"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "brique_creer", "arguments": {"nom": "essai", "gabarit": "essai"}}}),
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

#[test]
fn l_atelier_fait_respecter_le_gabarit() {
    let (d, a) = atelier();
    a.appeler("brique_creer", &json!({"nom": "essai", "gabarit": "essai"}))
        .unwrap();
    let ecrire = |chemin: &str, contenu: &str| {
        a.appeler(
            "brique_ecrire_fichier",
            &json!({"brique": "essai", "chemin": chemin, "contenu": contenu}),
        )
    };
    // Un fichier hors du gabarit, un fichier imposé : refusés.
    assert!(
        ecrire("src/main.rs", "fn main() {}")
            .unwrap_err()
            .contains("ne fait pas partie du gabarit")
    );
    assert!(ecrire(".gitignore", "").unwrap_err().contains("imposé"));
    // Le manifeste : ses parties libres changent, ses étapes non.
    let manifeste = std::fs::read_to_string(d.path().join("briques/essai/brique.toml")).unwrap();
    ecrire(
        "brique.toml",
        &manifeste.replace("description = \"Essai.\"", "description = \"Un essai.\""),
    )
    .unwrap();
    let affaibli = manifeste.replace(
        "verification = [[\"true\"]]",
        "verification = [[\"echo\", \"ok\"]]",
    );
    assert!(
        ecrire("brique.toml", &affaibli)
            .unwrap_err()
            .contains("[etapes]")
    );

    let gabarits = a.appeler("gabarits_lister", &json!({})).unwrap().valeur;
    assert_eq!(gabarits[0]["nom"], "essai");
    assert_eq!(gabarits[0]["fichiers"]["README.md"], "libre");
}
