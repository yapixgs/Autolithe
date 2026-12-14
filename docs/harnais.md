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
                       ├─ réussie ──► brique.a_relire : le COMITÉ (tous les agents qui écoutent)
                       │                 ├─ tous acceptent ──► tache.terminee
                       │                 └─ un refus ──► ses remarques reviennent au codeur
                       └─ échouée ──► tache.reprise : nouvel essai avec le rapport (3 essais)
                                       puis tache.echouee + intention.echouee
                    intention.realisee
```

L'orchestrateur réveille l'agent qui **écoute** le topic. Seuls les agents listés dans
`agents` de `modeles.toml` sont réveillés (ajouter un agent passe par une PR humaine), et deux
agents ne peuvent pas écouter le même topic. Remplacer l'architecte, c'est remplacer son nom dans
cette liste par une autre brique agent qui écoute `intention.recue`.

## Le comité de relecture

Une brique vérifiée n'est pas encore acceptée : elle passe devant **tous** les agents qui écoutent
`brique.a_relire` — aujourd'hui `relecteur-securite`, `relecteur-format` (architecture et
format) et `relecteur-tests`. Chacun lit la brique **sans rien pouvoir modifier** et rend un
verdict au format imposé : `accepte` ou `refuse`, avec ses problèmes (gravité, fichier, ligne,
description, correction). Chaque verdict est publié (`relecture.rendue`). Un seul refus, ou un
relecteur qui ne rend rien, renvoie la tâche au codeur avec les remarques (même compte d'essais
que les échecs de vérification).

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

Garde-fous :
- un agent ne modifie ni le noyau ni un agent, ne crée pas de sous-brique, ne renomme pas une
  brique, ne lui donne ni harnais ni droits (Constitution, règles 4 et 6) ;
- une tâche qui vise le noyau ou un agent est refusée sans réveiller le développeur ;
- une commande d'étape qui réécrit un `brique.toml` échoue (E003) et le manifeste est remis
  tel quel : on ne contourne pas l'atelier par un script de construction ;
- sans conteneur, les commandes d'une brique n'héritent pas de l'environnement du noyau (la clé
  du modèle n'y est pas) ;
- un résultat qui porte sur une autre brique que la tâche ne compte pas.

## Modèles

`modeles.toml` décrit des profils d'API compatibles OpenAI (OpenRouter, Mistral, Groq, Ollama…).
`cle` est le **nom** d'une variable d'environnement lue par le noyau seul : la clé n'est jamais
dans le dépôt ni donnée aux agents.

Les tests (`crates/al-harnais/tests/orchestration.rs`) font tourner les vrais agents du dépôt
avec des modèles scriptés.
