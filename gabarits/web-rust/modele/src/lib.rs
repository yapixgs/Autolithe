//! {nom} : à écrire, une phrase qui dit ce que sert la brique.

use wasi::http::types::{Fields, IncomingRequest, OutgoingBody, OutgoingResponse, ResponseOutparam};

/// La brique : répond aux requêtes HTTP.
struct Brique;

impl wasi::exports::http::incoming_handler::Guest for Brique {
    fn handle(requete: IncomingRequest, sortie: ResponseOutparam) {
        repondre(&requete, sortie);
    }
}

wasi::http::proxy::export!(Brique);

/// Transmet la page correspondant à la requête.
fn repondre(requete: &IncomingRequest, sortie: ResponseOutparam) {
    let chemin = requete.path_with_query().unwrap_or_default();
    let (statut, corps) = page(&chemin);
    let entetes = Fields::from_list(&[("content-type".to_owned(), b"text/html; charset=utf-8".to_vec())])
        .expect("en-tête valide");
    let reponse = OutgoingResponse::new(entetes);
    reponse.set_status_code(statut).expect("statut valide");
    let flux = reponse.body().expect("corps unique");
    ResponseOutparam::set(sortie, Ok(reponse));
    let ecriture = flux.write().expect("flux unique");
    ecriture.blocking_write_and_flush(corps.as_bytes()).expect("écriture");
    drop(ecriture);
    OutgoingBody::finish(flux, None).expect("fin du corps");
}

/// La page d'un chemin : 200 pour `/`, 404 sinon.
fn page(chemin: &str) -> (u16, String) {
    match chemin {
        "/" | "" => (200, "<h1>Bonjour</h1>".to_owned()),
        _ => (404, format!("<h1>Introuvable : {chemin}</h1>")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accueil_et_introuvable() {
        assert_eq!(page("/").0, 200);
        assert_eq!(page("/x").0, 404);
    }
}
