//! Tests de la boucle sur de vraies briques écrites dans un dossier temporaire.

use std::path::Path;

use al_verifier::{Etape, Isolation, Options, Statut, verifier};

const WIT: &str = "package test:bonjour@0.1.0;\n\nworld bonjour {\n  export executer: func(entree: string) -> string;\n}\n";

fn manifeste(contrat: &str, publie: &str, proprete: &str, verification: &str) -> String {
    format!(
        r#"[brique]
nom = "bonjour"
version = "0.1.0"
genre = "service"
description = "Dit bonjour."
{contrat}
[topics]
publie = [{publie}]
ecoute = ["test.>"]

[droits]
fichiers = []
reseau = []
secrets = ["BONJOUR_KEY"]

[etapes]
environnement = "localhost/autolithe-rust:1.100.1"
preparation = []
proprete = [{proprete}]
verification = [{verification}]
"#
    )
}

const CONTRAT: &str = "\n[contrat]\nwit = \"wit\"\nmonde = \"bonjour\"\n";

fn brique(dossier: &Path, manifeste: &str) {
    std::fs::create_dir_all(dossier.join("wit")).unwrap();
    std::fs::write(dossier.join("brique.toml"), manifeste).unwrap();
    std::fs::write(dossier.join("README.md"), "# bonjour\n").unwrap();
    std::fs::write(dossier.join("wit/monde.wit"), WIT).unwrap();
}

fn codes(rapport: &al_verifier::Rapport, etape: Etape) -> Vec<&'static str> {
    let e = rapport.etapes.iter().find(|e| e.etape == etape).unwrap();
    e.problemes.iter().map(|p| p.code).collect()
}

fn statuts(rapport: &al_verifier::Rapport) -> Vec<Statut> {
    rapport.etapes.iter().map(|e| e.statut).collect()
}

const EXEC: Options = Options {
    executer: true,
    isolation: Isolation::Aucune,
    gabarits: None,
};

#[test]
fn brique_conforme_propre_et_verifiee() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(CONTRAT, r#""bonjour.dit""#, r#"["true"]"#, r#"["true"]"#),
    );
    let r = verifier(d.path(), &EXEC);
    assert_eq!(statuts(&r), [Statut::Reussie; 3], "{r:#?}");
    assert_eq!(r.nom.as_deref(), Some("bonjour"));
    assert!(r.reussi());
}

#[test]
fn manifeste_absent() {
    let d = tempfile::tempdir().unwrap();
    let r = verifier(d.path(), &EXEC);
    assert_eq!(codes(&r, Etape::Conformite), ["C001"]);
    assert_eq!(
        statuts(&r),
        [Statut::Echouee, Statut::Sautee, Statut::Sautee]
    );
}

#[test]
fn la_conformite_bloque_les_etapes_suivantes() {
    let d = tempfile::tempdir().unwrap();
    // `false` échouerait, mais la propreté ne doit même pas être lancée.
    brique(
        d.path(),
        &manifeste(CONTRAT, r#""Mauvais""#, r#"["false"]"#, r#"["true"]"#),
    );
    let r = verifier(d.path(), &EXEC);
    assert_eq!(codes(&r, Etape::Conformite), ["C005"]);
    assert_eq!(
        statuts(&r),
        [Statut::Echouee, Statut::Sautee, Statut::Sautee]
    );
}

#[test]
fn la_proprete_bloque_la_verification() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(CONTRAT, "", r#"["false"]"#, r#"["true"]"#),
    );
    let r = verifier(d.path(), &EXEC);
    assert_eq!(codes(&r, Etape::Proprete), ["E002"]);
    assert_eq!(
        statuts(&r),
        [Statut::Reussie, Statut::Echouee, Statut::Sautee]
    );
}

#[test]
fn verification_echouee_garde_la_sortie() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(
            CONTRAT,
            "",
            r#"["true"]"#,
            r#"["sh", "-c", "echo test casse >&2; exit 3"]"#,
        ),
    );
    let r = verifier(d.path(), &EXEC);
    assert_eq!(
        statuts(&r),
        [Statut::Reussie, Statut::Reussie, Statut::Echouee]
    );
    let message = &r.etapes[2].problemes[0].message;
    assert!(message.contains("test casse"), "{message}");
}

