//! Description complète d'une vidéo à assembler, indépendante de l'outil.
use std::path::PathBuf;

use super::{
    entity::{Aspect, CaptionEffect, CaptionPlace, CaptionStyle, Fit},
    export::Export,
    transcript::Caption,
    transition::{Blend, Transition},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Video(PathBuf),
    Image(PathBuf),
    /// Plan pas encore produit : un fond uni tient sa place.
    Missing,
}

/// Modèle de transition importé.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub path: PathBuf,
    pub blend: Blend,
    /// 0 pour une image fixe.
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    Native(Transition),
    Template(Template),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Crossing {
    pub look: Look,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct CaptionLook {
    pub style: CaptionStyle,
    pub place: CaptionPlace,
    pub effect: CaptionEffect,
    pub size: u32,
    pub color: String,
    pub accent: String,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub source: Source,
    pub in_ms: u64,
    pub duration_ms: u64,
    pub fit: Fit,
    /// 0 si le plan est muet ou n'a pas de piste son.
    pub volume: f64,
    /// Se joue au début du plan, sur la fin prolongée du précédent.
    pub crossing: Option<Crossing>,
}

#[derive(Debug, Clone)]
pub struct Sound {
    pub path: PathBuf,
    pub start_ms: u64,
    pub in_ms: u64,
    pub duration_ms: u64,
    pub volume: f64,
    /// Volume qui varie, `mix::ENVELOPE_RATE` valeurs par seconde. Vide s'il est constant.
    pub envelope: Vec<f32>,
    /// La vidéo attend la fin de la voix ; la musique, elle, est coupée.
    pub extends: bool,
}

#[derive(Debug, Clone)]
pub struct Montage {
    pub aspect: Aspect,
    pub export: Export,
    pub clips: Vec<Clip>,
    pub sounds: Vec<Sound>,
    /// Sous-titres placés dans le temps de la vidéo.
    pub captions: Vec<Caption>,
    pub look: CaptionLook,
    /// Fondu au noir final.
    pub ending_ms: u64,
}

impl Montage {
    pub fn size(&self) -> (u32, u32) {
        let side = self.export.side;
        // H.264 n'accepte que des dimensions paires.
        let long = (side * 16 / 9).next_multiple_of(2);
        match self.aspect {
            Aspect::Portrait => (side, long),
            Aspect::Square => (side, side),
            Aspect::Landscape => (long, side),
        }
    }

    /// Images de chaque plan. L'arrondi porte sur les positions, pas sur les
    /// durées : le décalage avec la voix ne s'accumule jamais.
    pub fn frames(&self) -> Vec<u64> {
        let mut elapsed = 0;
        self.clips
            .iter()
            .map(|c| {
                let start = to_frames(elapsed, self.fps());
                elapsed += c.duration_ms;
                (to_frames(elapsed, self.fps()) - start).max(1)
            })
            .collect()
    }

    /// Images de chaque transition : jamais plus longue que son plan.
    pub fn crossings(&self) -> Vec<u64> {
        let length = |c: &Crossing| to_frames(c.duration_ms, self.fps()).max(1);
        self.clips
            .iter()
            .zip(self.frames())
            .map(|(clip, frames)| clip.crossing.as_ref().map_or(0, |c| length(c).min(frames)))
            .collect()
    }

    pub fn fps(&self) -> u64 {
        self.export.fps
    }

    pub fn clips_ms(&self) -> u64 {
        self.clips.iter().map(|c| c.duration_ms).sum()
    }

    pub fn total_ms(&self) -> u64 {
        let voice = self.sounds.iter().filter(|s| s.extends).map(|s| s.start_ms + s.duration_ms).max();
        self.clips_ms().max(voice.unwrap_or(0))
    }
}

fn to_frames(ms: u64, fps: u64) -> u64 {
    (ms * fps + 500) / 1_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::Settings;

    #[test]
    fn les_arrondis_ne_s_accumulent_pas() {
        let clip = Clip {
            source: Source::Missing,
            in_ms: 0,
            duration_ms: 1_015,
            fit: Fit::Cover,
            volume: 0.0,
            crossing: None,
        };
        let look = CaptionLook {
            style: CaptionStyle::None,
            place: CaptionPlace::Bottom,
            effect: CaptionEffect::None,
            size: 100,
            color: String::new(),
            accent: String::new(),
        };
        let montage = Montage {
            aspect: Aspect::Portrait,
            export: Export::new(&Settings::default(), false),
            clips: vec![clip; 60],
            sounds: vec![],
            captions: vec![],
            look,
            ending_ms: 0,
        };
        assert_eq!(montage.size(), (1080, 1920));
        assert_eq!(montage.frames().iter().sum::<u64>(), to_frames(60 * 1_015, 30));
    }
}
