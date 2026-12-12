//! Le journal d'événements : chaque publication sur un topic y est ajoutée,
//! jamais modifiée ni supprimée (des déclencheurs SQLite l'interdisent). C'est la
//! mémoire du système et la base du retour dans le temps.

use std::path::Path;

use al_core::Topic;
use rusqlite::{Connection, params};
use serde::Serialize;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS evenements (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    horodatage  TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    topic       TEXT    NOT NULL,
    source      TEXT    NOT NULL,
    donnees     TEXT    NOT NULL CHECK (json_valid(donnees))
);
CREATE TRIGGER IF NOT EXISTS evenements_immuables_maj
    BEFORE UPDATE ON evenements
    BEGIN SELECT RAISE(ABORT, 'le journal est en ajout seulement'); END;
CREATE TRIGGER IF NOT EXISTS evenements_immuables_suppr
    BEFORE DELETE ON evenements
    BEGIN SELECT RAISE(ABORT, 'le journal est en ajout seulement'); END;
";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evenement {
    pub id: i64,
    pub horodatage: String,
    pub topic: String,
    /// La brique qui a publié.
    pub source: String,
    pub donnees: serde_json::Value,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("journal : {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("journal corrompu, événement #{id} : {raison}")]
    Corrompu { id: i64, raison: String },
}

pub struct Journal {
    connexion: Connection,
}

impl Journal {
    /// Ouvre (ou crée) le journal du fichier `chemin`.
    pub fn ouvrir(chemin: &Path) -> Result<Self, JournalError> {
        let connexion = Connection::open(chemin)?;
        // Sans cela, `INSERT OR REPLACE` supprime une ligne sans déclencher le refus.
        connexion.execute_batch("PRAGMA recursive_triggers = ON;")?;
        connexion.execute_batch(SCHEMA)?;
        Ok(Self { connexion })
    }

    /// Ajoute un événement et rend son identifiant.
    pub fn publier(
        &self,
        topic: &Topic,
        source: &str,
        donnees: &serde_json::Value,
    ) -> Result<i64, JournalError> {
        self.connexion.execute(
            "INSERT INTO evenements (topic, source, donnees) VALUES (?1, ?2, ?3)",
            params![topic.to_string(), source, donnees.to_string()],
        )?;
        Ok(self.connexion.last_insert_rowid())
    }

    /// Les événements d'identifiant supérieur à `apres`, du plus ancien au plus
    /// récent, au plus `limite`.
    pub fn depuis(&self, apres: i64, limite: usize) -> Result<Vec<Evenement>, JournalError> {
        let mut requete = self.connexion.prepare(
            "SELECT id, horodatage, topic, source, donnees FROM evenements WHERE id > ?1 ORDER BY id LIMIT ?2",
        )?;
        let limite = i64::try_from(limite).unwrap_or(i64::MAX);
        let lignes = requete.query_map(params![apres, limite], |ligne| {
            Ok((
                ligne.get::<_, i64>(0)?,
                ligne.get::<_, String>(1)?,
                ligne.get::<_, String>(2)?,
                ligne.get::<_, String>(3)?,
                ligne.get::<_, String>(4)?,
            ))
        })?;
        let mut evenements = Vec::new();
        for ligne in lignes {
            let (id, horodatage, topic, source, donnees) = ligne?;
            let donnees = serde_json::from_str(&donnees).map_err(|e| JournalError::Corrompu {
                id,
                raison: e.to_string(),
            })?;
            evenements.push(Evenement {
                id,
                horodatage,
                topic,
                source,
                donnees,
            });
        }
        Ok(evenements)
    }

