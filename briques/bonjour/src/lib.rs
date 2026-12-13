//! bonjour : salue quelqu'un dans sa langue, et sert à éprouver les quotas du noyau.

wit_bindgen::generate!({ world: "bonjour", path: "wit" });

/// La brique : implémente le contrat `wit/monde.wit`.
struct Brique;

impl Guest for Brique {
    fn saluer(qui: Salutation) -> Result<String, String> {
        saluer(&qui)
    }

    fn tourner() {
        tourner();
    }

    fn dormir() {
        dormir();
    }
}

export!(Brique);

/// Salue `qui` dans sa langue ; refuse un nom vide.
fn saluer(qui: &Salutation) -> Result<String, String> {
    if qui.nom.trim().is_empty() {
        return Err("nom vide".to_owned());
    }
    Ok(match qui.langue {
        Langue::Fr => format!("Bonjour, {} !", qui.nom),
        Langue::En => format!("Hello, {}!", qui.nom),
    })
}

/// Boucle sans fin : le quota de carburant doit l'arrêter.
fn tourner() {
    let mut n: u64 = 0;
    loop {
        n = std::hint::black_box(n.wrapping_add(1));
    }
}

/// Attend une heure : le délai de temps réel doit l'arrêter.
fn dormir() {
    std::thread::sleep(std::time::Duration::from_secs(3600));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salutation(nom: &str, langue: Langue) -> Salutation {
        Salutation {
            nom: nom.to_owned(),
            langue,
        }
    }

    #[test]
    fn salue_en_francais_et_en_anglais() {
        assert_eq!(
            saluer(&salutation("Yann", Langue::Fr)),
            Ok("Bonjour, Yann !".to_owned())
        );
        assert_eq!(
            saluer(&salutation("Yann", Langue::En)),
            Ok("Hello, Yann!".to_owned())
        );
    }

    #[test]
    fn refuse_un_nom_vide() {
        assert!(saluer(&salutation(" ", Langue::Fr)).is_err());
    }
}