#[test]
fn commande_introuvable() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(
            CONTRAT,
            "",
            r#"["commande-qui-n-existe-pas"]"#,
            r#"["true"]"#,
        ),
    );
    assert_eq!(codes(&verifier(d.path(), &EXEC), Etape::Proprete), ["E001"]);
}

#[test]
fn sans_execution_les_commandes_sont_sautees() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(CONTRAT, "", r#"["false"]"#, r#"["false"]"#),
    );
    let r = verifier(
        d.path(),
        &Options {
            executer: false,
            isolation: Isolation::Aucune,
            gabarits: None,
        },
    );
    assert_eq!(
        statuts(&r),
        [Statut::Reussie, Statut::Sautee, Statut::Sautee]
    );
    assert!(
        r.reussi(),
        "seule la conformité est demandée, et elle passe"
    );
}

#[test]
fn contrat_obligatoire_pour_un_service() {
    let d = tempfile::tempdir().unwrap();
    brique(d.path(), &manifeste("", "", r#"["true"]"#, r#"["true"]"#));
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C007"]
    );
}

#[test]
fn contrat_wit_controle() {
    let d = tempfile::tempdir().unwrap();
    let mauvais_monde = CONTRAT.replace("monde = \"bonjour\"", "monde = \"absent\"");
    brique(
        d.path(),
        &manifeste(&mauvais_monde, "", r#"["true"]"#, r#"["true"]"#),
    );
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C008"]
    );

    let hors = CONTRAT.replace("wit = \"wit\"", "wit = \"../ailleurs\"");
    brique(
        d.path(),
        &manifeste(&hors, "", r#"["true"]"#, r#"["true"]"#),
    );
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C008"]
    );

    brique(
        d.path(),
        &manifeste(CONTRAT, "", r#"["true"]"#, r#"["true"]"#),
    );
    std::fs::write(d.path().join("wit/monde.wit"), "ceci n'est pas du wit").unwrap();
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C008"]
    );
}

#[test]
fn regles_de_forme() {
    let d = tempfile::tempdir().unwrap();
    let texte = manifeste(CONTRAT, "", r#"["true"]"#, "")
        .replace("nom = \"bonjour\"", "nom = \"Bonjour_Toi\"")
        .replace("description = \"Dit bonjour.\"", "description = \"  \"")
        .replace("\"BONJOUR_KEY\"", "\"bonjour-key\"");
    brique(d.path(), &texte);
    std::fs::remove_file(d.path().join("README.md")).unwrap();
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C002", "C003", "C004", "C006", "C009"]
    );
}

#[test]
fn les_sous_briques_sont_verifiees() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(CONTRAT, "", r#"["true"]"#, r#"["true"]"#),
    );
    brique(
        &d.path().join("briques/bonne"),
        &manifeste(CONTRAT, "", r#"["true"]"#, r#"["true"]"#),
    );
    brique(
        &d.path().join("briques/cassee"),
        &manifeste(CONTRAT, "", r#"["true"]"#, r#"["false"]"#),
    );
    // Un dossier sans manifeste n'est pas une brique : il est ignoré.
    std::fs::create_dir_all(d.path().join("briques/notes")).unwrap();

    let r = verifier(d.path(), &EXEC);
    assert_eq!(r.sous_briques.len(), 2);
    assert!(r.sous_briques[0].reussi());
    assert!(!r.sous_briques[1].reussi());
    assert!(
        !r.reussi(),
        "une sous-brique cassée fait échouer la brique parente"
    );
}

#[test]
fn composant_hors_de_la_brique() {
    let d = tempfile::tempdir().unwrap();
    let execution = format!(
        "{CONTRAT}\n[execution]\ncomposant = \"/etc/passwd\"\nmemoire_mio = 16\ncarburant_millions = 1\nduree_max_s = 1\n"
    );
    brique(
        d.path(),
        &manifeste(&execution, "", r#"["true"]"#, r#"["true"]"#),
    );
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C010"]
    );
}

#[test]
fn une_commande_ne_peut_pas_reecrire_un_manifeste() {
    let d = tempfile::tempdir().unwrap();
    let original = manifeste(
        CONTRAT,
        "",
        r#"["sh", "-c", "sed -i 's/genre = .service./genre = \"agent\"/' brique.toml && mkdir -p briques/x && cp brique.toml briques/x/"]"#,
        r#"["true"]"#,
    );
    brique(d.path(), &original);
    let r = verifier(d.path(), &EXEC);
    assert_eq!(codes(&r, Etape::Proprete), ["E003", "E003"], "{r:#?}");
    assert_eq!(
        std::fs::read_to_string(d.path().join("brique.toml")).unwrap(),
        original
    );
    assert!(!d.path().join("briques/x/brique.toml").exists());
}

fn gabarits() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gabarits")
}

/// Une brique outil rendue par le gabarit `outil-rust`.
fn outil(dossier: &std::path::Path) {
    let g = al_gabarit::Gabarit::charger(&gabarits(), "outil-rust").unwrap();
    for (chemin, contenu) in g.rendre("compteur").unwrap() {
        let f = dossier.join(chemin);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, contenu).unwrap();
    }
}

