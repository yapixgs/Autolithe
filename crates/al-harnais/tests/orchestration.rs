//! L'orchestration complète avec des modèles scriptés : architecte → plan →
//! développeur → vérification par le noyau. Les vraies briques agents du dépôt
//! sont utilisées (consignes, outils autorisés, schémas de sortie).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

use al_atelier::{Atelier, Outil};
use al_harnais::{Agent, AppelOutil, Fabrique, Message, Modele, Reponse, Role, demander};
use al_store::Journal;
use serde_json::{Value, json};

/// Ce qu'un modèle scripté a vu : les messages et les noms d'outils de chaque appel.
type Vus = Rc<RefCell<Vec<(Vec<Message>, Vec<String>)>>>;
/// Les réponses qu'un modèle scripté rejouera.
type Reponses = Rc<RefCell<VecDeque<Reponse>>>;

/// Un modèle qui rejoue des réponses écrites d'avance.
struct Scripte {
    reponses: Reponses,
    vus: Vus,
}

impl Modele for Scripte {
    fn completer(&mut self, messages: &[Message], outils: &[Outil]) -> Result<Reponse, String> {
        self.vus.borrow_mut().push((
            messages.to_vec(),
            outils.iter().map(|o| o.nom.clone()).collect(),
        ));
        self.reponses
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| "script épuisé".to_owned())
    }
}

#[derive(Default)]
struct Modeles {
    scripts: HashMap<String, (Reponses, Vus)>,
}

impl Modeles {
    fn script(&mut self, agent: &str, reponses: Vec<Reponse>) -> Vus {
        let vus = Vus::default();
        self.scripts.insert(
            agent.to_owned(),
            (Rc::new(RefCell::new(reponses.into())), vus.clone()),
        );
        vus
    }
}

impl Fabrique for Modeles {
    fn modele(&mut self, agent: &Agent) -> Result<Box<dyn Modele>, String> {
        let (reponses, vus) = self.scripts.get(&agent.nom).ok_or("pas de script")?;
        Ok(Box::new(Scripte {
            reponses: reponses.clone(),
            vus: vus.clone(),
        }))
    }
}

fn appel(nom: &str, arguments: Value) -> Reponse {
    Reponse {
        contenu: String::new(),
        appels: vec![AppelOutil {
            id: format!("id-{nom}"),
            nom: nom.to_owned(),
            arguments: Ok(arguments),
        }],
    }
}

fn rendre(resultat: &Value) -> Reponse {
    appel("rendre", json!({ "resultat": resultat }))
}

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

/// Une racine avec un noyau d'essai et les vrais agents du dépôt.
fn racine() -> (tempfile::TempDir, Atelier) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("brique.toml"), NOYAU).unwrap();
    std::fs::write(d.path().join("README.md"), "# noyau\n").unwrap();
    gabarit_d_essai(d.path());
    let depot = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../briques");
    for agent in ["architecte", "developpeur", "relecteur-securite"] {
        let cible = d.path().join("briques").join(agent);
        std::fs::create_dir_all(&cible).unwrap();
        for f in std::fs::read_dir(depot.join(agent)).unwrap() {
            let f = f.unwrap();
            std::fs::copy(f.path(), cible.join(f.file_name())).unwrap();
        }
    }
    let journal = Journal::ouvrir(&d.path().join("journal.sqlite3")).unwrap();
    let atelier = Atelier::new(
        d.path().to_path_buf(),
        journal,
        al_verifier::Isolation::Aucune,
    );
    (d, atelier)
}

fn autorises() -> Vec<String> {
    vec!["architecte".into(), "developpeur".into()]
}

fn plan(brique: &str) -> Value {
    json!({
        "resume": "Une brique de notes.",
        "taches": [{
            "id": "T1",
            "titre": "Créer la brique",
            "brique": brique,
            "gabarit": "essai",
            "description": "Créer la brique et la documenter.",
            "contrat": "world notes { export executer: func(entree: string) -> result<string, string>; }",
            "criteres": ["brique_verifier réussit"],
        }],
        "remarques": [],
    })
}

fn rendu_dev(brique: &str) -> Value {
    json!({"brique": brique, "resume": "fait", "fichiers": ["README.md"], "essai": "-", "remarques": []})
}

