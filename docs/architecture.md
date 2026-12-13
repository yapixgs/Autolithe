# Architecture

Ce document décrit le système cible. Ce qui existe déjà dans le code est marqué ✅, ce qui reste à
construire ⏳. Voir [la vision](vision.md) pour le pourquoi, [la feuille de route](feuille-de-route.md)
pour l'ordre.

## Vue d'ensemble

```
                         ┌──────────────────────── STUDIO ─────────────────────────┐
  intention ──► pupitre ─┤ architecte ─► codeurs ─► vérification ─► comité ─► version│
                         │      (agents encadrés par le harnais, outils de l'atelier) │
                         └───────────────────────────┬──────────────────────────────┘
                                                     │ projet.bloc vN (signé)
                         ┌────────────────────── PRODUCTION ────────────────────────┐
                         │ noyau ─► réconciliation ─► orchestrateur (k3s caché)       │
                         │   │          ▲                 ├─ serveur 1 : briques…    │
                         │   │          │ sondes          ├─ serveur 2 : briques…    │
                         │   └─► journal / topics ◄───────┘                          │
                         │        relance ─► retour vN-1 ─► agent réparateur          │
                         └──────────────────────────────────────────────────────────┘
```

Studio et production sont **le même noyau** ; seules changent les briques présentes au départ.

## Les couches

### 1. Le format

| Élément | Rôle | État |
|---|---|---|
| `brique.toml` | identité, genre, contrat, exécution, harnais, topics, droits, étapes ; champs inconnus refusés | ✅ |
| Contrat WIT | les **tuyaux** : entrées et sorties typées, vérifiées avant l'appel | ✅ |
| Topics | événements `domaine.evenement`, jokers `*` et `>` pour écouter | ✅ |
| **Gabarits** | par genre et par langage : arborescence imposée, fichiers imposés, **ordre des sections du code**, zones libres à remplir ; premier : `outil-rust` ([gabarits](gabarits.md)) | ✅ |
| **Assemblage** | une brique composée déclare ses sous-briques, leurs versions et le branchement des tuyaux | ⏳ |
| **`.bloc`** | export de la structure d'un projet : arbre de briques, assemblage, configuration, schémas de données ; signé, versionné | ⏳ |

