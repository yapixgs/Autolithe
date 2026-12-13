//! Étape 1 : la conformité, contrôlée par le noyau lui-même.

use std::path::Path;
use std::sync::LazyLock;

use al_core::{Genre, Manifest, Topic};
use regex::Regex;

use crate::Probleme;

static NOM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]*(-[a-z0-9]+)*$").unwrap());
static SECRET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]*(_[A-Z0-9]+)*$").unwrap());

/// Un nom de brique valide : kebab-case.
#[must_use]
pub fn nom_valide(nom: &str) -> bool {
    NOM.is_match(nom)
}

/// Fichiers obligatoires dans toute brique, en plus de `brique.toml`.
const FICHIERS_OBLIGATOIRES: &[&str] = &["README.md"];

fn probleme(code: &'static str, message: impl Into<String>) -> Probleme {
    Probleme {
        code,
        message: message.into(),
    }
}

/// Contrôle la conformité. Rend le manifeste s'il a pu être lu, même si
/// d'autres règles échouent, pour que le rapport porte le nom de la brique.
pub(crate) fn controler(
    chemin: &Path,
    gabarits: Option<&Path>,
) -> (Option<Manifest>, Vec<Probleme>) {
    let manifeste = match Manifest::charger(chemin) {
        Ok(m) => m,
        Err(e) => return (None, vec![probleme("C001", e.to_string())]),
    };
    let mut problemes = Vec::new();

    let identite = &manifeste.brique;
    if !nom_valide(&identite.nom) {
        problemes.push(probleme(
            "C002",
            format!(
                "nom `{}` : attendu en kebab-case (`mon-outil`)",
                identite.nom
            ),
        ));
    }
    if identite.description.trim().is_empty() {
        problemes.push(probleme("C003", "description vide"));
    }
    for fichier in FICHIERS_OBLIGATOIRES {
        if !chemin.join(fichier).is_file() {
            problemes.push(probleme(
                "C004",
                format!("fichier obligatoire absent : {fichier}"),
            ));
        }
    }

    for topic in &manifeste.topics.publie {
        if let Err(e) = Topic::publie(topic) {
            problemes.push(probleme("C005", format!("topics.publie : {e}")));
        }
    }
    for topic in &manifeste.topics.ecoute {
        if let Err(e) = Topic::motif(topic) {
            problemes.push(probleme("C005", format!("topics.ecoute : {e}")));
        }
    }

    for secret in &manifeste.droits.secrets {
        if !SECRET.is_match(secret) {
            problemes.push(probleme(
                "C006",
                format!("secret `{secret}` : une référence s'écrit en MAJUSCULES_SOULIGNEES"),
            ));
        }
    }

    match (&manifeste.contrat, identite.genre) {
        // Une brique web suit le contrat standard `wasi:http/proxy`.
        (None, Genre::Noyau | Genre::Agent | Genre::Web) => {}
        (None, genre) => problemes.push(probleme(
            "C007",
            format!("une brique de genre `{genre}` doit déclarer un [contrat] WIT"),
        )),
        (Some(contrat), _) => problemes.extend(controler_wit(chemin, &contrat.wit, &contrat.monde)),
    }

    if let Some(execution) = &manifeste.execution
        && !reste_dans_la_brique(&execution.composant)
    {
        problemes.push(probleme(
            "C010",
            format!(
                "execution.composant `{}` doit rester dans la brique",
                execution.composant.display()
            ),
        ));
    }

    match (&manifeste.harnais, identite.genre) {
        (Some(harnais), Genre::Agent) => problemes.extend(controler_harnais(chemin, harnais)),
        (None, Genre::Agent) => problemes.push(probleme(
            "C012",
            "une brique de genre `agent` doit déclarer un [harnais]",
        )),
        (Some(_), genre) => problemes.push(probleme(
            "C012",
            format!("seule une brique de genre `agent` a un [harnais], pas `{genre}`"),
        )),
        (None, _) => {}
    }

    problemes.extend(controler_gabarit(chemin, &manifeste, gabarits));

    let sans_code = identite.genre == Genre::Agent;
    if !sans_code
        && (manifeste.etapes.proprete.is_empty() || manifeste.etapes.verification.is_empty())
    {
        problemes.push(probleme(
            "C009",
            "etapes.proprete et etapes.verification doivent chacune lister au moins une commande",
        ));
    }
    if manifeste.etapes.environnement.trim().is_empty() {
        problemes.push(probleme("C011", "etapes.environnement : image OCI vide"));
    }
    if manifeste
        .etapes
        .preparation
        .iter()
        .chain(&manifeste.etapes.proprete)
        .chain(&manifeste.etapes.verification)
        .any(Vec::is_empty)
    {
        problemes.push(probleme("C009", "une commande d'étape est un tableau vide"));
    }

    (Some(manifeste), problemes)
}

