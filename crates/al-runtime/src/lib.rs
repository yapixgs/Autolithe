//! L'exécuteur : lance une fonction exportée par une brique WebAssembly.
//!
//! - **Bac à sable** : la brique est un composant WebAssembly. Elle n'a accès à
//!   rien d'autre qu'à ce que le noyau lui donne.
//! - **Droits** : seuls les dossiers de `droits.fichiers` sont visibles, en
//!   lecture seule. Ni réseau, ni variables d'environnement.
//! - **Quotas** : `execution.memoire_mio` (toutes mémoires confondues),
//!   `execution.carburant_millions` (calcul) et `execution.duree_max_s` (temps réel).
//! - **Tuyaux typés** : l'entrée JSON est vérifiée contre le type WIT avant
//!   l'appel, la sortie est convertie en JSON.

mod valeurs;
pub mod web;

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use al_core::Manifest;
use serde_json::Value;
use wasmtime::component::types::ComponentItem;
use wasmtime::component::{Component as Composant, Linker, ResourceTable, Val};
use wasmtime::{Config, Engine, ResourceLimiter, Store};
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
    #[error("contrat non pris en charge par les tuyaux : {0}")]
    Contrat(String),
    #[error("sortie invalide : {0}")]
    Sortie(String),
    #[error("délai dépassé : plus de {0} s")]
    Delai(u32),
}

struct Etat {
    wasi: WasiCtx,
    table: ResourceTable,
    limites: Limites,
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
/// L'appel tourne dans un fil à part : au-delà de `execution.duree_max_s`, il est
/// abandonné et l'erreur [`ExecutionError::Delai`] est rendue.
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
    let racine = dossier
        .canonicalize()
        .map_err(|e| ExecutionError::Droit(format!("{} : {e}", dossier.display())))?;
    let composant = confiner(&racine, &execution.composant)?;
    let preouverts = manifeste
        .droits
        .fichiers
        .iter()
        .map(|f| Ok((confiner(&racine, Path::new(f))?, f.clone())))
        .collect::<Result<Vec<_>, ExecutionError>>()?;

    let quotas = Quotas {
        octets: usize::try_from(execution.memoire_mio).expect("u32 tient dans usize") << 20,
        carburant: execution.carburant_millions.saturating_mul(1_000_000),
    };
    let fonction = fonction.to_owned();
    let entree = entree.clone();
    let (envoi, reception) = mpsc::channel();
    std::thread::spawn(move || {
        let resultat = appeler(&composant, &preouverts, quotas, &fonction, &entree);
        // Le récepteur a pu abandonner après le délai : rien à faire alors.
        let _ = envoi.send(resultat);
    });
    let delai = Duration::from_secs(u64::from(execution.duree_max_s));
    match reception.recv_timeout(delai) {
        Ok(resultat) => resultat,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(ExecutionError::Delai(execution.duree_max_s)),
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("le fil d'exécution a paniqué"),
    }
}

/// Une fonction exportée par une brique, avec les schémas JSON de ses tuyaux.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Signature {
    pub fonction: String,
    /// Schéma de l'entrée : un objet {"paramètre": valeur}.
    pub entree: Value,
    /// Schéma de la sortie, `null` si la fonction ne rend rien.
    pub sortie: Value,
}

/// Les fonctions exportées par la brique, lues dans son composant sans l'exécuter.
/// Les fonctions dont un type ne passe pas dans un tuyau sont ignorées.
///
/// # Panics
///
/// Si wasmtime refuse sa configuration par défaut.
pub fn signatures(dossier: &Path, manifeste: &Manifest) -> Result<Vec<Signature>, ExecutionError> {
    let execution = manifeste
        .execution
        .as_ref()
        .ok_or_else(|| ExecutionError::PasExecutable(manifeste.brique.nom.clone()))?;
    let racine = dossier
        .canonicalize()
        .map_err(|e| ExecutionError::Droit(format!("{} : {e}", dossier.display())))?;
    let chemin = confiner(&racine, &execution.composant)?;
    let moteur = Engine::default();
    let composant = Composant::from_file(&moteur, chemin).map_err(ExecutionError::Chargement)?;
    let mut signatures = Vec::new();
    for (nom, export) in composant.component_type().exports(&moteur) {
        let ComponentItem::ComponentFunc(ty) = export.ty else {
            continue;
        };
        let parametres: Vec<_> = ty.params().collect();
        let resultats: Vec<_> = ty.results().collect();
        if parametres
            .iter()
            .map(|(_, t)| t)
            .chain(&resultats)
            .any(|t| valeurs::pris_en_charge(t).is_err())
        {
            continue;
        }
        let entree = serde_json::json!({
            "type": "object",
            "properties": parametres.iter().map(|(n, t)| ((*n).to_owned(), valeurs::schema(t))).collect::<serde_json::Map<_, _>>(),
            "required": parametres.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            "additionalProperties": false,
        });
        let sortie = match resultats.as_slice() {
            [] => Value::Null,
            [seul] => valeurs::schema(seul),
            plusieurs => {
                serde_json::json!({"type": "array", "prefixItems": plusieurs.iter().map(valeurs::schema).collect::<Vec<_>>()})
            }
        };
        signatures.push(Signature {
            fonction: nom.to_owned(),
            entree,
            sortie,
        });
    }
    Ok(signatures)
}

