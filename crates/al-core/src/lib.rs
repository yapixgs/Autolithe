//! Types communs d'Autolithe.
//!
//! Une **brique** est l'unité de tout le système. Elle se décrit dans un fichier
//! `brique.toml` (le [`Manifest`]). Les briques communiquent par deux canaux :
//! les **tuyaux** (contrats typés, décrits en WIT) et les **topics** (événements
//! publiés sur un bus, voir [`Topic`]).

pub mod manifest;
pub mod topic;

pub use manifest::{
    Contrat, Droits, Etapes, Execution, Genre, Harnais, Identite, MANIFEST_FILE, Manifest,
    ManifestError,
};
pub use topic::{Topic, TopicError};
