use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

pub type SharedKey = [u8; 32];

/// Un PC déjà associé.
#[derive(Debug, Clone)]
pub struct Peer {
    pub device: Device,
    pub key: SharedKey,
    /// Dernière adresse qui a fonctionné, utile si la découverte est bloquée.
    pub address: Option<String>,
    /// Dernière modification reçue de ce PC.
    pub cursor: i64,
    /// Partager les contenus et leurs vidéos. Sinon, ce PC ne sert qu'aux transferts.
    pub shares: bool,
    pub synced_at: Option<DateTime<Utc>>,
}
