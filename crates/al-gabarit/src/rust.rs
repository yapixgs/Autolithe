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
            Section::Export => "export!(Brique);",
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

const CHEMINS_INTERDITS: &[&str] = &["std::process", "std::net", "std::env", "std::fs", "std::os"];
const MACROS_INTERDITES: &[&str] = &[
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
    "asm",
    "global_asm",
];
const ATTRIBUTS_INTERDITS: &[&str] = &[
    "allow",
    "expect",
    "no_mangle",
    "export_name",
    "link",
    "unsafe",
];

struct Lecture<'a> {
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
    let mut parseur = Parser::new();
    parseur
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("grammaire Rust compatible");
    let arbre = parseur.parse(source, None).expect("analyse sans délai");
    let racine = arbre.root_node();
    let mut l = Lecture {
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
    interdits(&mut l, racine);
    sections(&mut l, racine, nom);
    l.ecarts
}

fn trouver_erreur(n: Node) -> Option<Node> {
    if n.is_error() || n.is_missing() {
        return Some(n);
    }
    let mut c = n.walk();
    n.children(&mut c).find_map(trouver_erreur)
}

/// Les constructions interdites, n'importe où dans le fichier.
fn interdits(l: &mut Lecture, n: Node) {
    let interdit = match n.kind() {
        "unsafe_block" => Some("bloc `unsafe`".to_owned()),
        "function_modifiers" if l.texte(n).contains("unsafe") || l.texte(n).contains("extern") => {
            Some(format!("modificateur `{}`", l.texte(n)))
        }
        "foreign_mod_item" | "extern_crate_declaration" => Some("`extern`".to_owned()),
        "macro_definition" => Some("définition de macro".to_owned()),
        "inner_attribute_item" => Some(format!("attribut de module `{}`", l.texte(n))),
        "attribute_item" => {
            let texte = l.texte(n);
            let nom = texte
                .trim_start_matches("#[")
                .split(['(', ']', '='])
                .next()
                .unwrap_or("")
                .trim();
            ATTRIBUTS_INTERDITS
                .contains(&nom)
                .then(|| format!("attribut `{texte}`"))
        }
        "scoped_identifier" | "scoped_use_list" | "use_declaration" => {
            let texte = sans_espaces(l.texte(n));
            chemins_utilises(
                texte
                    .trim_start_matches("use")
                    .trim_start_matches("::")
                    .trim_end_matches(';'),
            )
            .into_iter()
            .find_map(|chemin| CHEMINS_INTERDITS.iter().find(|p| chemin.starts_with(*p)))
            .map(|p| format!("accès au système `{p}`"))
        }
        "macro_invocation" => {
            let nom = n.child_by_field_name("macro").map_or("", |m| l.texte(m));
            let court = nom.rsplit("::").next().unwrap_or(nom);
            MACROS_INTERDITES
                .contains(&court)
                .then(|| format!("macro `{nom}!`"))
        }
        _ => None,
    };
    if let Some(quoi) = interdit {
        l.signaler("F014", n, format!("{quoi} interdit dans une brique"));
        // Un `use` interdit n'est signalé qu'une fois, pas pour chacun de ses chemins.
        if n.kind() == "use_declaration" || n.kind() == "scoped_identifier" {
            return;
        }
    }
    let mut c = n.walk();
    for enfant in n.children(&mut c) {
        interdits(l, enfant);
    }
}

/// Les chemins qu'un `use` ou un chemin qualifié désigne, listes `{…}` dépliées :
/// `std::{fs, fmt::Write}` donne `std::fs` et `std::fmt::Write`.
fn chemins_utilises(texte: &str) -> Vec<String> {
    let Some(ouvrante) = texte.find('{') else {
        return vec![texte.to_owned()];
    };
    let prefixe = &texte[..ouvrante];
    let interieur = texte[ouvrante + 1..]
        .strip_suffix('}')
        .unwrap_or(&texte[ouvrante + 1..]);
    let mut morceaux = Vec::new();
    let (mut profondeur, mut debut) = (0, 0);
    for (i, c) in interieur.char_indices() {
        match c {
            '{' => profondeur += 1,
            '}' => profondeur -= 1,
            ',' if profondeur == 0 => {
                morceaux.push(&interieur[debut..i]);
                debut = i + 1;
            }
            _ => {}
        }
    }
    morceaux.push(&interieur[debut..]);
    morceaux
        .into_iter()
        .filter(|m| !m.is_empty())
        .flat_map(|m| chemins_utilises(&format!("{prefixe}{m}")))
        .collect()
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
        Some((m, args)) if m == "wit_bindgen::generate" => {
            let attendu = format!("({{world:\"{nom}\",path:\"wit\"}})");
            if args != attendu {
                l.signaler("F013", n, format!("le contrat s'écrit `wit_bindgen::generate!({{ world: \"{nom}\", path: \"wit\" }});`"));
            }
            Some(Section::Contrat)
        }
        Some((m, args)) if m == "export" => {
            if args != "(Brique)" {
                l.signaler("F013", n, "l'export s'écrit `export!(Brique);`");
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
        "line_comment" if texte.starts_with("///") => {
            *doc = true;
            return Classe::Marque;
        }
        "line_comment" | "block_comment" => return Classe::Marque,
        "attribute_item" => {
            attributs.push(sans_espaces(&texte));
            return Classe::Marque;
        }
        "use_declaration" => Some(Section::Imports),
        "struct_item"
            if n.child_by_field_name("name")
                .is_some_and(|x| l.texte(x) == "Brique") =>
        {
            if sans_espaces(&texte) != "structBrique;" {
                l.signaler("F012", n, "la brique s'écrit exactement `struct Brique;`");
            }
            Some(Section::Brique)
        }
        "struct_item" | "enum_item" | "type_item" | "const_item" | "trait_item" => {
            exiger_doc(l, n, *doc);
            Some(Section::Types)
        }
        "impl_item" => {
            let x = |champ| n.child_by_field_name(champ).map(|x| l.texte(x).to_owned());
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
            if est_tests && attributs.iter().any(|a| a == "#[cfg(test)]") {
                if !texte.contains("#[test]") {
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
    for unique in UNIQUES {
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
                expr.is_some_and(|e| e.kind() == "call_expression")
            }
            _ => false,
        };
        if !delegue {
            l.signaler(
                "F016",
                f,
                format!("`{nom}` ne fait qu'appeler sa fonction de logique (une seule expression d'appel)"),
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

    #[test]
    fn un_code_qui_ne_s_analyse_pas() {
        assert_eq!(codes("//! x\nfn ("), ["F010"]);
    }
}
