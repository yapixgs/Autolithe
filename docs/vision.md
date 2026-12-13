# Vision

> **Autolithe** : un système neuf qui rassemble les meilleurs outils existants — stockage,
> orchestration, forge, bases de données, monitoring… — dans **un seul format de brique**, et où des
> agents IA spécialisés construisent, relisent et réparent des projets de façon autonome, du studio
> jusqu'à la production, à toutes les échelles.

## Le problème

Aujourd'hui, un projet logiciel, c'est un assemblage d'outils qui ne se ressemblent pas : chacun a
sa configuration, sa logique, ses formats, ses pannes. Les IA qui codent produisent du code de
n'importe quelle forme, et rien ne les empêche de dériver. Résultat : des systèmes fragiles,
difficiles à relire, à déplacer et à réparer.

## L'idée

**Le conteneur maritime.** L'extérieur est rigide et normé (contrats, droits, télémétrie,
arborescence) ; l'intérieur est libre. Tout ce qui respecte la forme s'empile, se branche, se
déplace et se remplace de la même façon.

1. **Un format unique, fractal.** Tout est une **brique** au même format : une fonction, un site
   web, une base de données, le monitoring, un agent IA… et le projet entier. Une brique peut en
   contenir d'autres, reliées par des **tuyaux** (contrats typés) et des **topics** (événements).
2. **Le format jusque dans le code.** Chaque genre de brique a un **gabarit** : arborescence,
   fichiers, et même l'ordre des sections du code. On ne choisit pas la forme, on remplit le fond.
3. **Des agents à une seule tâche.** Un agent de code ne fait qu'une chose : **remplir l'intérieur
   d'une brique**, selon son gabarit et son contrat. L'architecte découpe, les codeurs remplissent.
4. **Un comité de relecture.** Chaque brique, à chaque échelle, est relue par des agents
   spécialisés — sécurité, architecture et format, tests, performance, documentation. Elle n'est
   publiée que si tous l'acceptent.
5. **Rien n'entre sans la boucle.** Conformité → propreté → vérification, en bac à sable. Le noyau
   ne croit jamais un agent sur parole : il vérifie lui-même.
6. **Les morceaux épars, enfin cohérents.** Autolithe ne réécrit pas k3s, Garage, Forgejo ou
   PostgreSQL : il **enveloppe** chacun dans une brique (une face vers l'outil, une face au format).
   De l'extérieur, tout se ressemble, se vérifie, se surveille et se remplace pareil.
7. **Le projet en un fichier.** Un projet s'exporte en **`.bloc`** : sa **structure** complète
   (briques, assemblage, configuration, schémas de données), signée et versionnée. Les **données**
   vivent à part, dans des briques de stockage répliquées, importables et exportables séparément.
8. **Studio et production, un même noyau.** Le **studio** est le noyau avec les briques pour
   développer (agents, atelier, pupitre) ; la **production** est le même noyau avec seulement les
   briques du projet. Le studio envoie automatiquement à la production les versions vérifiées et
   relues.
9. **Plusieurs serveurs, sans effort.** Le noyau pilote un orchestrateur embarqué (k3s, caché) :
   un serveur rejoint le groupe, les briques s'y répartissent, les données s'y répliquent.
10. **Auto-réparation sans dérive.** Le noyau compare sans arrêt ce qui tourne à ce que décrit le
    `.bloc`. Une brique tombe : il la relance ; elle retombe : il revient à la version précédente ;
    ça ne suffit pas : l'**agent réparateur** propose un correctif, qui passe le même cadre que
    tout le reste.

## Le serveur est un graphe de briques

Comme dans n8n, on voit des nœuds reliés par des fils — mais ce n'est pas une automatisation posée
sur un serveur : **c'est le fonctionnement du serveur lui-même**. Une requête entre par une brique
`web`, traverse des briques de logique, lit une brique de `stockage`, ressort. Un nœud est une
brique d'un **type** (web, outil, service, stockage, déclencheur, traduction, agent, extension),
chaque type a son gabarit ; un fil est un **tuyau typé** (le noyau vérifie que la sortie de l'un
correspond à l'entrée de l'autre) ou un **topic**. Modifier le graphe dans le pupitre, c'est
produire une nouvelle version de l'assemblage : vérifiée, relue, déployée. Le graphe affiché est
exactement ce qui tourne.

## Niveau 0 : l'OS

- **Niveau 0 — embarqué dans le noyau, fixe et propre.** Stockage, vérification et tests,
  hébergement du code (forge), bus d'événements, orchestration, **pupitre web**. Personne n'y
  touche en temps normal : il ne change qu'avec une nouvelle version du noyau, relue par un humain.
- **Niveau 1 et plus — tout le reste.** Projets, briques des utilisateurs, extensions : construits,
  relus et réparés par les agents, posés sur le niveau 0. Fractal : un projet de niveau 1 contient
  des briques de niveau 2, et ainsi de suite.

Le **pupitre** est une brique de niveau 0 avec des **points d'extension** (panneaux, vues du
graphe, actions sur une brique, tableaux de bord). Une **extension** est une brique de niveau 1, de
type `extension`, avec son contrat : on en ajoute, on en retire, les agents en écrivent ; elle passe
la boucle et le comité comme tout le reste et ne peut pas casser le socle.

## Le principe d'amorçage

**On construit la base à la main ; ensuite, la base construit le reste.**

La base est le plus petit système capable de réaliser une intention de bout en bout : format,
gabarits, vérification, agents (architecte, codeurs, comité, réparateur), exécution sur
l'orchestrateur, `.bloc`, passage studio → production. Dès qu'elle tient, **Autolithe devient un
projet comme un autre dans Autolithe** : les briques d'infrastructure, le pupitre, les
améliorations du système lui-même sont demandées sous forme d'intentions et réalisées par les
agents, relues par le comité, déployées par le noyau. Le code fait à la main s'arrête à la base.

## Ce que ce n'est pas

- Pas un générateur de code en format libre : la forme est imposée et vérifiée par la machine.
- Pas un orchestrateur de plus : l'orchestration est une brique (k3s), remplaçable.
- Pas une IA sans contrôle : les agents proposent, le noyau vérifie, le comité relit, et le noyau
  et la Constitution ne changent que par une décision humaine.

## Ce qui existe déjà ailleurs

Chaque pièce existe séparément : composants assemblés et réconciliés (wasmCloud + wadm),
orchestration et GitOps (Kubernetes, Argo, Flux), supervision fractale (Erlang/OTP), système
entier dans un fichier (images Smalltalk, Urbit), reproductibilité (Nix), applications générées
depuis une intention (Replit Agent, Lovable), agents réparateurs en production. Ce qu'Autolithe
apporte, c'est **l'ensemble** : le format comme garde-fou de l'IA, le fractal jusqu'à
l'infrastructure, le projet portable qui se répare, et des agents à tâche unique relus par un
comité, dans un seul système.
