//! L'exécuteur : lance une fonction exportée par une brique WebAssembly.
//!
//! - **Bac à sable** : la brique est un composant WebAssembly. Elle n'a accès à
//!   rien d'autre qu'à ce que le noyau lui donne.
//! - **Droits** : seuls les dossiers de `droits.fichiers` sont visibles, en
//!   lecture seule. Ni réseau, ni variables d'environnement.
//! - **Quotas** : `execution.memoire_mio` et `execution.carburant_millions`.
//! - **Tuyaux typés** : l'entrée JSON est vérifiée contre le type WIT avant
//!   l'appel, la sortie est convertie en JSON.

mod valeurs;

use std::path::{Component, Path};

use al_core::Manifest;
use serde_json::Value;
use wasmtime::component::{Component as Composant, Linker, ResourceTable, Val};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

#[derive(Debug, thiserror::Error)]
pub enum ExecutionError {
    #[error("la brique `{0}` ne déclare pas de section [execution]")]
    PasExecutable(String),
    #[error("droit refusé : {0}")]
    Droit(String),
    #[error("la brique n'exporte pas de fonction `{0}`")]
    FonctionInconnue(String),
    #[error("entrée refusée par le contrat : {0}")]
    Entree(String),
    #[error("chargement du composant : {0:#}")]
    Chargement(wasmtime::Error),
    #[error("la brique a échoué : {0:#}")]
    Piege(wasmtime::Error),
}

struct Etat {
    wasi: WasiCtx,
    table: ResourceTable,
    limites: StoreLimits,
}

impl WasiView for Etat {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

/// Appelle `fonction` de la brique du dossier `dossier` avec `entree`, un objet
/// JSON dont les clés sont les noms des paramètres WIT. Rend la sortie en JSON :
/// la valeur du résultat, ou `null` si la fonction ne rend rien.
///
/// # Panics
///
/// Si wasmtime refuse une configuration fixe du noyau (carburant, liaison WASI).
pub fn executer(
    dossier: &Path,
    manifeste: &Manifest,
    fonction: &str,
    entree: &Value,
) -> Result<Value, ExecutionError> {
    let execution = manifeste
        .execution
        .as_ref()
        .ok_or_else(|| ExecutionError::PasExecutable(manifeste.brique.nom.clone()))?;

    let mut config = Config::new();
    config.consume_fuel(true);
    let moteur = Engine::new(&config).expect("configuration wasmtime valide");
    let composant = Composant::from_file(&moteur, dossier.join(&execution.composant))
        .map_err(ExecutionError::Chargement)?;

    let mut wasi = WasiCtxBuilder::new();
    wasi.inherit_stderr();
    for fichier in &manifeste.droits.fichiers {
        let relatif = Path::new(fichier);
        if relatif.is_absolute() || relatif.components().any(|c| c == Component::ParentDir) {
            return Err(ExecutionError::Droit(format!(
                "`{fichier}` sort de la brique"
            )));
        }
        wasi.preopened_dir(dossier.join(relatif), fichier, FsPerms::ReadOnly)
            .map_err(|e| ExecutionError::Droit(format!("`{fichier}` : {e:#}")))?;
    }

    let octets = usize::try_from(execution.memoire_mio).expect("u32 tient dans usize") << 20;
    let mut store = Store::new(
        &moteur,
        Etat {
            wasi: wasi.build(),
            table: ResourceTable::new(),
            limites: StoreLimitsBuilder::new().memory_size(octets).build(),
        },
    );
    store.limiter(|etat| &mut etat.limites);
    store
        .set_fuel(execution.carburant_millions.saturating_mul(1_000_000))
        .expect("le carburant est activé");

    let mut liens = Linker::new(&moteur);
    wasmtime_wasi::p2::add_to_linker_sync(&mut liens).expect("liaison WASI");
    let instance = liens
        .instantiate(&mut store, &composant)
        .map_err(ExecutionError::Chargement)?;
    let func = instance
        .get_func(&mut store, fonction)
        .ok_or_else(|| ExecutionError::FonctionInconnue(fonction.to_owned()))?;

    let ty = func.ty(&store);
    let parametres = parametres(&ty, entree).map_err(ExecutionError::Entree)?;
    let mut resultats = vec![Val::Bool(false); ty.results().len()];
    func.call(&mut store, &parametres, &mut resultats)
        .map_err(ExecutionError::Piege)?;

    Ok(match resultats.as_slice() {
        [] => Value::Null,
        [seul] => valeurs::vers_json(seul),
        plusieurs => Value::Array(plusieurs.iter().map(valeurs::vers_json).collect()),
    })
}

fn parametres(
    ty: &wasmtime::component::types::ComponentFunc,
    entree: &Value,
) -> Result<Vec<Val>, String> {
    let objet = entree.as_object().ok_or_else(|| {
        format!("l'entrée doit être un objet {{\"paramètre\": valeur}}, reçu {entree}")
    })?;
    let attendus: Vec<_> = ty.params().collect();
    if let Some(inconnu) = objet.keys().find(|k| !attendus.iter().any(|(n, _)| n == k)) {
        return Err(format!("{inconnu} : paramètre inconnu"));
    }
    attendus
        .iter()
        .map(|(nom, t)| {
            let v = objet
                .get(*nom)
                .ok_or_else(|| format!("{nom} : paramètre manquant"))?;
            valeurs::vers_val(v, t, nom)
        })
        .collect()
}
