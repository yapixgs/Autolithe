# Spécification de la brique (v0)

Une brique est un dossier qui contient au minimum :

```
ma-brique/
├── brique.toml   # le manifeste (obligatoire)
├── README.md     # ce que fait la brique (obligatoire)
├── wit/          # le contrat des tuyaux (obligatoire sauf pour le noyau)
└── briques/      # sous-briques éventuelles, vérifiées de la même façon
```

## `brique.toml`

Toutes les sections sont obligatoires ; `[contrat]` est facultatif pour les genres `noyau` et
`agent`. Un agent déclare un `[harnais]` (voir [le harnais](../harnais.md)) et peut avoir des
`[etapes]` vides. Les champs inconnus sont refusés. Schéma complet : `al schema`.

```toml
[brique]
nom = "resume-texte"        # kebab-case, unique
version = "1.2.0"           # SemVer ; contrat cassé => version majeure
genre = "outil"             # noyau | outil | web | agent | service | traduction | infra
gabarit = "outil-rust"      # la forme imposée (obligatoire pour un outil) : voir ../gabarits.md
description = "Résume un texte en trois phrases."

[contrat]                   # les tuyaux : un monde WIT
wit = "wit"                 # chemin relatif, dans la brique
monde = "resume-texte"

[execution]                 # facultatif : comment le noyau exécute la brique
composant = "target/wasm32-wasip2/release/resume_texte.wasm"   # construit par etapes.verification
memoire_mio = 32            # plafond de mémoire
carburant_millions = 100    # plafond de calcul (boucle infinie => arrêt)
duree_max_s = 10            # plafond de temps réel (une attente ne brûle pas de carburant)

[topics]
publie = ["resume.produit"]          # sans joker
ecoute = ["document.*", "texte.>"]   # `*` = un segment, `>` = la fin

[droits]                    # liste blanche ; le reste est refusé
fichiers = []
reseau = ["api.exemple.org"]
secrets = ["EXEMPLE_API_KEY"]        # des références, jamais des valeurs

[etapes]                    # commandes sans shell, lancées depuis la brique
environnement = "localhost/autolithe-rust:1.100.1"   # image OCI des commandes isolées
preparation = [["cargo", "fetch", "--locked"]]       # seules commandes avec réseau
proprete = [["cargo", "fmt", "--check"]]
verification = [["cargo", "test", "--offline"]]
```

## Topics

Au moins deux segments séparés par des points, chacun en `[a-z][a-z0-9_]*`.
Convention : `domaine.evenement` (`test.echoue`, `contrat.casse`, `infra.derive.detectee`).

## La boucle `al verifier`

| Étape | Qui contrôle | Contenu |
|---|---|---|
| conformité | le noyau | manifeste, fichiers obligatoires, topics, secrets, contrat WIT |
| propreté | la brique | `etapes.preparation` (réseau) puis `etapes.proprete` (format, lint) |
| vérification | la brique | `etapes.verification` (tests) |

La première étape qui échoue arrête la boucle.

### Isolation

Par défaut, chaque commande d'étape tourne dans un conteneur `etapes.environnement` lancé par
podman (`--moteur`) : seul le dossier de la brique est monté, aucune capacité, pas de nouveaux
privilèges, 2 Gio de mémoire, 1024 processus, **pas de réseau** sauf pour `preparation` (qui ne
doit exécuter aucun code de la brique : `cargo fetch`). Les dépendances téléchargées vont dans un
volume propre à la brique (`al-cache-<nom>`). `--sans-isolation` lance les commandes directement
sur la machine : réservé au code de confiance.

L'environnement Rust se construit avec
`podman build -t localhost/autolithe-rust:1.100.1 environnements/rust`. Les sous-briques de `briques/` sont
vérifiées récursivement. `--json` donne un rapport lisible par les agents.

### Codes

| Code | Règle |
|---|---|
| C001 | `brique.toml` absent, illisible ou invalide (champ inconnu, section manquante, version non SemVer…) |
| C002 | nom pas en kebab-case |
| C003 | description vide |
| C004 | fichier obligatoire absent |
| C005 | topic invalide |
| C006 | référence de secret pas en MAJUSCULES_SOULIGNEES |
| C007 | contrat WIT manquant (genre autre que `noyau`) |
| C008 | contrat WIT hors de la brique, introuvable, illisible, ou monde absent |
| C009 | étapes de propreté / vérification vides |
| C010 | `execution.composant` hors de la brique |
| C011 | `etapes.environnement` vide |
| C012 | genre `agent` sans `[harnais]`, ou `[harnais]` sur un autre genre |
| C013 | harnais : consignes ou sortie introuvables, schéma de sortie invalide, `tours_max` nul |
| C014 | outil sans `gabarit`, gabarit inconnu ou introuvable ; écarts au gabarit : codes F0xx, voir [les gabarits](../gabarits.md) |
| E001 | une commande d'étape n'a pas pu démarrer |
| E002 | une commande d'étape a échoué |
| E003 | une commande d'étape a modifié, créé ou supprimé un fichier de la brique hors `target/` (remis tel quel) |

## Exécution : `al run`

```sh
al run briques/bonjour saluer '{"qui": {"nom": "Yann", "langue": "fr"}}'
# {"ok": "Bonjour, Yann !"}
```

- La brique est un **composant WebAssembly** (cible `wasm32-wasip2`), exécuté par wasmtime.
- **Tuyau typé** : l'entrée est un objet `{"paramètre": valeur}`. Elle est confrontée au type
  WIT avant l'appel ; un champ inconnu, manquant ou mal typé est refusé. Correspondance JSON ↔ WIT :
  `record` = objet, `list`/`tuple` = tableau, `enum` = chaîne, `flags` = tableau de chaînes,
  `option` = valeur ou `null`, `variant` = `{"cas": charge}`, `result` = `{"ok": …}` / `{"err": …}`.
- **Droits** : seuls les dossiers de `droits.fichiers` sont visibles, en lecture seule, et ils
  doivent rester dans la brique (liens symboliques compris). Ni réseau, ni variables d'environnement.
- **Quotas** : `memoire_mio` (toutes mémoires confondues, tables bornées), `carburant_millions`,
  `duree_max_s`.
- Types refusés dans un tuyau : ressources, `future`, `stream`, `option<option<…>>`.
- Chaque exécution publie `brique.executee` ou `brique.echouee` dans le journal ; `al verifier`
  publie `brique.verifiee` ou `brique.refusee`.

## Journal : `al journal`

Les événements sont ajoutés dans `.autolithe/journal.sqlite3` (option `--journal`), jamais
modifiés ni supprimés. `al journal --topic 'brique.>' --limite 20`.
