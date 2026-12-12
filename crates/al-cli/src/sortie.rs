//! Affichage lisible d'un rapport de vérification.

use al_verifier::{Etape, Rapport, Statut};

pub fn afficher(rapport: &Rapport, profondeur: usize) {
    let marge = "  ".repeat(profondeur);
    let nom = rapport.nom.as_deref().unwrap_or("?");
    let icone = if rapport.reussi() { "✅" } else { "❌" };
    println!("{marge}{icone} {nom} ({})", rapport.chemin.display());
    for etape in &rapport.etapes {
        let statut = match etape.statut {
            Statut::Reussie => "réussie",
            Statut::Echouee => "ÉCHOUÉE",
            Statut::Sautee => "sautée",
        };
        let nom_etape = match etape.etape {
            Etape::Conformite => "conformité",
            Etape::Proprete => "propreté",
            Etape::Verification => "vérification",
        };
        println!("{marge}   {nom_etape} : {statut}");
        for p in &etape.problemes {
            for (i, ligne) in p.message.lines().enumerate() {
                let tete = if i == 0 { p.code } else { "    " };
                println!("{marge}     {tete} {ligne}");
            }
        }
    }
    for sous in &rapport.sous_briques {
        afficher(sous, profondeur + 1);
    }
}
