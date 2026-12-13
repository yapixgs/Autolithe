# Les gabarits

Un **gabarit** fixe la forme d'un genre de brique, jusque dans le code. Une brique ne choisit pas
sa forme : elle naît de son gabarit (`al nouveau <nom> --gabarit <g>`, ou le noyau quand une
tâche commence) et le codeur ne remplit que les zones libres.

Les gabarits font partie du noyau (`gabarits/`) : ils ne changent que par une PR humaine.

```
gabarits/outil-rust/
├── gabarit.toml      # nom, version, genre, structure, fichiers et leur mode
└── modele/           # les fichiers d'une nouvelle brique ({nom}, {crate} remplacés)
```

## Les modes de fichier

| Mode | Vérification |
|---|---|
| `manifeste` | `brique.toml` : `brique.gabarit`, `[contrat]`, `execution.composant` et `[etapes]` sont imposés (on ne peut pas affaiblir les tests) ; description, version, quotas, topics restent à la brique ; les droits restent à l'humain |
| `fixe` | contenu imposé, vérifié à l'identique (`Cargo.toml`, `Cargo.lock`, `.gitignore`) |
| `libre` | le fichier doit exister, son contenu est libre (`wit/monde.wit`, `README.md`) |
| `structure` | contenu libre **dans une structure imposée**, vérifiée dans l'arbre syntaxique |

Un fichier qui n'est pas dans le gabarit est refusé. L'atelier refuse déjà l'écriture d'un fichier
hors gabarit, d'un fichier fixe, ou d'un manifeste qui touche aux parties imposées.

## `outil-rust` : la structure de `src/lib.rs`

Dans cet ordre exact (jeu de règles `rust-outil`, lu avec Tree-sitter) :

1. `//!` — une phrase qui dit ce que fait la brique ;
2. `wit_bindgen::generate!({ world: "<nom>", path: "wit" });` — le contrat ;
3. les `use` ;
4. les types (structures, énumérations, alias, constantes, traits et leurs `impl`), chacun
   documenté par `///` ;
5. `struct Brique;` ;
6. `impl Guest for Brique` — chaque fonction **ne fait qu'appeler** sa fonction de logique ;
7. `export!(Brique);` ;
8. les fonctions de logique, chacune documentée par `///` ;
9. `#[cfg(test)] mod tests`, avec au moins un `#[test]`.

Interdits : `unsafe`, `extern`, définitions de macros, `#[allow]` / `#[expect]` et attributs de
liaison, `#![…]`, accès au système (`std::fs`, `std::net`, `std::process`, `std::env`,
`std::os`), `include!` et apparentés, tout autre module que `tests`.

Les étapes imposées : `cargo fetch --locked` (préparation), `cargo fmt --check` et
`cargo clippy -D warnings` (propreté), `cargo test` puis la construction du composant
`wasm32-wasip2` (vérification).

## Codes

| Code | Écart |
|---|---|
| C014 | genre qui exige un gabarit sans `gabarit`, gabarit inconnu, dossier des gabarits introuvable |
| F001 | genre de la brique différent de celui du gabarit |
| F002 | fichier hors gabarit, ou fichier du gabarit manquant |
| F003 | fichier fixe modifié |
| F004 | partie imposée du manifeste modifiée |
| F010 | le code ne s'analyse pas |
| F011 | sections dans le mauvais ordre (avec la ligne) |
| F012 | élément imposé manquant, en double ou mal écrit |
| F013 | contrat `generate!` ou `export!` différent de l'attendu |
| F014 | construction interdite |
| F015 | type ou fonction de logique non documenté |
| F016 | une fonction du contrat fait plus qu'appeler sa logique |

## Le travail des agents

- L'**architecte** nomme le gabarit de chaque tâche (`gabarits_lister`).
- Le **noyau** crée la brique depuis son gabarit avant de réveiller le codeur.
- Le **codeur** ne peut plus créer de brique : il remplit les zones libres ; chaque écart lui
  revient avec son code, son fichier et sa ligne.
