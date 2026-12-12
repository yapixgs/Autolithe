//! `al` : la ligne de commande d'Autolithe.

mod journal;
mod nouveau;
mod sortie;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use al_core::Topic;
use anyhow::Context;
use clap::{Parser, Subcommand};
use serde_json::json;

#[derive(Parser)]
#[command(
    name = "al",
    version,
    about = "Autolithe : le système qui se construit lui-même"
)]
struct Cli {
    /// Fichier du journal d'événements.
    #[arg(long, global = true, default_value = ".autolithe/journal.sqlite3")]
    journal: PathBuf,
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
    /// Exécute une fonction d'une brique dans son bac à sable.
    Run {
        /// Dossier de la brique.
        brique: PathBuf,
        /// Fonction exportée par le contrat WIT.
        fonction: String,
        /// Entrée JSON : {"paramètre": valeur}.
        #[arg(default_value = "{}")]
        entree: String,
    },
    /// Affiche les derniers événements du journal.
    Journal {
        /// Motif de topic (`brique.>`).
        #[arg(long)]
        topic: Option<String>,
        #[arg(long, default_value_t = 20)]
        limite: usize,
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
    let cli = Cli::parse();
    match cli.commande {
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
            let topic = if rapport.reussi() {
                "brique.verifiee"
            } else {
                "brique.refusee"
            };
            journal::ouvrir(&cli.journal)?.publier(
                &Topic::publie(topic)?,
                rapport.nom.as_deref().unwrap_or("?"),
                &serde_json::to_value(&rapport)?,
            )?;
            Ok(if rapport.reussi() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Commande::Run {
            brique,
            fonction,
            entree,
        } => {
            let entree: serde_json::Value =
                serde_json::from_str(&entree).context("l'entrée n'est pas du JSON")?;
            let manifeste = al_core::Manifest::charger(&brique)?;
            let debut = Instant::now();
            let resultat = al_runtime::executer(&brique, &manifeste, &fonction, &entree);
            let duree_ms = debut.elapsed().as_millis();
            let journal = journal::ouvrir(&cli.journal)?;
            let nom = &manifeste.brique.nom;
            match resultat {
                Ok(sortie) => {
                    journal.publier(
                        &Topic::publie("brique.executee")?,
                        nom,
                        &json!({"fonction": fonction, "entree": entree, "sortie": sortie, "duree_ms": duree_ms}),
                    )?;
                    println!("{}", serde_json::to_string_pretty(&sortie)?);
                    Ok(ExitCode::SUCCESS)
                }
                Err(e) => {
                    journal.publier(
                        &Topic::publie("brique.echouee")?,
                        nom,
                        &json!({"fonction": fonction, "entree": entree, "erreur": e.to_string(), "duree_ms": duree_ms}),
                    )?;
                    eprintln!("❌ {e}");
                    Ok(ExitCode::FAILURE)
                }
            }
        }
        Commande::Journal { topic, limite } => {
            let motif = topic.as_deref().map(Topic::motif).transpose()?;
            for e in journal::ouvrir(&cli.journal)?.lire(motif.as_ref(), limite)? {
                println!(
                    "#{} {} {} [{}] {}",
                    e.id, e.horodatage, e.topic, e.source, e.donnees
                );
            }
            Ok(ExitCode::SUCCESS)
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
