//! Réglages propres à ce PC, jamais synchronisés.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Light,
    Standard,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Rester active fenêtre fermée et démarrer avec la session.
    pub background: bool,
    pub notifications: bool,
    /// `None` : dossier habituel du système.
    pub received_dir: Option<PathBuf>,
    pub projects_dir: Option<PathBuf>,
    /// Vitesse de parole, pour estimer la durée des scripts et des plans.
    pub words_per_minute: u64,
    pub fps: u64,
    pub quality: Quality,
    /// Langues parlées, en codes de deux ou trois lettres. Vide : toutes.
    pub speech_languages: Vec<String>,
    /// Noms et mots techniques à bien écrire.
    pub vocabulary: String,
    /// Accès gratuits aux bibliothèques en ligne. Vides : non réglés.
    pub openverse_id: String,
    pub openverse_secret: String,
    pub pixabay_key: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            background: true,
            notifications: true,
            received_dir: None,
            projects_dir: None,
            words_per_minute: 150,
            fps: 30,
            quality: Quality::High,
            speech_languages: vec!["fr".into(), "en".into()],
            vocabulary: String::new(),
            openverse_id: String::new(),
            openverse_secret: String::new(),
            pixabay_key: String::new(),
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        if !(80..=260).contains(&self.words_per_minute) {
            return Err(Error::Invalid("La vitesse de parole doit être entre 80 et 260 mots par minute".into()));
        }
        if ![24, 25, 30, 60].contains(&self.fps) {
            return Err(Error::Invalid("Nombre d'images par seconde non pris en charge".into()));
        }
        if [&self.received_dir, &self.projects_dir].into_iter().flatten().any(|p| !p.is_absolute()) {
            return Err(Error::Invalid("Choisis un dossier avec son chemin complet".into()));
        }
        let code = |l: &String| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase());
        if !self.speech_languages.iter().all(code) {
            return Err(Error::Invalid("Langue inconnue".into()));
        }
        if self.vocabulary.chars().count() > 600 {
            return Err(Error::Invalid("Garde au plus 600 caractères de vocabulaire".into()));
        }
        let access = [&self.openverse_id, &self.openverse_secret, &self.pixabay_key];
        if access.iter().any(|k| k.len() > 200 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))) {
            return Err(Error::Invalid("Cette clé contient des caractères inattendus. Copie-la de nouveau.".into()));
        }
        Ok(())
    }
}
