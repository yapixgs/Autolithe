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
| `libre` | le fichier doit exister, son contenu est libre (`README.md`) |
| `contrat` | le contrat WIT (`wit/monde.wit`) : libre, mais le monde **n'importe rien** — une brique outil ne reçoit aucun accès du système par son contrat, elle exporte seulement |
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

Interdits, n'importe où (arguments de macros et tests compris) — les règles portent sur les
**jetons** de l'arbre syntaxique, pas sur le texte : commentaires, espaces, alias et `r#` n'y
changent rien :
- les mots `unsafe` et `extern` ;
- tout module système après `::` (`fs`, `net`, `process`, `env`, `os`, `ffi`, `arch`,
  `intrinsics`), quel que soit le chemin (`std::`, `core::`, un alias) ;
- l'import global `*` (sauf `super::*` dans les tests) et l'import ou le renommage d'une racine
  (`use std;`, `use std as s;`, `use std::{self as s}`) ;
- les macros `include!`, `include_str!`, `include_bytes!`, `env!`, `option_env!`, `asm!`… et les
  définitions de macros ;
- les attributs qui font taire les contrôles ou changent la liaison (`allow`, `expect`, `warn`,
  `deny`, `no_mangle`, `export_name`, `link*`, `used`, `path`, `unsafe`), même dans `cfg_attr` ;
  les attributs de module `#![…]` ;
- tout module autre que `#[cfg(test)] mod tests` (avec cet attribut seul), y compris dans une
  fonction.

Le module `tests` contient au moins une fonction marquée `#[test]`. Une fonction du contrat
s'écrit `logique(arguments)` avec de simples noms, `&nom`, `nom.champ`, chemins ou littéraux.
Documentation acceptée : `///`, `/** */`, `#[doc = "…"]`. Limites : 256 Kio par fichier,
256 niveaux d'imbrication.

Les étapes ne peuvent modifier aucun fichier de la brique (hors `target/`) : un test qui réécrit
le code après la vérification de sa forme est refusé (E003) et le fichier est remis tel quel.

Les étapes imposées : `cargo fetch --locked` (préparation), `cargo fmt --check` et
`cargo clippy -D warnings` (propreté), `cargo test` puis la construction du composant
`wasm32-wasip2` (vérification).

## `web-rust` : une page, une route, une API

Une brique de genre `web` est un composant WebAssembly qui implémente le monde **standard**
`wasi:http/proxy` : il reçoit une requête HTTP et rend une réponse. Pas de contrat WIT propre
(le contrat, c'est HTTP), pas de requête sortante : le noyau refuse tout envoi et n'embarque même
pas de client HTTP pour les briques. Même bac à sable que les outils (quotas, droits).

Structure de `src/lib.rs` (jeu `rust-web`) : le même ordre que `outil-rust`, sans
`wit_bindgen::generate!` ; l'implémentation est `impl wasi::exports::http::incoming_handler::Guest
for Brique` (qui ne fait qu'appeler sa logique) et l'export `wasi::http::proxy::export!(Brique);`.
Interdits en plus : les liaisons `wasi` vers les fichiers, sockets, requêtes sortantes et
l'environnement (`filesystem`, `sockets`, `outgoing_handler`, `environment`, `exit`).

Le pupitre sert chaque brique web sur `/b/<brique>/…` : elle voit le chemin à partir de `/` ; les
en-têtes de la connexion unique (cookies, `X-Auth-Request-*`) ne lui sont pas transmis. Exemple :
[`briques/accueil`](../briques/accueil).

## Codes

| Code | Écart |
|---|---|
| C014 | genre qui exige un gabarit sans `gabarit`, gabarit inconnu, dossier des gabarits introuvable |
| F001 | genre de la brique différent de celui du gabarit |
| F002 | fichier hors gabarit, ou fichier du gabarit manquant |
| F003 | fichier fixe modifié |
| F004 | partie imposée du manifeste modifiée |
| F005 | le contrat importe une interface ou une fonction, ou ne se lit pas |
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
