//! Les briques `web` : un composant WebAssembly qui implémente le monde standard
//! `wasi:http/proxy` (il reçoit une requête HTTP, il rend une réponse).
//!
//! Même bac à sable que les outils : quotas de mémoire, de calcul et de durée,
//! seuls les dossiers de `droits.fichiers` sont visibles (lecture seule). Une
//! brique web **ne peut faire aucune requête sortante** : le noyau refuse tout
//! envoi (et n'embarque même pas de client HTTP pour les briques).

use std::path::Path;

use al_core::Manifest;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use wasmtime::component::{Component as Composant, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store};
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::p2::bindings::ProxyPre;
use wasmtime_wasi_http::p2::bindings::http::types::{ErrorCode, Scheme};
use wasmtime_wasi_http::{WasiBody, WasiHttpCtx, WasiHttpCtxView, WasiHttpHooks, WasiHttpView};

use crate::{ExecutionError, Limites, Quotas, confiner};

/// Taille maximale du corps d'une requête transmise à une brique.
pub const CORPS_MAX: usize = 4 * 1024 * 1024;

/// Une réponse rendue par une brique web.
#[derive(Debug)]
pub struct Reponse {
    pub statut: u16,
    pub entetes: Vec<(String, Vec<u8>)>,
    pub corps: Bytes,
}

/// Une brique web compilée, prête à répondre (une instance neuve par requête).
pub struct BriqueWeb {
    pre: ProxyPre<EtatWeb>,
    preouverts: Vec<(std::path::PathBuf, String)>,
    quotas: Quotas,
    duree: std::time::Duration,
}

struct EtatWeb {
    wasi: WasiCtx,
    http: WasiHttpCtx,
    table: ResourceTable,
    limites: Limites,
    crochets: SansSortie,
}

impl WasiView for EtatWeb {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl WasiHttpView for EtatWeb {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            ctx: &mut self.http,
            table: &mut self.table,
            hooks: &mut self.crochets,
        }
    }
}

/// Refuse toute requête sortante : une brique web répond, elle n'appelle pas.
struct SansSortie;

impl WasiHttpHooks for SansSortie {
    fn send_request(
        &mut self,
        _requete: hyper::Request<WasiBody>,
        _options: Option<wasmtime_wasi_http::RequestOptions>,
        _fut: Box<dyn Future<Output = Result<(), wasmtime_wasi_http::Error>> + Send>,
    ) -> Box<
        dyn Future<
                Output = wasmtime_wasi_http::Result<(
                    hyper::Response<WasiBody>,
                    Box<dyn Future<Output = Result<(), wasmtime_wasi_http::Error>> + Send>,
                )>,
            > + Send,
    > {
        Box::new(async { Err(ErrorCode::HttpRequestDenied.into()) })
    }
}

impl BriqueWeb {
    /// Compile la brique web du dossier `dossier`.
    pub fn charger(dossier: &Path, manifeste: &Manifest) -> Result<Self, ExecutionError> {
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

        let mut config = Config::new();
        config.consume_fuel(true);
        let moteur = Engine::new(&config).expect("configuration wasmtime valide");
        let composant =
            Composant::from_file(&moteur, composant).map_err(ExecutionError::Chargement)?;
        let mut liens = Linker::new(&moteur);
        wasmtime_wasi::p2::add_to_linker_async(&mut liens).expect("liaison WASI");
        wasmtime_wasi_http::p2::add_only_http_to_linker_async(&mut liens)
            .expect("liaison WASI HTTP");
        let pre = liens
            .instantiate_pre(&composant)
            .and_then(ProxyPre::new)
            .map_err(ExecutionError::Chargement)?;
        Ok(Self {
            pre,
            preouverts,
            quotas: Quotas {
                octets: usize::try_from(execution.memoire_mio).expect("u32 tient dans usize") << 20,
                carburant: execution.carburant_millions.saturating_mul(1_000_000),
            },
            duree: std::time::Duration::from_secs(u64::from(execution.duree_max_s)),
        })
    }

    /// Répond à la requête `requete` (son corps déjà lu, au plus [`CORPS_MAX`]).
    pub async fn repondre(
        &self,
        requete: hyper::Request<Bytes>,
    ) -> Result<Reponse, ExecutionError> {
        tokio::time::timeout(self.duree, self.repondre_sans_delai(requete))
            .await
            .map_err(|_| {
                ExecutionError::Delai(u32::try_from(self.duree.as_secs()).unwrap_or(u32::MAX))
            })?
    }

    async fn repondre_sans_delai(
        &self,
        requete: hyper::Request<Bytes>,
    ) -> Result<Reponse, ExecutionError> {
        let mut wasi = WasiCtxBuilder::new();
        wasi.inherit_stderr();
        for (hote, invite) in &self.preouverts {
            wasi.preopened_dir(hote, invite, FsPerms::ReadOnly)
                .map_err(|e| ExecutionError::Droit(format!("`{invite}` : {e:#}")))?;
        }
        let mut store = Store::new(
            self.pre.engine(),
            EtatWeb {
                wasi: wasi.build(),
                http: WasiHttpCtx::new(),
                table: ResourceTable::new(),
                limites: Limites::new(self.quotas.octets),
                crochets: SansSortie,
            },
        );
        store.limiter(|etat| &mut etat.limites);
        store
            .set_fuel(self.quotas.carburant)
            .expect("le carburant est activé");

        let (envoi, reception) = tokio::sync::oneshot::channel();
        let requete = requete.map(Full::new);
        let requete = store
            .data_mut()
            .http()
            .new_incoming_request(Scheme::Http, requete)
            .map_err(ExecutionError::Piege)?;
        let sortie = store
            .data_mut()
            .http()
            .new_response_outparam(envoi)
            .map_err(ExecutionError::Piege)?;
        let pre = self.pre.clone();
        let tache = tokio::task::spawn(async move {
            let proxy = pre.instantiate_async(&mut store).await?;
            proxy
                .wasi_http_incoming_handler()
                .call_handle(&mut store, requete, sortie)
                .await
        });

        let reponse = match reception.await {
            Ok(Ok(r)) => r,
            Ok(Err(code)) => {
                return Err(ExecutionError::Sortie(format!(
                    "la brique a répondu une erreur : {code:?}"
                )));
            }
            Err(_) => {
                let raison = match tache.await {
                    Ok(Ok(())) => "la brique n'a pas donné de réponse".to_owned(),
                    Ok(Err(e)) => format!("{e:#}"),
                    Err(e) => format!("{e}"),
                };
                return Err(ExecutionError::Piege(wasmtime::Error::msg(raison)));
            }
        };
        let (parties, corps) = reponse.into_parts();
        let corps = corps
            .collect()
            .await
            .map_err(|e| ExecutionError::Sortie(format!("corps de la réponse : {e:?}")))?
            .to_bytes();
        let _ = tache.await;
        Ok(Reponse {
            statut: parties.status.as_u16(),
            entetes: parties
                .headers
                .iter()
                .map(|(n, v)| (n.as_str().to_owned(), v.as_bytes().to_vec()))
                .collect(),
            corps,
        })
    }
}
