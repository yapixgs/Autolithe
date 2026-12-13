//! `al` : la ligne de commande d'Autolithe.

mod journal;
mod sortie;

use std::path::{Path, PathBuf};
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
    /// Confie une intention aux agents : l'architecte la découpe en tâches, le
    /// développeur réalise chacune, le noyau vérifie chaque brique.
    Demander {
        /// L'intention, en langage naturel.
        intention: String,
        /// Brique racine (le noyau et ses sous-briques, dont les agents).
        #[arg(long, default_value = ".")]
        racine: PathBuf,
        /// Profils des modèles et agents autorisés (par défaut : `<racine>/modeles.toml`).
        #[arg(long)]
        modeles: Option<PathBuf>,
    },
    /// Sert le pupitre web : graphe des briques, détail, journal en direct, intentions.
    Pupitre {
        /// Brique racine.
        #[arg(long, default_value = ".")]
        racine: PathBuf,
        /// Adresse d'écoute. Par défaut, seulement la machine locale (tunnel SSH).
        #[arg(long, default_value = "127.0.0.1:7878")]
        adresse: std::net::SocketAddr,
        /// Profils des modèles et agents (par défaut : `<racine>/modeles.toml` s'il existe).
        #[arg(long)]
        modeles: Option<PathBuf>,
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
        /// Le gabarit dont la brique suit la forme.
        #[arg(long)]
        gabarit: String,
        /// Dossier de la brique parente.
        #[arg(long, default_value = ".")]
        dans: PathBuf,
    },
}

fn demander(cli: &Cli, intention: &str, racine: &Path, modeles: &Path) -> anyhow::Result<ExitCode> {
    let mut profils = al_harnais::Profils::charger(modeles).map_err(|e| anyhow!(e))?;
    let atelier = al_atelier::Atelier::new(
        racine.to_path_buf(),
        journal::ouvrir(&cli.journal)?,
        isolation(&cli.moteur, cli.sans_isolation),
    );
    let agents = profils.agents.clone();
    let bilan =
        al_harnais::demander(&atelier, &mut profils, &agents, intention).map_err(|e| anyhow!(e))?;
    println!("{}", serde_json::to_string_pretty(&bilan)?);
    Ok(if bilan["reussie"] == true {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run(cli: &Cli, brique: &Path, fonction: &str, entree: &str) -> anyhow::Result<ExitCode> {
    let entree: serde_json::Value =
        serde_json::from_str(entree).context("l'entrée n'est pas du JSON")?;
    let manifeste = al_core::Manifest::charger(brique)?;
    let journal = journal::ouvrir(&cli.journal)?;
    match al_atelier::executer_et_publier(&journal, brique, &manifeste, fonction, &entree) {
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

fn pupitre(
    cli: &Cli,
    racine: &Path,
    adresse: std::net::SocketAddr,
    modeles: Option<&Path>,
) -> anyhow::Result<ExitCode> {
    let modeles = modeles
        .map(Path::to_path_buf)
        .or_else(|| Some(racine.join("modeles.toml")).filter(|m| m.is_file()));
    let config = al_web::Config {
        racine: racine.to_path_buf(),
        journal: cli.journal.clone(),
        isolation: isolation(&cli.moteur, cli.sans_isolation),
        modeles,
    };
    journal::ouvrir(&cli.journal)?;
    println!("pupitre : http://{adresse}");
    tokio::runtime::Runtime::new()?.block_on(al_web::servir(config, adresse))?;
    Ok(ExitCode::SUCCESS)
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
    match &cli.commande {
        Commande::Verifier {
            chemin,
            conformite,
            json,
        } => {
            let rapport = al_verifier::verifier(
                chemin,
                &al_verifier::Options {
                    executer: !*conformite,
                    isolation: isolation(&cli.moteur, cli.sans_isolation),
                    gabarits: al_gabarit::trouver(chemin),
                },
            );
            if *json {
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
        } => run(&cli, brique, fonction, entree),
        Commande::Journal { topic, limite } => {
            let motif = topic.as_deref().map(Topic::motif).transpose()?;
            for e in journal::ouvrir(&cli.journal)?.lire(motif.as_ref(), *limite)? {
                println!(
                    "#{} {} {} [{}] {}",
                    e.id, e.horodatage, e.topic, e.source, e.donnees
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commande::Demander {
            intention,
            racine,
            modeles,
        } => demander(
            &cli,
            intention,
            racine,
            &modeles
                .clone()
                .unwrap_or_else(|| racine.join("modeles.toml")),
        ),
        Commande::Mcp { racine } => {
            let atelier = al_atelier::Atelier::new(
                racine.clone(),
                journal::ouvrir(&cli.journal)?,
                isolation(&cli.moteur, cli.sans_isolation),
            );
            al_atelier::mcp::servir(&atelier, std::io::stdin().lock(), std::io::stdout().lock())?;
            Ok(ExitCode::SUCCESS)
        }
        Commande::Pupitre {
            racine,
            adresse,
            modeles,
        } => pupitre(&cli, racine, *adresse, modeles.as_deref()),
        Commande::Schema => {
            let schema = schemars::schema_for!(al_core::Manifest);
            println!("{}", serde_json::to_string_pretty(&schema)?);
            Ok(ExitCode::SUCCESS)
        }
        Commande::Nouveau { nom, gabarit, dans } => {
            let gabarits = al_gabarit::trouver(dans).ok_or_else(|| {
                anyhow!(
                    "aucun noyau avec un dossier `gabarits` au-dessus de {}",
                    dans.display()
                )
            })?;
            let chemin = al_atelier::nouveau::creer(dans, &gabarits, gabarit, nom)
                .map_err(|e| anyhow!(e))?;
            println!("brique créée : {}", chemin.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}
