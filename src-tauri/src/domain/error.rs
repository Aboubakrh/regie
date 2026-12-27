use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("Élément introuvable")]
    NotFound,
    #[error("Base de données : {0}")]
    Storage(String),
    #[error("Fichier : {0}")]
    File(String),
    #[error("ffmpeg est introuvable. Installe-le, puis relance Régie.")]
    NoTools,
    #[error("Assemblage annulé")]
    Cancelled,
    #[error("PC injoignable : {0}")]
    Unreachable(String),
    #[error("Code incorrect ou expiré")]
    WrongCode,
    #[error("Connexion refusée : associe de nouveau les deux PC")]
    Rejected,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
