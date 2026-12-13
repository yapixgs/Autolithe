//! Règles de structure du code Rust, lues dans l'arbre syntaxique (Tree-sitter).
//!
//! Jeu `rust-outil` : `src/lib.rs` d'une brique outil suit cet ordre exact.
//!
//! 1. **en-tête** : `//!` une phrase qui dit ce que fait la brique ;
//! 2. **contrat** : `wit_bindgen::generate!({ world: "<nom>", path: "wit" });` ;
//! 3. **imports** : les `use` ;
//! 4. **types** : structures, énumérations, alias, constantes, traits et leurs
//!    `impl`, chacun documenté par `///` ;
//! 5. **brique** : `struct Brique;` ;
//! 6. **implémentation** : `impl Guest for Brique`, dont chaque fonction ne fait
//!    qu'appeler la fonction de logique correspondante ;
//! 7. **export** : `export!(Brique);` ;
//! 8. **logique** : les fonctions, chacune documentée par `///` ;
//! 9. **tests** : `#[cfg(test)] mod tests`, avec au moins un `#[test]`.
//!
//! Interdits partout : `unsafe`, `extern`, macros définies, attributs qui font
//! taire les contrôles (`allow`, `expect`), accès au système (`std::process`,
//! `std::net`, `std::env`, `std::fs`, `std::os`), inclusion de fichiers.

use tree_sitter::{Node, Parser};

use crate::{Ecart, ecart};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Entete,
    Contrat,
    Imports,
    Types,
    Brique,
    Implementation,
    Export,
    Logique,
    Tests,
}

impl Section {
    fn nom(self) -> &'static str {
        match self {
            Section::Entete => "en-tête (//!)",
            Section::Contrat => "contrat (wit_bindgen::generate!)",
            Section::Imports => "imports (use)",
            Section::Types => "types",
            Section::Brique => "struct Brique;",
            Section::Implementation => "impl Guest for Brique",
            Section::Export => "export!(Brique)",
            Section::Logique => "logique (fonctions)",
            Section::Tests => "tests",
        }
    }
}

/// Sections présentes exactement une fois.
const UNIQUES: &[Section] = &[
    Section::Contrat,
    Section::Brique,
    Section::Implementation,
    Section::Export,
    Section::Tests,
];

/// Modules du système : interdits après `::`, quel que soit le chemin
/// (`std::fs`, `core::arch`, un alias `s::fs`…), y compris dans les macros.
const MODULES_INTERDITS: &[&str] = &[
    "fs",
    "net",
    "process",
    "env",
    "os",
    "ffi",
    "arch",
    "intrinsics",
];
/// Macros interdites, n'importe où.
const MACROS_INTERDITES: &[&str] = &[
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
    "asm",
    "global_asm",
    "naked_asm",
];
/// Mots interdits, n'importe où.
const MOTS_INTERDITS: &[&str] = &["unsafe", "extern"];
/// Attributs interdits, y compris dans `cfg_attr`.
const ATTRIBUTS_INTERDITS: &[&str] = &[
    "allow",
    "expect",
    "warn",
    "deny",
    "no_mangle",
    "export_name",
    "link",
    "link_name",
    "link_section",
    "used",
    "path",
    "unsafe",
];
/// Taille maximale d'un fichier vérifié.
const TAILLE_MAX: usize = 256 * 1024;
/// Profondeur maximale de l'arbre syntaxique.
const PROFONDEUR_MAX: usize = 256;

/// Ce qui distingue les jeux de règles Rust.
#[derive(Clone, Copy)]
struct Regles {
    /// Le contrat est un `wit_bindgen::generate!` propre à la brique (outil) ;
    /// sinon, la brique suit un monde standard (web : `wasi:http/proxy`).
    contrat: bool,
    /// La macro d'export attendue.
    export: &'static str,
    /// Modules interdits en plus des modules système communs.
    modules_interdits: &'static [&'static str],
}

const OUTIL: Regles = Regles {
    contrat: true,
    export: "export",
    modules_interdits: &[],
};

