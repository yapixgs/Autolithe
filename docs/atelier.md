# L'atelier (MCP)

`al mcp <racine>` sert l'atelier en [MCP](https://modelcontextprotocol.io) sur stdio. N'importe
quelle IA compatible MCP s'en sert pour faire grandir le système.

```sh
# Claude Code
claude mcp add autolithe -- /chemin/vers/al --journal /chemin/.autolithe/journal.sqlite3 mcp /chemin/vers/autolithe
```

## Outils

| Outil | Rôle |
|---|---|
| `briques_lister` | les briques : nom, genre, description, contrat WIT, topics |
| `brique_lister_fichiers`, `brique_lire_fichier` | lire une brique |
| `brique_creer` | nouvelle brique conforme dans `briques/<nom>` |
| `brique_ecrire_fichier` | écrire un fichier d'une brique |
| `brique_verifier` | boucle conformité → propreté → vérification (construit la brique) |
| `brique_executer` | exécuter une fonction dans le bac à sable |
| `journal_lire` | les derniers événements (`topic` : motif) |
| `besoin_publier` | déclarer une capacité manquante (`besoin.capacite`) |
| `<brique>__<fonction>` | **une fonction de brique construite**, avec le schéma JSON de son contrat |

Après un outil qui a pu changer la liste (création, écriture, vérification), le serveur envoie
`notifications/tools/list_changed` : une brique que l'IA vient de construire devient aussitôt
un outil qu'elle peut appeler.

## Règles appliquées par l'atelier

- **Le noyau ne se modifie pas par l'atelier** (Constitution, règle 6) : seulement par une PR humaine.
- **Une brique ne peut pas changer ses propres droits** (règle 4) : écrire un `brique.toml` dont
  `[droits]` diffère est refusé. Une brique ne peut pas non plus se déclarer `noyau`.
- Toute écriture reste dans la brique : ni chemin absolu, ni `..`, ni lien symbolique, ni `target/`.
- Chaque action publie un événement : `brique.creee`, `brique.modifiee`, `brique.verifiee` /
  `brique.refusee`, `brique.executee` / `brique.echouee`, `besoin.capacite`.

## Isolation

`brique_verifier` lance les commandes `etapes` de la brique **dans un conteneur** (voir la
[spécification](spec/brique.md#isolation)) : le code écrit par une IA, y compris ses scripts de
construction, ne voit que le dossier de sa brique et n'a pas de réseau hors préparation.
`al mcp --sans-isolation` retire cette protection : à ne jamais utiliser avec du code d'IA.
