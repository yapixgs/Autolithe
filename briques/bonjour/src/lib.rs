//! La brique `bonjour`.

wit_bindgen::generate!({ world: "bonjour", path: "wit" });

struct Bonjour;

impl Guest for Bonjour {
    fn saluer(qui: Salutation) -> Result<String, String> {
        if qui.nom.trim().is_empty() {
            return Err("nom vide".to_owned());
        }
        Ok(match qui.langue {
            Langue::Fr => format!("Bonjour, {} !", qui.nom),
            Langue::En => format!("Hello, {}!", qui.nom),
        })
    }

    fn tourner() {
        let mut n: u64 = 0;
        loop {
            n = std::hint::black_box(n.wrapping_add(1));
        }
    }

    fn dormir() {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

export!(Bonjour);
