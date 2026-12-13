//! accueil : la page d'accueil d'Autolithe, servie par le noyau.

use wasi::http::types::{
    Fields, IncomingRequest, OutgoingBody, OutgoingResponse, ResponseOutparam,
};

/// Une réponse : statut, type de contenu et corps.
struct Page {
    statut: u16,
    type_contenu: &'static str,
    corps: String,
}

/// La brique : répond aux requêtes HTTP.
struct Brique;

impl wasi::exports::http::incoming_handler::Guest for Brique {
    fn handle(requete: IncomingRequest, sortie: ResponseOutparam) {
        repondre(&requete, sortie);
    }
}

wasi::http::proxy::export!(Brique);

/// Transmet la page correspondant au chemin de la requête.
fn repondre(requete: &IncomingRequest, sortie: ResponseOutparam) {
    let chemin = requete.path_with_query().unwrap_or_default();
    let page = page(&chemin);
    let entetes = Fields::from_list(&[(
        "content-type".to_owned(),
        page.type_contenu.as_bytes().to_vec(),
    )])
    .expect("en-tête valide");
    let reponse = OutgoingResponse::new(entetes);
    reponse.set_status_code(page.statut).expect("statut valide");
    let flux = reponse.body().expect("corps unique");
    ResponseOutparam::set(sortie, Ok(reponse));
    let ecriture = flux.write().expect("flux unique");
    ecriture
        .blocking_write_and_flush(page.corps.as_bytes())
        .expect("écriture");
    drop(ecriture);
    OutgoingBody::finish(flux, None).expect("fin du corps");
}

/// La page d'un chemin.
fn page(chemin: &str) -> Page {
    match chemin.split('?').next().unwrap_or_default() {
        "/" | "" => Page {
            statut: 200,
            type_contenu: "text/html; charset=utf-8",
            corps: accueil(),
        },
        "/etat" => Page {
            statut: 200,
            type_contenu: "application/json",
            corps: r#"{"etat":"nominal"}"#.to_owned(),
        },
        autre => Page {
            statut: 404,
            type_contenu: "text/plain; charset=utf-8",
            corps: format!("introuvable : {autre}"),
        },
    }
}

/// Le HTML de la page d'accueil.
fn accueil() -> String {
    concat!(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\">",
        "<title>AUTOLITHE</title><style>",
        "body{margin:0;min-height:100vh;display:grid;place-items:center;background:#050506;",
        "color:#ffd2a8;font-family:ui-monospace,monospace}",
        "h1{color:#ff7a1a;letter-spacing:.5em;text-shadow:0 0 18px rgba(255,122,26,.6)}",
        "p{letter-spacing:.2em;text-transform:uppercase;font-size:12px;color:#9b7458}",
        "</style></head><body><main><h1>◆ AUTOLITHE</h1>",
        "<p>brique web · niveau 1 · servie par le noyau</p></main></body></html>"
    )
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_page_d_accueil() {
        let p = page("/");
        assert_eq!(p.statut, 200);
        assert!(p.corps.contains("AUTOLITHE"));
    }

    #[test]
    fn l_etat_et_l_introuvable() {
        assert_eq!(page("/etat?x=1").corps, r#"{"etat":"nominal"}"#);
        assert_eq!(page("/rien").statut, 404);
    }
}