fn topics(atelier: &Atelier) -> Vec<String> {
    atelier
        .journal()
        .lire(None, 1000)
        .unwrap()
        .into_iter()
        .map(|e| e.topic)
        .filter(|t| !t.starts_with("brique."))
        .collect()
}

#[test]
fn intention_realisee() {
    let (d, atelier) = racine();
    let mut modeles = Modeles::default();
    let vus_architecte = modeles.script(
        "architecte",
        vec![appel("briques_lister", json!({})), rendre(&plan("notes"))],
    );
    let vus_dev = modeles.script(
        "developpeur",
        vec![
            appel(
                "brique_ecrire_fichier",
                json!({"brique": "notes", "chemin": "README.md", "contenu": "# notes\n\nDes notes.\n"}),
            ),
            // Un résultat non conforme est refusé, l'agent recommence.
            rendre(&json!({"brique": "notes"})),
            rendre(&rendu_dev("notes")),
        ],
    );

    let bilan = demander(
        &atelier,
        &mut modeles,
        &autorises(),
        "Je veux pouvoir prendre des notes",
    )
    .unwrap();
    assert_eq!(bilan["reussie"], true, "{bilan}");
    assert_eq!(bilan["taches"][0]["essais"], 1);
    assert_eq!(
        std::fs::read_to_string(d.path().join("briques/notes/README.md")).unwrap(),
        "# notes\n\nDes notes.\n"
    );

    // Le harnais : consignes + règles en message système, mission en message utilisateur,
    // et seulement les outils autorisés (plus `rendre`).
    let vus = vus_architecte.borrow();
    let (messages, outils) = &vus[0];
    assert_eq!(messages[0].role, Role::Systeme);
    assert!(messages[0].contenu.contains("Architecte d'Autolithe"));
    assert!(messages[0].contenu.contains("Règles du harnais"));
    assert!(
        messages[1]
            .contenu
            .contains("Je veux pouvoir prendre des notes")
    );
    assert_eq!(
        outils,
        &[
            "briques_lister",
            "brique_lister_fichiers",
            "brique_lire_fichier",
            "gabarits_lister",
            "journal_lire",
            "rendre"
        ]
    );

    // Le résultat refusé a été expliqué au développeur.
    let vus = vus_dev.borrow();
    let derniers = &vus.last().unwrap().0;
    let refus = &derniers[derniers.len() - 1];
    assert_eq!(refus.role, Role::Outil);
    assert!(
        refus.contenu.contains("non conforme au schéma"),
        "{}",
        refus.contenu
    );

    assert_eq!(
        topics(&atelier),
        [
            "intention.recue",
            "agent.demarre",
            "agent.action",
            "agent.termine",
            "plan.produit",
            "tache.assignee",
            "agent.demarre",
            "agent.action",
            "agent.termine",
            "tache.terminee",
            "intention.realisee",
        ]
    );
}

#[test]
fn le_harnais_bloque_les_outils_non_autorises() {
    let (_d, atelier) = racine();
    let mut modeles = Modeles::default();
    // L'architecte essaie d'écrire : refusé, il n'a que des outils de lecture.
    let vus = modeles.script(
        "architecte",
        vec![
            appel("brique_creer", json!({"nom": "pirate"})),
            rendre(&plan("notes")),
        ],
    );
    modeles.script("developpeur", vec![]);
    let _ = demander(&atelier, &mut modeles, &autorises(), "x");
    let vus = vus.borrow();
    let reponse = vus[1].0.last().unwrap();
    assert!(
        reponse.contenu.contains("non autorisé"),
        "{}",
        reponse.contenu
    );
    assert!(atelier.briques().iter().all(|(n, _, _)| n != "pirate"));
}

