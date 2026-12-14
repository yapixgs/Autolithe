//! Le pupitre servi pour de vrai sur un port local, interrogé en HTTP.

use std::path::Path;

use serde_json::{Value, json};

/// Lance le pupitre sur la racine du dépôt (sans modèle) et rend son adresse.
fn pupitre(journal: &Path) -> String {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let config = al_web::Config {
        racine,
        journal: journal.to_path_buf(),
        isolation: al_verifier::Isolation::Aucune,
        modeles: None,
    };
    let (envoi, reception) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            envoi.send(ecoute.local_addr().unwrap()).unwrap();
            axum::serve(ecoute, al_web::routeur(config)).await.unwrap();
        });
    });
    format!("http://{}", reception.recv().unwrap())
}

fn client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

fn get(url: &str) -> (u16, Value) {
    let mut r = client().get(url).call().unwrap();
    (r.status().as_u16(), r.body_mut().read_json().unwrap())
}

fn post(url: &str, corps: &Value) -> (u16, Value) {
    let mut r = client().post(url).send_json(corps).unwrap();
    (r.status().as_u16(), r.body_mut().read_json().unwrap())
}

#[test]
fn api_du_pupitre() {
    let d = tempfile::tempdir().unwrap();
    let base = pupitre(&d.path().join("journal.sqlite3"));

    let (code, systeme) = get(&format!("{base}/api/systeme"));
    assert_eq!(code, 200);
    let noms: Vec<&str> = systeme["briques"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["nom"].as_str().unwrap())
        .collect();
    assert_eq!(
        noms,
        [
            "autolithe",
            "accueil",
            "architecte",
            "bonjour",
            "developpeur",
            "relecteur-format",
            "relecteur-securite",
            "relecteur-tests"
        ]
    );
    assert!(systeme["liens"].as_array().unwrap().contains(
        &json!({"de": "autolithe", "vers": "developpeur", "sorte": "topic", "topic": "tache.assignee"})
    ));

    let (code, agent) = get(&format!("{base}/api/briques/architecte"));
    assert_eq!(code, 200);
    assert_eq!(agent["manifeste"]["harnais"]["modele"], "defaut");
    assert_eq!(get(&format!("{base}/api/briques/inexistante")).0, 404);

    let (code, contenu) = get(&format!(
        "{base}/api/briques/bonjour/fichier?chemin=README.md"
    ));
    assert_eq!(code, 200);
    assert!(contenu.as_str().unwrap().starts_with("# bonjour"));
    assert_eq!(
        get(&format!(
            "{base}/api/briques/bonjour/fichier?chemin=../../brique.toml"
        ))
        .0,
        400
    );

    let (code, e) = post(
        &format!("{base}/api/intentions"),
        &json!({"intention": "une brique"}),
    );
    assert_eq!(code, 503, "{e}");
    assert_eq!(
        post(
            &format!("{base}/api/intentions"),
            &json!({"intention": "  "})
        )
        .0,
        400
    );

    let r = client().get(format!("{base}/")).call().unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert!(
        r.headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );

    // Une brique qui n'est pas web ne se sert pas en HTTP.
    assert_eq!(get(&format!("{base}/b/bonjour/")).0, 404);

    let (code, evenements) = get(&format!("{base}/api/journal?apres=0"));
    assert_eq!(code, 200);
    assert_eq!(evenements, json!([]));
}