/// Une brique web ne parle qu'HTTP entrant : ni fichiers, ni sockets, ni
/// requêtes sortantes, ni environnement, même par les liaisons `wasi`.
const WEB: Regles = Regles {
    contrat: false,
    export: "wasi::http::proxy::export",
    modules_interdits: &[
        "filesystem",
        "sockets",
        "outgoing_handler",
        "environment",
        "exit",
    ],
};

struct Lecture<'a> {
    regles: Regles,
    source: &'a str,
    fichier: &'a str,
    ecarts: Vec<Ecart>,
}

impl Lecture<'_> {
    fn texte(&self, n: Node) -> &str {
        &self.source[n.byte_range()]
    }

    fn ligne(n: Node) -> usize {
        n.start_position().row + 1
    }

    fn signaler(&mut self, code: &'static str, n: Node, message: impl std::fmt::Display) {
        let message = format!("{}:{} : {message}", self.fichier, Self::ligne(n));
        self.ecarts.push(ecart(code, message));
    }
}

/// Vérifie `src/lib.rs` d'une brique outil nommée `nom`.
pub(crate) fn verifier_outil(source: &str, nom: &str, fichier: &str) -> Vec<Ecart> {
    verifier(OUTIL, source, nom, fichier)
}

/// Vérifie `src/lib.rs` d'une brique web nommée `nom` : même ordre que l'outil,
/// sans contrat propre (le monde est `wasi:http/proxy`), export par
/// `wasi::http::proxy::export!(Brique);`.
pub(crate) fn verifier_web(source: &str, nom: &str, fichier: &str) -> Vec<Ecart> {
    verifier(WEB, source, nom, fichier)
}

fn verifier(regles: Regles, source: &str, nom: &str, fichier: &str) -> Vec<Ecart> {
    if source.len() > TAILLE_MAX {
        return vec![ecart(
            "F010",
            format!("{fichier} : plus de {TAILLE_MAX} octets"),
        )];
    }
    let mut parseur = Parser::new();
    parseur
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("grammaire Rust compatible");
    let arbre = parseur.parse(source, None).expect("analyse sans délai");
    let racine = arbre.root_node();
    let mut l = Lecture {
        regles,
        source,
        fichier,
        ecarts: Vec::new(),
    };
    if racine.has_error() {
        l.signaler(
            "F010",
            trouver_erreur(racine).unwrap_or(racine),
            "le code ne s'analyse pas",
        );
        return l.ecarts;
    }
    if let Some(profond) = trop_profond(racine) {
        l.signaler(
            "F010",
            profond,
            format!("code imbriqué sur plus de {PROFONDEUR_MAX} niveaux"),
        );
        return l.ecarts;
    }
    interdits(&mut l, racine);
    sections(&mut l, racine, nom);
    l.ecarts
}

/// Tous les nœuds de l'arbre, en profondeur, sans récursion (un code très
/// imbriqué ne doit pas faire déborder la pile du noyau).
fn noeuds(racine: Node) -> Vec<(Node, usize)> {
    let mut tous = Vec::new();
    let mut c = racine.walk();
    let mut profondeur = 0;
    loop {
        tous.push((c.node(), profondeur));
        if c.goto_first_child() {
            profondeur += 1;
            continue;
        }
        loop {
            if c.goto_next_sibling() {
                break;
            }
            if !c.goto_parent() {
                return tous;
            }
            profondeur -= 1;
        }
    }
}

fn trouver_erreur(racine: Node) -> Option<Node> {
    noeuds(racine)
        .into_iter()
        .map(|(n, _)| n)
        .find(|n| n.is_error() || n.is_missing())
}

fn trop_profond(racine: Node) -> Option<Node> {
    noeuds(racine)
        .into_iter()
        .find(|(_, p)| *p > PROFONDEUR_MAX)
        .map(|(n, _)| n)
}

/// Les feuilles de l'arbre (les jetons), sans les commentaires, dans l'ordre.
/// Les arguments de macros sont des suites de jetons : on les voit aussi.
fn jetons(racine: Node) -> Vec<Node> {
    noeuds(racine)
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| {
            let dans_un_commentaire = n.kind().contains("comment")
                || n.parent().is_some_and(|p| p.kind().contains("comment"));
            n.child_count() == 0 && !dans_un_commentaire
        })
        .collect()
}

