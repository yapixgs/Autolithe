# Feuille de route

**On construit la base à la main ; ensuite, la base construit le reste.** Chaque jalon se termine
par une démonstration de bout en bout, pas seulement par du code.

## La base (construite à la main)

### J0 — Les fondations ✅
Format `brique.toml` strict, contrats WIT, topics et journal, boucle conformité → propreté →
vérification **isolée en conteneur**, bac à sable WebAssembly, atelier (MCP), harnais d'agents
(architecte, codeur v0), pupitre web v0, VM d'amorce NixOS.

### J1 — Les gabarits : le format jusque dans le code ✅
- Gabarit du genre `outil` en Rust : arborescence, fichiers, ordre des sections, zones libres.
- Vérification de la **forme** par l'arbre syntaxique (Tree-sitter), nouvelle règle de conformité.
- `al nouveau` crée une brique depuis son gabarit ; le codeur ne remplit que les zones libres.
- **Démo** : un codeur qui range mal son code est refusé, puis corrige.

### J1b — Le pupitre de niveau 0 et le type `web`
- Pupitre au style du noyau (orange sombre, néon), accessible derrière la connexion unique ✅
- Points d'extension du pupitre et type de brique `extension`.
- Type `web` et son gabarit `web-rust`, servi par le pupitre sur `/b/<brique>/` ✅
- Éditeur du graphe (nœuds = briques, fils = tuyaux et topics).

### J2 — Le comité de relecture ✅
- Agents relecteurs : sécurité, architecture & format, tests.
- Topic `brique.a_relire`, verdicts au format imposé, publication seulement si tous acceptent.
- **Démo** : une brique avec une faille est refusée par le relecteur sécurité, le codeur corrige.

### J3 — Les briques qui tournent
- Orchestrateur embarqué : `al` installe et pilote k3s, caché.
- Genres `service` et `stockage`, sondes de santé, traduction brique → k3s.
- Réconciliation : relance d'une brique tombée, retour à la version précédente.
- **Démo** : un service tué est relancé seul ; une version cassée est remplacée par la précédente.

### J4 — L'assemblage et le `.bloc`
- Genre `assemblage` : sous-briques, versions, branchement des tuyaux, vérification fractale.
- `al exporter` → `projet.bloc` (structure, signée) ; `al lancer projet.bloc` sur un noyau vierge.
- Plusieurs serveurs : `al rejoindre <jeton>`.
- **Démo** : un mini-site en briques (page, service web, stockage clé-valeur) exporté, puis lancé
  sur deux serveurs vierges.

### J5 — Du studio à la production, et la réparation
- Studio et production : même noyau, briques de départ différentes.
- Envoi automatique des versions relues vers la production, déploiement progressif, retour
  automatique.
- Agent réparateur sur `brique.tombee` / `derive.detectee`, dans le même cadre que le codeur.
- **Démo** : une intention tapée dans le studio arrive en production sans intervention ; une
  panne est réparée par l'agent.

## Ensuite : Autolithe se construit lui-même

À partir de J5, Autolithe est **un projet comme un autre dans Autolithe**. Chaque élément suivant
est demandé comme une intention, réalisé par les agents, relu par le comité et déployé par le
noyau ; les humains relisent, accordent les droits et valident les changements du noyau.

- Briques d'infrastructure : Garage, CloudNativePG, Forgejo (le code s'héberge lui-même, GitHub
  devient un miroir), NATS JetStream, OpenBao, VictoriaMetrics / VictoriaLogs, identité.
- Extensions du pupitre : navigation fractale, statistiques, retour dans le temps.
- Nouveaux gabarits (autres langages, applications web, Android).
- Nouveaux relecteurs (performance, documentation, accessibilité).