#[derive(Clone, Copy)]
pub(crate) struct Quotas {
    pub(crate) octets: usize,
    pub(crate) carburant: u64,
}

/// Résout `relatif` dans la brique et refuse tout ce qui en sort, y compris par
/// un lien symbolique.
pub(crate) fn confiner(racine: &Path, relatif: &Path) -> Result<PathBuf, ExecutionError> {
    let sort = || ExecutionError::Droit(format!("`{}` sort de la brique", relatif.display()));
    if relatif.is_absolute() || relatif.components().any(|c| c == Component::ParentDir) {
        return Err(sort());
    }
    let reel = racine
        .join(relatif)
        .canonicalize()
        .map_err(|e| ExecutionError::Droit(format!("`{}` : {e}", relatif.display())))?;
    if !reel.starts_with(racine) {
        return Err(sort());
    }
    Ok(reel)
}

fn appeler(
    composant: &Path,
    preouverts: &[(PathBuf, String)],
    quotas: Quotas,
    fonction: &str,
    entree: &Value,
) -> Result<Value, ExecutionError> {
    let mut config = Config::new();
    config.consume_fuel(true);
    let moteur = Engine::new(&config).expect("configuration wasmtime valide");
    let composant = Composant::from_file(&moteur, composant).map_err(ExecutionError::Chargement)?;

    let mut wasi = WasiCtxBuilder::new();
    wasi.inherit_stderr();
    for (hote, invite) in preouverts {
        wasi.preopened_dir(hote, invite, FsPerms::ReadOnly)
            .map_err(|e| ExecutionError::Droit(format!("`{invite}` : {e:#}")))?;
    }

    let mut store = Store::new(
        &moteur,
        Etat {
            wasi: wasi.build(),
            table: ResourceTable::new(),
            limites: Limites::new(quotas.octets),
        },
    );
    store.limiter(|etat| &mut etat.limites);
    store
        .set_fuel(quotas.carburant)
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
    for t in ty.results() {
        valeurs::pris_en_charge(&t).map_err(ExecutionError::Contrat)?;
    }
    let parametres = parametres(&ty, entree).map_err(ExecutionError::Entree)?;
    let mut resultats = vec![Val::Bool(false); ty.results().len()];
    func.call(&mut store, &parametres, &mut resultats)
        .map_err(ExecutionError::Piege)?;

    let sortie = resultats
        .iter()
        .map(valeurs::vers_json)
        .collect::<Result<Vec<_>, _>>()
        .map_err(ExecutionError::Sortie)?;
    Ok(match <[Value; 1]>::try_from(sortie) {
        Ok([seule]) => seule,
        Err(sortie) if sortie.is_empty() => Value::Null,
        Err(plusieurs) => Value::Array(plusieurs),
    })
}

/// Plafonds du bac à sable : la mémoire est comptée **au total** sur toutes les
/// mémoires linéaires, et les tables sont bornées.
pub(crate) struct Limites {
    octets_max: usize,
    octets_utilises: usize,
}

/// Plafond d'éléments par table.
const ELEMENTS_DE_TABLE_MAX: usize = 100_000;
/// Plafond d'instances, de mémoires et de tables par brique.
const OBJETS_MAX: usize = 100;

impl Limites {
    pub(crate) fn new(octets_max: usize) -> Self {
        Self {
            octets_max,
            octets_utilises: 0,
        }
    }
}

impl ResourceLimiter for Limites {
    fn memory_growing(
        &mut self,
        actuel: usize,
        voulu: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let apres = self.octets_utilises - actuel + voulu;
        if apres > self.octets_max {
            return Ok(false);
        }
        self.octets_utilises = apres;
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _actuel: usize,
        voulu: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(voulu <= ELEMENTS_DE_TABLE_MAX)
    }

    fn instances(&self) -> usize {
        OBJETS_MAX
    }

    fn tables(&self) -> usize {
        OBJETS_MAX
    }

    fn memories(&self) -> usize {
        OBJETS_MAX
    }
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