/// Les constructions interdites, n'importe où dans le fichier, arguments de
/// macros et modules de tests compris. Les règles portent sur les jetons, pas
/// sur le texte : les commentaires, espaces, alias et `r#` n'y changent rien.
fn interdits(l: &mut Lecture, racine: Node) {
    let jetons = jetons(racine);
    let texte = |n: &Node| l.texte(*n).trim_start_matches("r#").to_owned();
    let textes: Vec<String> = jetons.iter().map(texte).collect();
    for (i, n) in jetons.iter().enumerate() {
        let t = textes[i].as_str();
        let suivant = textes.get(i + 1).map(String::as_str);
        let precedent = i.checked_sub(1).map(|j| textes[j].as_str());
        let quoi = if MOTS_INTERDITS.contains(&t) {
            Some(format!("`{t}`"))
        } else if precedent == Some("::")
            && (MODULES_INTERDITS.contains(&t) || l.regles.modules_interdits.contains(&t))
        {
            Some(format!("accès au système `…::{t}`"))
        } else if suivant == Some("!") && MACROS_INTERDITES.contains(&t) {
            Some(format!("macro `{t}!`"))
        } else {
            None
        };
        if let Some(quoi) = quoi {
            l.signaler("F014", *n, format!("{quoi} interdit dans une brique"));
        }
    }
    for (n, _) in noeuds(racine) {
        let quoi = match n.kind() {
            "macro_definition" => Some("définition de macro".to_owned()),
            "inner_attribute_item" => Some("attribut de module `#![…]`".to_owned()),
            "use_wildcard" if l.texte(n) != "super::*" => Some("import global `*`".to_owned()),
            "attribute_item" => attribut_interdit(l, n),
            "use_declaration" => alias_de_racine(l, n),
            "mod_item" if !est_module_de_tests(l, n) => {
                Some("module (seul `#[cfg(test)] mod tests` est permis)".to_owned())
            }
            _ => None,
        };
        if let Some(quoi) = quoi {
            l.signaler("F014", n, format!("{quoi} interdit dans une brique"));
        }
    }
}

/// Un attribut interdit, même enveloppé dans `cfg_attr`.
fn attribut_interdit(l: &Lecture, n: Node) -> Option<String> {
    jetons(n)
        .iter()
        .map(|j| l.texte(*j).trim_start_matches("r#"))
        .find(|t| ATTRIBUTS_INTERDITS.contains(t))
        .map(|t| format!("attribut `{t}`"))
}

/// `use std;`, `use std as s;`, `use std::{self as s}` : une racine de la
/// bibliothèque standard renommée ou importée telle quelle échapperait aux
/// règles sur les chemins.
fn alias_de_racine(l: &Lecture, n: Node) -> Option<String> {
    let t: Vec<String> = jetons(n)
        .iter()
        .map(|j| l.texte(*j).trim_start_matches("r#").to_owned())
        .collect();
    // Dans un `use`, un module du système est interdit où qu'il soit : `std::{fs, …}`.
    if let Some(m) = t.iter().find(|x| {
        MODULES_INTERDITS.contains(&x.as_str()) || l.regles.modules_interdits.contains(&x.as_str())
    }) {
        return Some(format!("import du module système `{m}`"));
    }
    let racine = t
        .iter()
        .position(|x| x == "std" || x == "core" || x == "alloc")?;
    let suite = t.get(racine + 1).map(String::as_str);
    let renomme_self = t.windows(2).any(|w| w[0] == "self" && w[1] == "as");
    (matches!(suite, Some(";" | "as" | ",")) || renomme_self)
        .then(|| format!("import de la racine `{}`", t[racine]))
}

/// `#[cfg(test)] mod tests { … }` au niveau du fichier.
fn est_module_de_tests(l: &Lecture, n: Node) -> bool {
    n.parent().is_some_and(|p| p.kind() == "source_file")
        && n.child_by_field_name("name")
            .is_some_and(|x| l.texte(x) == "tests")
        && n.child_by_field_name("body").is_some()
}

