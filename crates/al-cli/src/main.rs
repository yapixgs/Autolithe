//! `al` : la ligne de commande d'Autolithe.

mod journal;
mod sortie;

use std::path::PathBuf;
use std::process::ExitCode;

use al_core::Topic;
use anyhow::{Context, anyhow};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "al",
    version,
    about = "Autolithe : le système qui se construit lui-même"
)]
struct Cli {
    /// Moteur de conteneurs pour isoler les commandes des briques.
    #[arg(long, global = true, default_value = "podman")]
    moteur: String,
    /// Lancer les commandes des briques directement sur la machine, sans conteneur.
    /// Réservé au code de confiance.
    #[arg(long, global = true)]
    sans_isolation: bool,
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
    /// Sert l'atelier en MCP sur stdio : l'IA utilise les briques comme outils.
    Mcp {
        /// Brique racine (le noyau et ses sous-briques).
        #[arg(default_value = ".")]
        racine: PathBuf,
    },
    /// Crée une nouvelle brique conforme dans `briques/<nom>`.
    Nouveau {
        /// Nom de la brique, en kebab-case.
        nom: String,
        /// Dossier de la brique parente.
        #[arg(long, default_value = ".")]
        dans: PathBuf,
    },
}

fn isolation(moteur: &str, sans: bool) -> al_verifier::Isolation {
    if sans {
        al_verifier::Isolation::Aucune
    } else {
        al_verifier::Isolation::Conteneur {
            moteur: moteur.to_owned(),
        }
    }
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
                &al_verifier::Options {
                    executer: !conformite,
                    isolation: isolation(&cli.moteur, cli.sans_isolation),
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
            let journal = journal::ouvrir(&cli.journal)?;
            match al_atelier::executer_et_publier(&journal, &brique, &manifeste, &fonction, &entree)
            {
                Ok(sortie) => {
                    println!("{}", serde_json::to_string_pretty(&sortie)?);
                    Ok(ExitCode::SUCCESS)
                }
                Err(e) => {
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
        Commande::Mcp { racine } => {
            let atelier = al_atelier::Atelier::new(
                racine,
                journal::ouvrir(&cli.journal)?,
                isolation(&cli.moteur, cli.sans_isolation),
            );
            al_atelier::mcp::servir(&atelier, std::io::stdin().lock(), std::io::stdout().lock())?;
            Ok(ExitCode::SUCCESS)
        }
        Commande::Schema => {
            let schema = schemars::schema_for!(al_core::Manifest);
            println!("{}", serde_json::to_string_pretty(&schema)?);
            Ok(ExitCode::SUCCESS)
        }
        Commande::Nouveau { nom, dans } => {
            let chemin = al_atelier::nouveau::creer(&dans, &nom).map_err(|e| anyhow!(e))?;
            println!("brique créée : {}", chemin.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}