    /// Les `limite` derniers événements captés par `motif` (tous si `None`),
    /// du plus ancien au plus récent.
    pub fn lire(
        &self,
        motif: Option<&Topic>,
        limite: usize,
    ) -> Result<Vec<Evenement>, JournalError> {
        let mut requete = self.connexion.prepare(
            "SELECT id, horodatage, topic, source, donnees FROM evenements ORDER BY id DESC",
        )?;
        let lignes = requete.query_map([], |ligne| {
            Ok((
                ligne.get::<_, i64>(0)?,
                ligne.get::<_, String>(1)?,
                ligne.get::<_, String>(2)?,
                ligne.get::<_, String>(3)?,
                ligne.get::<_, String>(4)?,
            ))
        })?;
        let mut evenements = Vec::new();
        for ligne in lignes {
            if evenements.len() == limite {
                break;
            }
            let (id, horodatage, topic, source, donnees) = ligne?;
            let corrompu = |raison: String| JournalError::Corrompu { id, raison };
            let lu = Topic::publie(&topic).map_err(|e| corrompu(e.to_string()))?;
            if motif.is_none_or(|m| m.capte(&lu)) {
                let donnees =
                    serde_json::from_str(&donnees).map_err(|e| corrompu(e.to_string()))?;
                evenements.push(Evenement {
                    id,
                    horodatage,
                    topic,
                    source,
                    donnees,
                });
            }
        }
        evenements.reverse();
        Ok(evenements)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn journal() -> (tempfile::TempDir, Journal) {
        let d = tempfile::tempdir().unwrap();
        let j = Journal::ouvrir(&d.path().join("journal.sqlite3")).unwrap();
        (d, j)
    }

    #[test]
    fn publie_et_relit_dans_l_ordre() {
        let (_d, j) = journal();
        for i in 0..3 {
            j.publier(
                &Topic::publie("test.echoue").unwrap(),
                "bonjour",
                &json!({"i": i}),
            )
            .unwrap();
        }
        j.publier(
            &Topic::publie("brique.executee").unwrap(),
            "bonjour",
            &json!({}),
        )
        .unwrap();

        let tous = j.lire(None, 10).unwrap();
        assert_eq!(tous.len(), 4);
        assert_eq!(tous[0].donnees, json!({"i": 0}));
        assert_eq!(tous[3].topic, "brique.executee");

        let tests = j.lire(Some(&Topic::motif("test.>").unwrap()), 2).unwrap();
        assert_eq!(
            tests.iter().map(|e| e.donnees.clone()).collect::<Vec<_>>(),
            [json!({"i": 1}), json!({"i": 2})]
        );
    }

    #[test]
    fn le_journal_est_immuable() {
        let (_d, j) = journal();
        j.publier(&Topic::publie("test.echoue").unwrap(), "x", &json!(1))
            .unwrap();
        assert!(
            j.connexion
                .execute("UPDATE evenements SET source = 'y'", [])
                .is_err()
        );
        assert!(j.connexion.execute("DELETE FROM evenements", []).is_err());
        assert_eq!(j.lire(None, 10).unwrap().len(), 1);
    }

    #[test]
    fn remplacer_est_refuse() {
        let (_d, j) = journal();
        j.publier(&Topic::publie("test.echoue").unwrap(), "x", &json!(1))
            .unwrap();
        let remplacement = j.connexion.execute(
            "INSERT OR REPLACE INTO evenements (id, topic, source, donnees) VALUES (1, 'a.b', 'faux', '2')",
            [],
        );
        assert!(remplacement.is_err());
        assert_eq!(j.lire(None, 10).unwrap()[0].source, "x");
    }

    #[test]
    fn limite_zero_et_ligne_corrompue() {
        let (_d, j) = journal();
        j.publier(&Topic::publie("a.b").unwrap(), "x", &json!(1))
            .unwrap();
        assert_eq!(j.lire(None, 0).unwrap().len(), 0);
        j.connexion
            .execute(
                "INSERT INTO evenements (topic, source, donnees) VALUES ('Pas Bon', 'x', '1')",
                [],
            )
            .unwrap();
        assert!(matches!(
            j.lire(None, 10),
            Err(JournalError::Corrompu { id: 2, .. })
        ));
    }

    #[test]
    fn depuis_un_identifiant() {
        let (_d, j) = journal();
        for i in 0..5 {
            j.publier(&Topic::publie("a.b").unwrap(), "x", &json!(i))
                .unwrap();
        }
        let e = j.depuis(2, 2).unwrap();
        assert_eq!(e.iter().map(|e| e.id).collect::<Vec<_>>(), [3, 4]);
        assert_eq!(j.depuis(5, 10).unwrap().len(), 0);
    }

    #[test]
    fn persiste_entre_deux_ouvertures() {
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("journal.sqlite3");
        Journal::ouvrir(&chemin)
            .unwrap()
            .publier(&Topic::publie("a.b").unwrap(), "x", &json!(null))
            .unwrap();
        assert_eq!(
            Journal::ouvrir(&chemin)
                .unwrap()
                .lire(None, 10)
                .unwrap()
                .len(),
            1
        );
    }
}