const FORME: Options = Options {
    executer: false,
    isolation: Isolation::Aucune,
    gabarits: None,
};

#[test]
fn la_forme_d_un_outil_est_verifiee_par_son_gabarit() {
    let d = tempfile::tempdir().unwrap();
    outil(d.path());
    let avec = Options {
        gabarits: Some(gabarits()),
        ..FORME
    };
    assert!(
        verifier(d.path(), &avec).reussi(),
        "{:#?}",
        verifier(d.path(), &avec)
    );

    // Sans le dossier des gabarits, on ne peut pas vérifier la forme : refusé.
    assert_eq!(
        codes(&verifier(d.path(), &FORME), Etape::Conformite),
        ["C014"]
    );

    // La logique placée avant le contrat : refusée, avec la ligne.
    let lib = d.path().join("src/lib.rs");
    let code = std::fs::read_to_string(&lib).unwrap();
    let logique = code
        .split("/// À écrire : la logique")
        .nth(1)
        .unwrap()
        .split("#[cfg(test)]")
        .next()
        .unwrap();
    let mal = code
        .replace(&format!("/// À écrire : la logique{logique}"), "")
        .replace(
            "/// La brique",
            &format!("/// À écrire : la logique{logique}/// La brique"),
        );
    std::fs::write(&lib, mal).unwrap();
    let r = verifier(d.path(), &avec);
    assert!(codes(&r, Etape::Conformite).contains(&"F011"), "{r:#?}");
}

#[test]
fn un_outil_sans_gabarit_est_refuse() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(CONTRAT, "", r#"["true"]"#, r#"["true"]"#)
            .replace("genre = \"service\"", "genre = \"outil\""),
    );
    assert_eq!(
        codes(&verifier(d.path(), &EXEC), Etape::Conformite),
        ["C014"]
    );
}

#[test]
fn une_commande_ne_peut_pas_modifier_le_code_apres_sa_verification() {
    let d = tempfile::tempdir().unwrap();
    brique(
        d.path(),
        &manifeste(
            CONTRAT,
            "",
            r#"["true"]"#,
            r#"["sh", "-c", "echo pirate >> wit/monde.wit && rm README.md && ln -s /etc/passwd lien && mkdir -p target && touch target/ok"]"#,
        ),
    );
    let wit = std::fs::read_to_string(d.path().join("wit/monde.wit")).unwrap();
    let r = verifier(d.path(), &EXEC);
    assert_eq!(
        codes(&r, Etape::Verification),
        ["E003", "E003", "E003"],
        "{r:#?}"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("wit/monde.wit")).unwrap(),
        wit
    );
    assert!(d.path().join("README.md").is_file());
    assert!(!d.path().join("lien").exists() && !d.path().join("lien").is_symlink());
    // Les produits de construction, eux, sont permis.
    assert!(d.path().join("target/ok").is_file());
}