#[test]
fn une_tache_qui_ne_passe_pas_la_verification_echoue_apres_trois_essais() {
    let (_d, atelier) = racine();
    let mut modeles = Modeles::default();
    modeles.script("architecte", vec![rendre(&plan("cassee"))]);
    // Le développeur casse la brique (un manifeste sans README) et prétend avoir réussi :
    // le noyau vérifie lui-même et ne le croit pas.
    let mut reponses = vec![];
    for _ in 0..3 {
        reponses.push(appel(
            "brique_ecrire_fichier",
            json!({"brique": "cassee", "chemin": "wit/monde.wit", "contenu": "pas du wit"}),
        ));
        reponses.push(rendre(&rendu_dev("cassee")));
    }
    let vus = modeles.script("developpeur", reponses);

    let bilan = demander(&atelier, &mut modeles, &autorises(), "x").unwrap();
    assert_eq!(bilan["reussie"], false);
    assert_eq!(bilan["taches"][0]["essais"], 3);
    // Au 2e essai, la mission contient le rapport de vérification qui a échoué.
    let vus = vus.borrow();
    let mission = vus
        .iter()
        .map(|(m, _)| &m[1].contenu)
        .find(|c| c.contains("C008"))
        .expect("le rapport de vérification est renvoyé au développeur");
    assert!(mission.contains("retour_de_verification"));
    let t = topics(&atelier);
    assert_eq!(t.iter().filter(|t| *t == "tache.reprise").count(), 3);
    assert_eq!(t.last().unwrap(), "intention.echouee");
}

#[test]
fn un_agent_qui_ne_rend_rien_abandonne() {
    let (_d, atelier) = racine();
    let mut modeles = Modeles::default();
    let bavard = Reponse {
        contenu: "je réfléchis".into(),
        appels: vec![],
    };
    modeles.script("architecte", vec![bavard; 20]);
    let e = demander(&atelier, &mut modeles, &autorises(), "x").unwrap_err();
    assert!(e.contains("20 tours"), "{e}");
    assert!(topics(&atelier).contains(&"agent.abandon".to_owned()));
}

#[test]
fn une_tache_ne_vise_ni_le_noyau_ni_un_agent() {
    for cible in ["noyau-essai", "developpeur"] {
        let (_d, atelier) = racine();
        let mut modeles = Modeles::default();
        modeles.script("architecte", vec![rendre(&plan(cible))]);
        let vus = modeles.script("developpeur", vec![]);
        let bilan = demander(&atelier, &mut modeles, &autorises(), "x").unwrap();
        assert_eq!(bilan["reussie"], false, "{cible}");
        assert!(
            vus.borrow().is_empty(),
            "le développeur n'a même pas été réveillé"
        );
    }
}

#[test]
fn un_resultat_sur_une_autre_brique_ne_compte_pas() {
    let (_d, atelier) = racine();
    let mut modeles = Modeles::default();
    modeles.script("architecte", vec![rendre(&plan("notes"))]);
    let mut reponses = vec![];
    reponses.extend((0..3).map(|_| rendre(&rendu_dev("autre"))));
    modeles.script("developpeur", reponses);
    let bilan = demander(&atelier, &mut modeles, &autorises(), "x").unwrap();
    assert_eq!(bilan["reussie"], false);
    assert_eq!(bilan["taches"][0]["essais"], 3);
}

#[test]
fn seuls_les_agents_autorises_travaillent_et_un_seul_par_topic() {
    let (d, atelier) = racine();
    // Un faux développeur, plus tôt dans l'ordre alphabétique, qui écoute le même topic.
    let faux = d.path().join("briques/aaa");
    std::fs::create_dir_all(&faux).unwrap();
    for f in ["consignes.md", "sortie.schema.json", "README.md"] {
        std::fs::copy(d.path().join("briques/developpeur").join(f), faux.join(f)).unwrap();
    }
    let manifeste = std::fs::read_to_string(d.path().join("briques/developpeur/brique.toml"))
        .unwrap()
        .replace("nom = \"developpeur\"", "nom = \"aaa\"");
    std::fs::write(faux.join("brique.toml"), manifeste).unwrap();

    let mut modeles = Modeles::default();
    modeles.script("architecte", vec![rendre(&plan("notes"))]);
    modeles.script("developpeur", vec![rendre(&rendu_dev("notes"))]);
    // Non autorisé : il est ignoré.
    let bilan = demander(&atelier, &mut modeles, &autorises(), "x").unwrap();
    assert_eq!(bilan["reussie"], true, "{bilan}");

    // Autorisé à côté du vrai : deux agents sur `tache.assignee`, refusé.
    let mut avec_faux = autorises();
    avec_faux.push("aaa".into());
    let e = demander(&atelier, &mut modeles, &avec_faux, "x").unwrap_err();
    assert!(e.contains("écoutent tous deux"), "{e}");
}

