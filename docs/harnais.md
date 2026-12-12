# Le harnais et les agents

On ne code plus directement : on **dépose une intention**, et des agents la réalisent.

```sh
export AUTOLITHE_CLE_MODELE=…     # la clé du profil `defaut` de modeles.toml
al demander "Je veux une brique qui convertit des températures"
```

## Le déroulé (par les topics)

```
intention.recue ──► architecte (écoute intention.recue)
                       │ lit le système, découpe en tâches (une brique chacune,
                       │ avec son contrat WIT et ses critères)
                       ▼
                    plan.produit
                       │ pour chaque tâche, dans l'ordre :
                       ▼
tache.assignee ───► developpeur (écoute tache.assignee)
                       │ crée / écrit la brique, la vérifie, l'essaie, rend son résultat
                       ▼
                    le NOYAU revérifie lui-même la brique (boucle complète, isolée)
                       ├─ réussie ──► tache.terminee
                       └─ échouée ──► tache.reprise : nouvel essai avec le rapport (3 essais)
                                       puis tache.echouee + intention.echouee
                    intention.realisee
```

L'orchestrateur ne connaît pas les agents par leur nom : il réveille celui qui **écoute** le
topic. Remplacer l'architecte, c'est ajouter une autre brique agent qui écoute `intention.recue`.

## Un agent = une brique de genre `agent`

```toml
[harnais]
role = "architecte : transforme une intention en plan de tâches"
modele = "defaut"                 # profil de modeles.toml
consignes = "consignes.md"        # le message système
outils = ["briques_lister", "brique_lire_fichier"]   # liste blanche ; `x__*`, `*__*` pour les briques
sortie = "sortie.schema.json"     # schéma JSON obligatoire du résultat
tours_max = 20
```

Le harnais :
- ne donne au modèle **que** ses outils autorisés (un appel à un autre outil est refusé) ;
- ajoute l'outil `rendre`, dont le schéma est `sortie` : un résultat non conforme est renvoyé à
  l'agent avec les erreurs, il doit corriger ;
- borne les échanges à `tours_max`, puis publie `agent.abandon` ;
- publie `agent.demarre`, `agent.action` (chaque outil appelé), `agent.termine`.

Le noyau **ne croit pas les agents sur parole** : une tâche n'est terminée que si le noyau
a lui-même vérifié la brique.

Règles (Constitution) : un agent ne modifie ni le noyau ni un agent (leurs consignes changent par
une PR humaine), et ne change pas les droits d'une brique.

## Modèles

`modeles.toml` décrit des profils d'API compatibles OpenAI (OpenRouter, Mistral, Groq, Ollama…).
`cle` est le **nom** d'une variable d'environnement lue par le noyau seul : la clé n'est jamais
dans le dépôt ni donnée aux agents.

Les tests (`crates/al-harnais/tests/orchestration.rs`) font tourner les vrais agents du dépôt
avec des modèles scriptés.
