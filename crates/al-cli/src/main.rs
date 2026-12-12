//! `al` : la ligne de commande d'Autolithe.

mod nouveau;
mod sortie;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "al",
    version,
    about = "Autolithe : le système qui se construit lui-même"
)]
struct Cli {
    #[command(subcommand)]
    commande: Commande,
}

#[derive(Subcommand)]
enum Commande {
    /// Boucle conformité → propreté → vérification d'une brique et de ses sous-briques.
    Verifier {
        /// Dossier de la brique.
        #[arg(default_value = ".")]
        chemin: PathBuf,
        /// Contrôler la conformité seulement, sans lancer les commandes de la brique.
        #[arg(long)]
        conformite: bool,
        /// Rapport en JSON (pour les agents et la CI).
        #[arg(long)]
        json: bool,
    },
    /// Affiche le schéma JSON de `brique.toml`.
    Schema,
    /// Crée une nouvelle brique conforme dans `briques/<nom>`.
    Nouveau {
        /// Nom de la brique, en kebab-case.
        nom: String,
        /// Dossier de la brique parente.
        #[arg(long, default_value = ".")]
        dans: PathBuf,
    },
}

fn main() -> anyhow::Result<ExitCode> {
    match Cli::parse().commande {
        Commande::Verifier {
            chemin,
            conformite,
            json,
        } => {
            let rapport = al_verifier::verifier(
                &chemin,
                al_verifier::Options {
                    executer: !conformite,
                },
            );
            if json {
                println!("{}", serde_json::to_string_pretty(&rapport)?);
            } else {
                sortie::afficher(&rapport, 0);
            }
            Ok(if rapport.reussi() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Commande::Schema => {
            let schema = schemars::schema_for!(al_core::Manifest);
            println!("{}", serde_json::to_string_pretty(&schema)?);
            Ok(ExitCode::SUCCESS)
        }
        Commande::Nouveau { nom, dans } => {
            let chemin = nouveau::creer(&dans, &nom)?;
            println!("brique créée : {}", chemin.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}