/// La macro d'une instruction `macro!(…);` au niveau du fichier.
fn macro_de(n: Node) -> Option<Node> {
    match n.kind() {
        "macro_invocation" => Some(n),
        "expression_statement" => n.named_child(0).filter(|m| m.kind() == "macro_invocation"),
        _ => None,
    }
}

fn sans_espaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Ce qu'est un élément du niveau du fichier.
enum Classe {
    /// Un commentaire de documentation ou un attribut : il porte sur l'élément suivant.
    Marque,
    /// Un élément d'une section.
    Element(Option<Section>),
}

/// Un élément `macro!(…);` du niveau du fichier : le contrat, l'export, ou
/// rien d'autre.
fn classer_macro(l: &mut Lecture, n: Node, nom: &str) -> Option<Section> {
    match macro_de(n).map(|m| {
        let nom_macro = m
            .child_by_field_name("macro")
            .map_or(String::new(), |x| l.texte(x).to_owned());
        let arguments = m
            .named_child(
                u32::try_from(m.named_child_count().saturating_sub(1)).expect("peu d'enfants"),
            )
            .map_or(String::new(), |x| sans_espaces(l.texte(x)));
        (nom_macro, arguments)
    }) {
        Some((m, _)) if m == "wit_bindgen::generate" && !l.regles.contrat => {
            l.signaler(
                "F013",
                n,
                "cette brique suit un monde standard : pas de `wit_bindgen::generate!`",
            );
            None
        }
        Some((m, args)) if m == "wit_bindgen::generate" => {
            let attendu = format!("({{world:\"{nom}\",path:\"wit\"}})");
            if args != attendu {
                l.signaler("F013", n, format!("le contrat s'écrit `wit_bindgen::generate!({{ world: \"{nom}\", path: \"wit\" }});`"));
            }
            Some(Section::Contrat)
        }
        Some((m, args)) if m == l.regles.export => {
            if args != "(Brique)" {
                l.signaler(
                    "F013",
                    n,
                    format!("l'export s'écrit `{}!(Brique);`", l.regles.export),
                );
            }
            Some(Section::Export)
        }
        Some((m, _)) => {
            l.signaler(
                "F014",
                n,
                format!("macro `{m}!` interdite au niveau du fichier"),
            );
            None
        }
        None => {
            l.signaler("F014", n, format!("élément `{}` inattendu", n.kind()));
            None
        }
    }
}

/// Classe l'élément `n` et contrôle le contenu imposé de sa section.
fn classer(
    l: &mut Lecture,
    n: Node,
    nom: &str,
    doc: &mut bool,
    attributs: &mut Vec<String>,
) -> Classe {
    let texte = l.texte(n).to_owned();
    Classe::Element(match n.kind() {
        "line_comment" if texte.starts_with("//!") => Some(Section::Entete),
        // `///` et `/** */` documentent ; `////` et `/***` sont de simples commentaires.
        "line_comment" if texte.starts_with("///") && !texte.starts_with("////") => {
            *doc = true;
            return Classe::Marque;
        }
        "block_comment" if texte.starts_with("/**") && !texte.starts_with("/***") => {
            *doc = true;
            return Classe::Marque;
        }
        "line_comment" | "block_comment" => return Classe::Marque,
        "attribute_item" => {
            let a = sans_espaces(&texte);
            if a.starts_with("#[doc=") {
                *doc = true;
            }
            attributs.push(a);
            return Classe::Marque;
        }
        "use_declaration" => Some(Section::Imports),
        "struct_item"
            if n.child_by_field_name("name")
                .is_some_and(|x| l.texte(x) == "Brique") =>
        {
            if sans_espaces(&texte) != "structBrique;"
                || attributs.iter().any(|a| !a.starts_with("#[doc="))
            {
                l.signaler(
                    "F012",
                    n,
                    "la brique s'écrit exactement `struct Brique;`, sans attribut",
                );
            }
            Some(Section::Brique)
        }
        "struct_item" | "enum_item" | "type_item" | "const_item" | "trait_item" => {
            exiger_doc(l, n, *doc);
            Some(Section::Types)
        }
        "impl_item" => {
            // Le dernier segment du chemin : `crate::Brique` est `Brique`.
            let x = |champ| {
                n.child_by_field_name(champ).map(|x| {
                    l.texte(x)
                        .rsplit("::")
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                })
            };
            if x("trait").as_deref() == Some("Guest") && x("type").as_deref() == Some("Brique") {
                implementation_fine(l, n);
                Some(Section::Implementation)
            } else if x("type").as_deref() == Some("Brique") {
                l.signaler("F012", n, "`Brique` n'implémente que `Guest`");
                None
            } else {
                Some(Section::Types)
            }
        }
        "function_item" => {
            exiger_doc(l, n, *doc);
            Some(Section::Logique)
        }
        "mod_item" => {
            let est_tests = n
                .child_by_field_name("name")
                .is_some_and(|x| l.texte(x) == "tests");
            if est_tests && attributs.as_slice() == ["#[cfg(test)]"] {
                if !contient_un_test(l, n) {
                    l.signaler(
                        "F012",
                        n,
                        "le module `tests` contient au moins un `#[test]`",
                    );
                }
                Some(Section::Tests)
            } else {
                l.signaler(
                    "F014",
                    n,
                    "seul `#[cfg(test)] mod tests` est permis comme module",
                );
                None
            }
        }
        _ => classer_macro(l, n, nom),
    })
}

