//! Les topics du bus d'événements.
//!
//! Un topic est une suite d'au moins deux segments séparés par des points :
//! `test.echoue`, `infra.derive.detectee`. Chaque segment est en minuscules
//! (`[a-z][a-z0-9_]*`). Un abonnement peut utiliser deux jokers : `*` remplace
//! exactement un segment, `>` remplace un ou plusieurs segments en fin de topic.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

static SEGMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_]*$").unwrap());

/// Un topic validé.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Topic {
    segments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TopicError {
    #[error("`{0}` : un topic a au moins deux segments (`domaine.evenement`)")]
    TropCourt(String),
    #[error("`{topic}` : segment invalide `{segment}` (attendu [a-z][a-z0-9_]*)")]
    Segment { topic: String, segment: String },
    #[error("`{0}` : `>` n'est permis qu'en dernier segment")]
    SuiteMalPlacee(String),
    #[error("`{0}` : un topic publié ne peut pas contenir de joker")]
    JokerPublie(String),
}

impl Topic {
    /// Valide un motif d'abonnement (jokers permis).
    pub fn motif(texte: &str) -> Result<Self, TopicError> {
        let segments: Vec<String> = texte.split('.').map(str::to_owned).collect();
        if segments.len() < 2 {
            return Err(TopicError::TropCourt(texte.to_owned()));
        }
        let dernier = segments.len() - 1;
        for (i, segment) in segments.iter().enumerate() {
            match segment.as_str() {
                "*" => {}
                ">" if i == dernier => {}
                ">" => return Err(TopicError::SuiteMalPlacee(texte.to_owned())),
                s if SEGMENT.is_match(s) => {}
                s => {
                    return Err(TopicError::Segment {
                        topic: texte.to_owned(),
                        segment: s.to_owned(),
                    });
                }
            }
        }
        Ok(Self { segments })
    }

    /// Valide un topic publié (aucun joker).
    pub fn publie(texte: &str) -> Result<Self, TopicError> {
        let topic = Self::motif(texte)?;
        if topic.a_un_joker() {
            return Err(TopicError::JokerPublie(texte.to_owned()));
        }
        Ok(topic)
    }

    fn a_un_joker(&self) -> bool {
        self.segments.iter().any(|s| s == "*" || s == ">")
    }

    /// Ce motif d'abonnement capte-t-il le topic publié `topic` ?
    ///
    /// # Panics
    ///
    /// Si `topic` contient un joker : on ne compare un motif qu'à un topic publié.
    #[must_use]
    pub fn capte(&self, topic: &Topic) -> bool {
        assert!(
            !topic.a_un_joker(),
            "on ne compare un motif qu'à un topic publié"
        );
        for (i, motif) in self.segments.iter().enumerate() {
            match motif.as_str() {
                ">" => return topic.segments.len() > i,
                "*" if i < topic.segments.len() => {}
                m if topic.segments.get(i).is_some_and(|s| s == m) => {}
                _ => return false,
            }
        }
        self.segments.len() == topic.segments.len()
    }
}

impl fmt::Display for Topic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.segments.join("."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capte(motif: &str, topic: &str) -> bool {
        Topic::motif(motif)
            .unwrap()
            .capte(&Topic::publie(topic).unwrap())
    }

    #[test]
    fn valide_les_noms() {
        assert!(Topic::publie("test.echoue").is_ok());
        assert!(Topic::publie("infra.derive_detectee.v2").is_ok());
        assert_eq!(
            Topic::publie("test"),
            Err(TopicError::TropCourt("test".into()))
        );
        assert!(matches!(
            Topic::publie("Test.echoue"),
            Err(TopicError::Segment { .. })
        ));
        assert!(matches!(
            Topic::publie("test..echoue"),
            Err(TopicError::Segment { .. })
        ));
        assert!(matches!(
            Topic::publie("test.*"),
            Err(TopicError::JokerPublie(_))
        ));
        assert!(matches!(
            Topic::motif("a.>.b"),
            Err(TopicError::SuiteMalPlacee(_))
        ));
    }

    #[test]
    fn jokers() {
        assert!(capte("test.echoue", "test.echoue"));
        assert!(!capte("test.echoue", "test.reussi"));
        assert!(capte("test.*", "test.echoue"));
        assert!(!capte("test.*", "test.echoue.unitaire"));
        assert!(capte("test.>", "test.echoue.unitaire"));
        assert!(!capte("test.>", "infra.echoue"));
        assert!(capte("*.echoue", "build.echoue"));
        assert!(!capte("test.echoue.unitaire", "test.echoue"));
    }
}
