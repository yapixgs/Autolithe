# Autolithe

**Le monolithe qui se construit lui-même.**

Autolithe est un système où tout est une **brique** : une fonction, un agent IA, un
serveur, une forge, le noyau lui-même. Chaque brique a la même forme, rigide, et un
contenu libre. Une IA au centre fabrique les briques dont elle a besoin ; le noyau
les vérifie, les isole et les branche.

## Les quatre idées

1. **La brique** — un dossier avec un `brique.toml` : identité, contrat, topics,
   droits, étapes. Voir [la spécification](docs/spec/brique.md).
2. **Les tuyaux** — les sorties d'une brique branchées sur les entrées d'une autre.
   Les contrats sont des interfaces [WIT](https://component-model.bytecodealliance.org/design/wit.html) :
   un tuyau n'est accepté que si les types correspondent.
3. **Les topics** — un bus d'événements (`test.echoue`, `infra.derive.detectee`) :
   une brique publie, les briques abonnées se réveillent.
4. **La boucle conformité → propreté → vérification** — `al verifier` contrôle la
   forme (noyau), puis lance la propreté et les tests déclarés par la brique.
   Rien n'entre dans le système sans passer la boucle.

La règle d'or est dans la [Constitution](CONSTITUTION.md).

## Démarrer

```sh
cargo build
podman build -t localhost/autolithe-rust:1.100.1 environnements/rust   # l'environnement isolé des briques
./target/debug/al verifier .          # le dépôt se vérifie lui-même, étapes isolées
./target/debug/al nouveau ma-brique   # crée briques/ma-brique, déjà conforme
./target/debug/al schema              # schéma JSON de brique.toml
./target/debug/al run briques/bonjour saluer '{"qui": {"nom": "Yann", "langue": "fr"}}'
./target/debug/al journal             # les derniers événements
./target/debug/al mcp .               # l'atelier en MCP, pour une IA
./target/debug/al demander "…"        # une intention, réalisée par les agents
./target/debug/al pupitre             # l'interface web sur http://127.0.0.1:7878
```

## Feuille de route

- [x] **Étape 0** — spécification `brique.toml`, `al verifier`, `al nouveau`, CI auto-vérifiée.
- [x] **Étape 1** — `al run` : exécuter une brique WebAssembly (wasmtime) avec entrée/sortie
      typées et capacités accordées ; journal d'événements.
- [x] **Étape 2a** — l'atelier en MCP : l'IA lit, crée, écrit, vérifie et exécute des briques ;
      chaque brique construite devient un outil. Voir [docs/atelier.md](docs/atelier.md).
- [x] **Étape 2b** — le harnais : `al demander "<intention>"`, l'agent architecte découpe, l'agent
      développeur réalise, le noyau vérifie. Voir [docs/harnais.md](docs/harnais.md).
- [ ] **Étape 3** — secrets par référence, capacité réseau.
- [ ] **Étape 4** — briques externes (stockage, forge) : Autolithe s'héberge lui-même,
      GitHub devient un miroir.

## Construire avec Nix

`nix build` produit le binaire `al`, `nix develop` donne la chaîne Rust exacte (avec la cible
`wasm32-wasip2`). Nix ne sait pas encore lire un dépôt Git SHA-256 : on construit depuis une copie
des fichiers suivis.

```sh
src=$(mktemp -d) && git ls-files -z | xargs -0 cp --parents -t "$src" && nix build "path:$src"
```

## Machine d'amorce

[`amorce/`](amorce/) : la VM NixOS sur laquelle Autolithe démarre, entièrement déclarée.

## Licence

AGPL-3.0-or-later.