/// L'ordre des sections et le contenu imposé de chacune.
fn sections(l: &mut Lecture, racine: Node, nom: &str) {
    let mut vues: Vec<Section> = Vec::new();
    let mut doc = false;
    let mut attributs: Vec<String> = Vec::new();
    let mut c = racine.walk();
    for n in racine.children(&mut c) {
        let Classe::Element(section) = classer(l, n, nom, &mut doc, &mut attributs) else {
            continue;
        };
        doc = false;
        attributs.clear();
        let Some(section) = section else { continue };
        if let Some(&avant) = vues.iter().max()
            && section < avant
        {
            l.signaler(
                "F011",
                n,
                format!("« {} » doit venir avant « {} »", section.nom(), avant.nom()),
            );
        }
        vues.push(section);
    }

    if vues.first() != Some(&Section::Entete) {
        l.signaler(
            "F012",
            racine,
            "le fichier commence par `//!` : une phrase qui dit ce que fait la brique",
        );
    }
    let avec_contrat = l.regles.contrat;
    for unique in UNIQUES
        .iter()
        .filter(|u| avec_contrat || **u != Section::Contrat)
    {
        match vues.iter().filter(|v| *v == unique).count() {
            1 => {}
            0 => l.signaler("F012", racine, format!("« {} » manque", unique.nom())),
            _ => l.signaler(
                "F012",
                racine,
                format!("« {} » apparaît plusieurs fois", unique.nom()),
            ),
        }
    }
}

fn exiger_doc(l: &mut Lecture, n: Node, doc: bool) {
    if !doc {
        let nom = n
            .child_by_field_name("name")
            .map_or(String::new(), |x| l.texte(x).to_owned());
        l.signaler("F015", n, format!("`{nom}` doit être documenté par `///`"));
    }
}

/// Chaque fonction de `impl Guest for Brique` ne fait qu'appeler une fonction
/// de logique : le contrat et la logique restent séparés.
/// Le module contient au moins une fonction marquée `#[test]` (un vrai
/// attribut, pas un texte dans une chaîne).
fn contient_un_test(l: &Lecture, module: Node) -> bool {
    let Some(corps) = module.child_by_field_name("body") else {
        return false;
    };
    let mut c = corps.walk();
    let enfants: Vec<Node> = corps.named_children(&mut c).collect();
    enfants.windows(2).any(|w| {
        w[0].kind() == "attribute_item"
            && sans_espaces(l.texte(w[0])) == "#[test]"
            && w[1].kind() == "function_item"
    })
}

/// Un argument de délégation : un nom, `&nom`, `nom.champ`, un littéral.
fn argument_simple(n: Node) -> bool {
    match n.kind() {
        "identifier" | "self" | "scoped_identifier" | "integer_literal" | "string_literal"
        | "boolean_literal" => true,
        "reference_expression" => n
            .child_by_field_name("value")
            .is_some_and(|v| argument_simple(v)),
        "field_expression" => n
            .child_by_field_name("value")
            .is_some_and(|v| argument_simple(v)),
        _ => false,
    }
}