Types (genres) de briques, chacun avec son gabarit : `web` (page, route, API), `outil` (fonction
pure), `service` (tourne en continu), `stockage` (possède des données), `declencheur` (minuterie,
webhook, événement), `traduction` (pont vers un système extérieur), `agent`, `extension` (plugin du
pupitre), `assemblage` (le graphe d'un projet), `noyau`.

**Niveaux.** Niveau 0 : les briques embarquées dans le noyau (stockage, vérification, forge, bus,
orchestration, pupitre), fixes, modifiées seulement par une nouvelle version du noyau. Niveau 1 et
plus : les projets et extensions, construits par les agents.

### 2. La vérification

Rien n'entre sans la boucle **conformité → propreté → vérification**.

| Étape | Contenu | État |
|---|---|---|
| Conformité | manifeste, fichiers obligatoires, contrat, topics, droits, harnais | ✅ |
| **Forme** | respect du gabarit, lu dans l'**arbre syntaxique** du code (Tree-sitter) : sections, ordre, conventions | ✅ |
| Propreté | format, lint (commandes déclarées par la brique) | ✅ |
| Vérification | tests (commandes déclarées), critères d'acceptation | ✅ |
| Isolation | chaque commande en conteneur : seul le dossier de la brique, pas de réseau hors préparation, aucun privilège ; une commande qui réécrit un manifeste échoue | ✅ |

### 3. Les agents

Un agent est une brique de genre `agent`. Son **harnais** fixe son rôle, son modèle, ses consignes,
ses **outils autorisés** (liste blanche) et le **schéma imposé de son résultat**. ✅

| Agent | Tâche unique | Outils | État |
|---|---|---|---|
| Architecte | découper une intention en arbre de briques : contrats, gabarits, assemblage, critères | lecture | ✅ (v0) |
| Codeur | **remplir les zones libres** d'une brique selon son gabarit et son contrat (le noyau crée la brique) | écriture dans sa brique, dans le gabarit | ✅ |
| Relecteur sécurité | failles, droits, secrets, entrées non vérifiées | lecture | ⏳ |
| Relecteur architecture & format | gabarit, contrat, cohérence avec l'assemblage | lecture | ⏳ |
| Relecteur tests | couverture, cas limites, critères | lecture, exécution | ⏳ |
| Relecteurs performance, documentation | | lecture | ⏳ |
| Réparateur | diagnostiquer une panne et proposer une nouvelle version | lecture, écriture dans la brique en cause | ⏳ |

Orchestration **par les topics** ✅ : `intention.recue` réveille l'architecte, `tache.assignee` le
codeur ; à ajouter : `brique.a_relire` le comité, `brique.tombee` et `derive.detectee` le
réparateur. Seuls les agents autorisés par le noyau sont réveillés, un seul par topic. ✅

Le **comité** : chaque relecteur rend un verdict au format imposé (accepté / refusé + problèmes).
Une brique n'est publiée que si **tous** acceptent ; sinon le codeur reprend avec leurs remarques.
Les assemblages sont relus à leur échelle (fractal).

### 4. L'exécution

| Élément | Rôle | État |
|---|---|---|
| Bac à sable WebAssembly | fonctions en composants WASI, quotas mémoire / calcul / durée, droits | ✅ |
| **Orchestrateur embarqué** | le noyau installe, configure et pilote **k3s** ; l'utilisateur ne le voit pas | ⏳ |
| **Traduction brique → k3s** | chaque brique devient des objets k3s (charges WebAssembly via shims containerd, ou conteneurs) | ⏳ |
| **Sondes** | chaque brique `service` / `stockage` déclare sa santé | ⏳ |
| **Réconciliation** | état voulu (`.bloc`) contre état réel, en continu, sur tous les serveurs | ⏳ |
| **Plusieurs serveurs** | `al rejoindre <jeton>` ; placement, réplicas, réseau chiffré entre serveurs | ⏳ |

### 5. Les données

Le `.bloc` ne contient que la **structure**. Les données vivent dans des briques de genre
`stockage`, répliquées entre serveurs, **importées et exportées à part** (sauvegarde, migration,
jeu de test). Une brique de stockage déclare son schéma et ses **migrations**, vérifiées comme le
reste : une nouvelle version du `.bloc` ne s'applique que si ses migrations passent.

### 6. La réparation

Du réflexe à la réflexion :

1. **Relancer** (sans IA) : une sonde échoue, la brique redémarre.
2. **Revenir** (sans IA) : elle retombe, le noyau remet la dernière version saine du `.bloc`.
3. **Diagnostiquer** (agent réparateur) : il lit le journal et les rapports, propose une nouvelle
   version de la brique.
4. **Même cadre** : la réparation passe vérification et comité, est essayée à côté de la production,
   puis promue ou annulée. Le réparateur ne touche ni au noyau ni aux agents.

### 7. Du studio à la production

```
version relue et signée → projet.bloc vN → production : déploiement progressif
→ sondes ok sur la nouvelle version → promotion
→ sondes ko → retour automatique à vN-1 → réparateur
```

### 8. Les briques d'infrastructure (outils enveloppés)

| Besoin | Outil | Genre |
|---|---|---|
| Orchestration multi-serveurs | k3s | infra |
| Stockage objet | Garage | stockage |
| Bases de données | CloudNativePG | stockage |
| Forge, versions | Forgejo | service |
| Registre d'images signées | Zot + cosign | infra |
| Bus d'événements | NATS JetStream | infra |
| Secrets | OpenBao | infra |
| Monitoring, journaux | VictoriaMetrics, VictoriaLogs | service |
| Identité | Kanidm ou Pocket ID | service |
| Entrée web, certificats | Traefik, cert-manager | infra |
| Modèles IA | LiteLLM | traduction |
| Pupitre web | brique de niveau 0, avec points d'extension pour les briques `extension` | noyau |

Les briques de niveau 0 (stockage, forge, bus, orchestration, pupitre) sont embarquées dans le
noyau. Les autres briques d'infrastructure sont construites **par le système lui-même** une fois la base en place (voir le
[principe d'amorçage](vision.md#le-principe-damorçage)). Les **droits** qu'elles demandent
(réseau, fichiers, secrets) sont toujours accordés par un humain.

## La Constitution

Les règles que le système ne change pas seul : voir [CONSTITUTION.md](../CONSTITUTION.md). En
particulier : tout est une brique, la boucle avant tout, immuabilité des versions, droits minimaux
accordés par un humain, secrets aveugles, noyau et agents modifiés seulement par une PR humaine,
tout se trace.