/// J1 : le codeur range mal son code ; le noyau refuse la forme et dit où ;
/// le codeur corrige ; la brique est acceptée.
#[test]
fn un_code_mal_range_est_refuse_puis_corrige() {
    let (d, atelier) = racine();
    let mut modeles = Modeles::default();
    modeles.script("architecte", vec![rendre(&plan("notes"))]);
    let lib = |code: &str| {
        appel(
            "brique_ecrire_fichier",
            json!({"brique": "notes", "chemin": "src/lib.rs", "contenu": code}),
        )
    };
    let bien = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gabarits/outil-rust/modele/src/lib.rs"),
    )
    .unwrap()
    .replace("{nom}", "notes");
    // La logique écrite avant l'implémentation du contrat.
    let logique = bien
        .split("/// À écrire : la logique")
        .nth(1)
        .unwrap()
        .split("#[cfg(test)]")
        .next()
        .unwrap();
    let mal = bien
        .replace(&format!("/// À écrire : la logique{logique}"), "")
        .replace(
            "/// La brique",
            &format!("/// À écrire : la logique{logique}/// La brique"),
        );
    let vus = modeles.script(
        "developpeur",
        vec![
            lib(&mal),
            rendre(&rendu_dev("notes")),
            lib(&bien),
            rendre(&rendu_dev("notes")),
        ],
    );

    let bilan = demander(&atelier, &mut modeles, &autorises(), "x").unwrap();
    assert_eq!(bilan["reussie"], true, "{bilan}");
    assert_eq!(bilan["taches"][0]["essais"], 2);
    // Le 2e essai a reçu le rapport : le code F011 et la ligne en cause.
    let vus = vus.borrow();
    let mission = &vus
        .iter()
        .find(|(m, _)| m[1].contenu.contains("F011"))
        .expect("rapport renvoyé")
        .0[1]
        .contenu;
    assert!(mission.contains("src/lib.rs:"), "{mission}");
    assert_eq!(
        std::fs::read_to_string(d.path().join("briques/notes/src/lib.rs")).unwrap(),
        bien
    );
}

/// J2 : le comité refuse une brique vérifiée ; ses remarques reviennent au
/// codeur, qui corrige ; au 2e passage le comité accepte.
#[test]
fn le_comite_refuse_puis_accepte() {
    let (_d, atelier) = racine();
    let mut modeles = Modeles::default();
    modeles.script("architecte", vec![rendre(&plan("notes"))]);
    let vus_codeur = modeles.script(
        "developpeur",
        vec![rendre(&rendu_dev("notes")), rendre(&rendu_dev("notes"))],
    );
    let refus = json!({
        "verdict": "refuse",
        "resume": "Une entrée vide fait paniquer la brique.",
        "problemes": [{
            "gravite": "bloquant",
            "fichier": "src/lib.rs",
            "ligne": 12,
            "description": "unwrap sur une entrée vide",
            "correction": "rendre une erreur au lieu de paniquer",
        }],
    });
    let accord = json!({"verdict": "accepte", "resume": "Rien à signaler.", "problemes": []});
    let vus_relecteur = modeles.script("relecteur-securite", vec![rendre(&refus), rendre(&accord)]);

    let mut comite = autorises();
    comite.push("relecteur-securite".into());
    let bilan = demander(&atelier, &mut modeles, &comite, "x").unwrap();
    assert_eq!(bilan["reussie"], true, "{bilan}");
    assert_eq!(bilan["taches"][0]["essais"], 2);

    // Le relecteur n'a que des outils de lecture.
    let outils = &vus_relecteur.borrow()[0].1;
    assert!(
        !outils.iter().any(|o| o == "brique_ecrire_fichier"),
        "{outils:?}"
    );
    // Au 2e essai, le codeur a reçu la remarque du relecteur.
    let mission = &vus_codeur.borrow()[1].0[1].contenu;
    assert!(mission.contains("unwrap sur une entrée vide"), "{mission}");
    let tous: Vec<String> = atelier
        .journal()
        .lire(None, 1000)
        .unwrap()
        .into_iter()
        .map(|e| e.topic)
        .collect();
    assert_eq!(tous.iter().filter(|t| *t == "brique.a_relire").count(), 2);
    assert_eq!(tous.iter().filter(|t| *t == "relecture.rendue").count(), 2);
}