/// Genres dont la forme est fixée par un gabarit.
const GENRES_A_GABARIT: &[Genre] = &[Genre::Outil, Genre::Web];

/// La forme de la brique : son gabarit, s'il en faut un, et le respect de ce
/// gabarit (fichiers, parties imposées du manifeste, structure du code).
fn controler_gabarit(
    chemin: &Path,
    manifeste: &Manifest,
    gabarits: Option<&Path>,
) -> Vec<Probleme> {
    let genre = manifeste.brique.genre;
    let Some(nom) = &manifeste.brique.gabarit else {
        return if GENRES_A_GABARIT.contains(&genre) {
            vec![probleme(
                "C014",
                format!("une brique de genre `{genre}` déclare son `gabarit`"),
            )]
        } else {
            vec![]
        };
    };
    let Some(gabarits) = gabarits else {
        return vec![probleme(
            "C014",
            format!("gabarit `{nom}` : dossier des gabarits du noyau introuvable"),
        )];
    };
    match al_gabarit::Gabarit::charger(gabarits, nom) {
        Err(e) => vec![probleme("C014", e)],
        Ok(g) => g
            .verifier(chemin, manifeste)
            .into_iter()
            .map(|e| Probleme {
                code: e.code,
                message: e.message,
            })
            .collect(),
    }
}

/// Les consignes et le schéma de sortie existent dans la brique ; le schéma est
/// un schéma JSON valide.
fn controler_harnais(chemin: &Path, harnais: &al_core::Harnais) -> Vec<Probleme> {
    let mut problemes = Vec::new();
    for (champ, fichier) in [
        ("consignes", &harnais.consignes),
        ("sortie", &harnais.sortie),
    ] {
        if !reste_dans_la_brique(fichier) || !chemin.join(fichier).is_file() {
            problemes.push(probleme(
                "C013",
                format!(
                    "harnais.{champ} `{}` introuvable dans la brique",
                    fichier.display()
                ),
            ));
        }
    }
    if problemes.is_empty() {
        let texte = std::fs::read_to_string(chemin.join(&harnais.sortie)).unwrap_or_default();
        match serde_json::from_str::<serde_json::Value>(&texte) {
            Err(e) => problemes.push(probleme(
                "C013",
                format!("harnais.sortie : JSON invalide : {e}"),
            )),
            Ok(schema) => {
                if let Err(e) = jsonschema::meta::validate(&schema) {
                    problemes.push(probleme(
                        "C013",
                        format!("harnais.sortie : schéma invalide : {e}"),
                    ));
                }
            }
        }
    }
    for motif in &harnais.outils {
        if !motif_outil_valide(motif) {
            problemes.push(probleme(
                "C013",
                format!(
                    "harnais.outils : motif `{motif}` invalide (nom exact, `<brique>__*` ou `*__*`)"
                ),
            ));
        }
    }
    if harnais.tours_max == 0 {
        problemes.push(probleme("C013", "harnais.tours_max doit être au moins 1"));
    }
    problemes
}

/// Un motif d'outil : un nom exact (`brique_lire_fichier`, `bonjour__saluer`),
/// `<brique>__*` ou `*__*`.
#[must_use]
pub fn motif_outil_valide(motif: &str) -> bool {
    static EXACT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_-]*$").unwrap());
    match motif.strip_suffix("__*") {
        Some("*") => true,
        Some(brique) => nom_valide(brique),
        None => EXACT.is_match(motif),
    }
}

/// Un chemin relatif qui ne remonte pas au-dessus de la brique.
fn reste_dans_la_brique(chemin: &Path) -> bool {
    !chemin.is_absolute()
        && !chemin
            .components()
            .any(|c| c == std::path::Component::ParentDir)
}

/// Le contrat WIT existe, reste dans la brique, se lit et contient le monde.
fn controler_wit(chemin: &Path, wit: &Path, monde: &str) -> Vec<Probleme> {
    if wit.is_absolute()
        || wit
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return vec![probleme(
            "C008",
            format!("contrat.wit `{}` doit rester dans la brique", wit.display()),
        )];
    }
    let complet = chemin.join(wit);
    if !complet.exists() {
        return vec![probleme(
            "C008",
            format!("contrat.wit `{}` introuvable", wit.display()),
        )];
    }
    let mut resolve = wit_parser::Resolve::default();
    let paquet = match resolve.push_path(&complet) {
        Ok((paquet, _)) => paquet,
        Err(e) => return vec![probleme("C008", format!("contrat WIT illisible : {e:#}"))],
    };
    match resolve.select_world(&[paquet], Some(monde)) {
        Ok(_) => vec![],
        Err(e) => vec![probleme("C008", format!("monde `{monde}` : {e:#}"))],
    }
}
