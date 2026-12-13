//! Le harnais : la coquille qui encadre un modèle d'IA.
//!
//! Un **agent** est une brique de genre `agent`. Son `[harnais]` déclare son
//! rôle, son modèle, ses consignes, les outils de l'atelier qu'il peut utiliser
//! et le schéma JSON de son résultat. Le harnais :
//! - ne lui donne que ses outils autorisés ;
//! - n'accepte comme résultat qu'une valeur conforme à son schéma (outil `rendre`) ;
//! - borne le nombre d'échanges ;
//! - publie chacune de ses actions dans le journal.
//!
//! L'[`orchestrateur`] enchaîne les agents par les **topics** : une intention
//! réveille l'agent qui écoute `intention.recue` (l'architecte), chaque tâche du
//! plan réveille celui qui écoute `tache.assignee` (le développeur), et le noyau
//! vérifie lui-même chaque tâche avec la boucle de vérification.

pub mod agent;
pub mod modele;
pub mod orchestrateur;

pub use agent::Agent;
pub use modele::{AppelOutil, Message, Modele, Profils, Reponse, Role};
pub use orchestrateur::{Fabrique, demander};