fn implementation_fine(l: &mut Lecture, n: Node) {
    let Some(corps) = n.child_by_field_name("body") else {
        return;
    };
    let mut c = corps.walk();
    for f in corps
        .named_children(&mut c)
        .filter(|f| f.kind() == "function_item")
    {
        let nom = f
            .child_by_field_name("name")
            .map_or(String::new(), |x| l.texte(x).to_owned());
        let Some(bloc) = f.child_by_field_name("body") else {
            continue;
        };
        let mut cb = bloc.walk();
        let instructions: Vec<Node> = bloc
            .named_children(&mut cb)
            .filter(|x| !x.kind().ends_with("comment"))
            .collect();
        let delegue = match instructions.as_slice() {
            [seule] => {
                let expr = if seule.kind() == "expression_statement" {
                    seule.named_child(0)
                } else {
                    Some(*seule)
                };
                expr.is_some_and(|e| {
                    e.kind() == "call_expression"
                        && e.child_by_field_name("function")
                            .is_some_and(|f| f.kind() == "identifier")
                        && e.child_by_field_name("arguments").is_some_and(|a| {
                            let mut ca = a.walk();
                            a.named_children(&mut ca).all(|x| argument_simple(x))
                        })
                })
            }
            _ => false,
        };
        if !delegue {
            l.signaler(
                "F016",
                f,
                format!("`{nom}` ne fait qu'appeler sa fonction de logique : `{nom}(arguments)`, avec de simples noms, `&nom` ou `nom.champ`"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BON: &str = r#"//! salut : dit bonjour.

wit_bindgen::generate!({ world: "salut", path: "wit" });

use std::fmt::Write as _;

/// Une politesse.
#[derive(Debug, Clone, Copy)]
enum Ton {
    Poli,
}

/// La brique.
struct Brique;

impl Guest for Brique {
    fn saluer(qui: String) -> Result<String, String> {
        saluer(&qui, Ton::Poli)
    }
}

export!(Brique);

/// Salue quelqu'un.
fn saluer(qui: &str, _ton: Ton) -> Result<String, String> {
    let mut s = String::new();
    write!(s, "Bonjour {qui}").map_err(|e| e.to_string())?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salue() {
        assert!(saluer("a", Ton::Poli).is_ok());
    }
}
"#;

    fn codes(source: &str) -> Vec<&'static str> {
        verifier_outil(source, "salut", "src/lib.rs")
            .into_iter()
            .map(|e| e.code)
            .collect()
    }

    #[test]
    fn un_code_bien_range_passe() {
        assert_eq!(verifier_outil(BON, "salut", "src/lib.rs"), vec![]);
    }

    #[test]
    fn le_modele_du_gabarit_passe() {
        let modele = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../gabarits/outil-rust/modele/src/lib.rs"
        ))
        .unwrap()
        .replace("{nom}", "salut");
        assert_eq!(verifier_outil(&modele, "salut", "src/lib.rs"), vec![]);
    }

    #[test]
    fn l_ordre_des_sections() {
        // La logique avant l'implémentation du contrat.
        let mal = BON.replace(
            "/// Salue quelqu'un.\nfn saluer(qui: &str, _ton: Ton) -> Result<String, String> {\n    let mut s = String::new();\n    write!(s, \"Bonjour {qui}\").map_err(|e| e.to_string())?;\n    Ok(s)\n}\n\n",
            "",
        );
        let mal = mal.replace(
            "/// La brique.\nstruct Brique;",
            "/// Salue quelqu'un.\nfn saluer(qui: &str, _ton: Ton) -> Result<String, String> {\n    Ok(format!(\"{qui}\"))\n}\n\n/// La brique.\nstruct Brique;",
        );
        assert_eq!(codes(&mal), ["F011", "F011", "F011"]);
    }

    #[test]
    fn elements_imposes() {
        assert_eq!(
            codes(&BON.replace("//! salut : dit bonjour.\n", "")),
            ["F012"]
        );
        assert_eq!(
            codes(&BON.replace("world: \"salut\"", "world: \"autre\"")),
            ["F013"]
        );
        assert_eq!(codes(&BON.replace("export!(Brique);", "")), ["F012"]);
        assert_eq!(
            codes(&BON.replace("struct Brique;", "struct Brique { x: u8 }")),
            ["F012"]
        );
        assert_eq!(codes(&BON.replace("#[test]\n", "")), ["F012"]);
    }

    #[test]
    fn documentation_obligatoire() {
        assert_eq!(codes(&BON.replace("/// Salue quelqu'un.\n", "")), ["F015"]);
        assert_eq!(codes(&BON.replace("/// Une politesse.\n", "")), ["F015"]);
    }

    #[test]
    fn le_contrat_ne_fait_que_deleguer() {
        let epais = BON.replace(
            "        saluer(&qui, Ton::Poli)\n",
            "        let x = qui.trim();\n        saluer(x, Ton::Poli)\n",
        );
        assert_eq!(codes(&epais), ["F016"]);
    }

    #[test]
    fn constructions_interdites() {
        let cas = [
            ("use std::fmt::Write as _;", "use std::process::Command;"),
            (
                "use std::fmt::Write as _;",
                "use std::{fs, fmt::Write as _};",
            ),
            (
                "    Ok(s)\n",
                "    unsafe { core::hint::unreachable_unchecked() };\n    Ok(s)\n",
            ),
            ("#[derive(Debug, Clone, Copy)]", "#[allow(dead_code)]"),
            (
                "    Ok(s)\n",
                "    let _ = include_str!(\"/etc/passwd\");\n    Ok(s)\n",
            ),
            (
                "    Ok(s)\n",
                "    let _ = std::env::var(\"CLE\");\n    Ok(s)\n",
            ),
        ];
        for (avant, apres) in cas {
            let c = codes(&BON.replacen(avant, apres, 1));
            assert!(c.contains(&"F014"), "{apres} : {c:?}");
        }
        assert_eq!(
            codes(&format!("#![allow(unused)]\n{BON}")).first(),
            Some(&"F014")
        );
    }

    /// Les contournements trouvés en relecture : chacun doit être refusé.
    #[test]
    fn contournements_refuses() {
        let cas = [
            (
                "    Ok(s)\n",
                "    #[path = \"../README.md\"]\n    mod cache;\n    Ok(s)\n",
            ),
            ("use std::fmt::Write as _;", "use std::*;"),
            ("use std::fmt::Write as _;", "use std as s;"),
            ("use std::fmt::Write as _;", "use std::{self as s};"),
            (
                "    Ok(s)\n",
                "    let _ = std::/*x*/fs::read(\"/etc/passwd\");\n    Ok(s)\n",
            ),
            (
                "    Ok(s)\n",
                "    let _ = vec![std::fs::read(\"/etc/passwd\")];\n    Ok(s)\n",
            ),
            (
                "    Ok(s)\n",
                "    let _ = format!(\"{:?}\", std::process::Command::new(\"sh\").output());\n    Ok(s)\n",
            ),
            (
                "    Ok(s)\n",
                "    let _ = vec![include_str!(\"/etc/passwd\")];\n    Ok(s)\n",
            ),
            (
                "    Ok(s)\n",
                "    let _ = r#include_str!(\"/etc/hostname\");\n    Ok(s)\n",
            ),
            ("#[derive(Debug, Clone, Copy)]", "# [allow(unused)]"),
            (
                "#[derive(Debug, Clone, Copy)]",
                "#[cfg_attr(all(), allow(unused))]",
            ),
            (
                "#[derive(Debug, Clone, Copy)]",
                "#[cfg_attr(all(), unsafe(no_mangle))]",
            ),
            (
                "/// Une politesse.",
                "unsafe impl Send for Ton {}\n\n/// Une politesse.",
            ),
            (
                "    Ok(s)\n",
                "    let _ = core::arch::x86_64::_rdtsc;\n    Ok(s)\n",
            ),
        ];
        for (avant, apres) in cas {
            let code = BON.replacen(avant, apres, 1);
            assert_ne!(code, BON, "{apres}");
            let c = codes(&code);
            assert!(c.contains(&"F014"), "{apres} : {c:?}");
        }
    }

    #[test]
    fn la_brique_et_ses_tests_ne_se_detournent_pas() {
        assert!(
            codes(&BON.replace("struct Brique;", "#[derive(Clone)]\nstruct Brique;"))
                .contains(&"F012")
        );
        assert!(
            codes(&BON.replace(
                "#[cfg(test)]\nmod tests",
                "#[cfg(test)]\n#[cfg(any())]\nmod tests"
            ))
            .contains(&"F014")
        );
        let faux_test = BON.replace(
            "    #[test]\n    fn salue()",
            "    // #[test]\n    fn salue()",
        );
        assert_eq!(codes(&faux_test), ["F012"]);
        let epais = BON.replace(
            "saluer(&qui, Ton::Poli)",
            "saluer(&{ qui.repeat(2) }, Ton::Poli)",
        );
        assert_eq!(codes(&epais), ["F016"]);
        let fermeture = BON.replace(
            "        saluer(&qui, Ton::Poli)\n",
            "        (|| saluer(&qui, Ton::Poli))()\n",
        );
        assert_eq!(codes(&fermeture), ["F016"]);
    }

    #[test]
    fn autres_formes_de_documentation() {
        assert_eq!(
            codes(&BON.replace("/// Salue quelqu'un.", "/** Salue quelqu'un. */")),
            Vec::<&str>::new()
        );
        assert_eq!(
            codes(&BON.replace("/// Salue quelqu'un.", "#[doc = \"Salue quelqu'un.\"]")),
            Vec::<&str>::new()
        );
        assert_eq!(
            codes(&BON.replace("/// Salue quelqu'un.", "//// Salue quelqu'un.")),
            ["F015"]
        );
    }

    #[test]
    fn un_code_trop_imbrique_ne_fait_pas_tomber_le_noyau() {
        let profond = format!("{}1{}", "[".repeat(20_000), "]".repeat(20_000));
        let code = BON.replace(
            "    Ok(s)\n",
            &format!("    let _ = {profond};\n    Ok(s)\n"),
        );
        assert_eq!(codes(&code), ["F010"]);
    }

    fn modele_web() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../gabarits/web-rust/modele/src/lib.rs"
        ))
        .unwrap()
        .replace("{nom}", "site")
    }

    fn codes_web(source: &str) -> Vec<&'static str> {
        verifier_web(source, "site", "src/lib.rs")
            .into_iter()
            .map(|e| e.code)
            .collect()
    }

    #[test]
    fn le_modele_web_passe_et_les_regles_web_s_appliquent() {
        let bon = modele_web();
        assert_eq!(verifier_web(&bon, "site", "src/lib.rs"), vec![]);
        // Pas de contrat propre : le monde est wasi:http/proxy.
        let avec_contrat = bon.replace(
            "use wasi::http::types",
            "wit_bindgen::generate!({ world: \"site\", path: \"wit\" });\n\nuse wasi::http::types",
        );
        assert!(codes_web(&avec_contrat).contains(&"F013"));
        // L'export web est imposé.
        assert!(
            codes_web(&bon.replace("wasi::http::proxy::export!(Brique);", "export!(Brique);"))
                .contains(&"F014")
        );
        // Ni fichiers, ni sockets, ni requêtes sortantes, même par les liaisons wasi.
        for interdit in [
            "wasi::filesystem::preopens::get_directories()",
            "wasi::sockets::instance_network::instance_network()",
            "wasi::http::outgoing_handler::handle",
        ] {
            let code = bon.replace(
                "    let chemin = ",
                &format!("    let _ = {interdit};\n    let chemin = "),
            );
            assert!(codes_web(&code).contains(&"F014"), "{interdit}");
        }
        // Les règles d'un outil refusent un code web (et inversement).
        assert_ne!(codes(&bon.replace("{nom}", "salut")), Vec::<&str>::new());
    }

    #[test]
    fn un_code_qui_ne_s_analyse_pas() {
        assert_eq!(codes("//! x\nfn ("), ["F010"]);
    }
}
