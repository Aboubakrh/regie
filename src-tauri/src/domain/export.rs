//! Fichier demandé à la fin du montage.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{
    entity::Aspect,
    error::{Error, Result},
    settings::{Quality, Settings},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// Lu partout.
    #[default]
    H264,
    /// Plus léger, refusé par certains vieux appareils.
    H265,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    /// Petit côté de l'image, en pixels.
    pub side: u32,
    pub fps: u64,
    pub quality: Quality,
    #[serde(default)]
    pub codec: Codec,
    /// Seulement le son, en MP3.
    #[serde(default)]
    pub audio_only: bool,
    /// Écrit aussi un fichier SRT.
    #[serde(default)]
    pub subtitles: bool,
    /// Vide : titre de la vidéo et numéro de version.
    #[serde(default)]
    pub name: String,
    /// `None` : dossier de la vidéo.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// Formats voulus, un fichier chacun. Vide : celui de la vidéo.
    #[serde(default)]
    pub aspects: Vec<Aspect>,
    /// Sortie rapide, qui accepte les plans sans image.
    #[serde(default)]
    pub draft: bool,
}

impl Export {
    pub fn new(settings: &Settings, draft: bool) -> Self {
        Self {
            side: if draft { 540 } else { 1080 },
            // Un brouillon doit sortir vite : 30 images par seconde suffisent.
            fps: if draft { 30 } else { settings.fps },
            quality: settings.quality,
            codec: Codec::H264,
            audio_only: false,
            subtitles: false,
            name: String::new(),
            folder: None,
            aspects: Vec::new(),
            draft,
        }
    }

    pub fn check(&self) -> Result<()> {
        if ![540, 720, 1080, 1440, 2160].contains(&self.side) || ![24, 25, 30, 60].contains(&self.fps) {
            return Err(Error::Invalid("Taille ou cadence d’export inconnue".into()));
        }
        if self.folder.as_ref().is_some_and(|f| !f.is_dir()) {
            return Err(Error::Invalid("Le dossier d’export n’existe pas".into()));
        }
        Ok(())
    }

    pub fn extension(&self) -> &'static str {
        if self.audio_only { "mp3" } else { "mp4" }
    }
}
