//! {nom} : à écrire, une phrase qui dit ce que fait la brique.

wit_bindgen::generate!({ world: "{nom}", path: "wit" });

/// La brique : implémente le contrat `wit/monde.wit`.
struct Brique;

impl Guest for Brique {
    fn executer(entree: String) -> Result<String, String> {
        executer(&entree)
    }
}

export!(Brique);

/// À écrire : la logique de `executer`.
fn executer(entree: &str) -> Result<String, String> {
    if entree.is_empty() {
        return Err("entrée vide".to_owned());
    }
    Ok(entree.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renvoie_l_entree() {
        assert_eq!(executer("x"), Ok("x".to_owned()));
    }

    #[test]
    fn refuse_une_entree_vide() {
        assert!(executer("").is_err());
    }
}
