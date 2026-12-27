//! Description complète d'une vidéo à assembler, indépendante de l'outil.
use std::path::PathBuf;

use super::{
    entity::{Aspect, CaptionPlace, CaptionStyle, Fit},
    settings::Quality,
    transcript::Caption,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Video(PathBuf),
    Image(PathBuf),
    /// Plan pas encore produit : un fond uni tient sa place.
    Missing,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub source: Source,
    pub in_ms: u64,
    pub duration_ms: u64,
    pub fit: Fit,
    /// 0 si le plan est muet ou n'a pas de piste son.
    pub volume: f64,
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
    pub draft: bool,
    pub fps: u64,
    pub quality: Quality,
    pub clips: Vec<Clip>,
    pub sounds: Vec<Sound>,
    /// Sous-titres placés dans le temps de la vidéo.
    pub captions: Vec<Caption>,
    pub caption_style: CaptionStyle,
    pub caption_place: CaptionPlace,
}

impl Montage {
    pub fn size(&self) -> (u32, u32) {
        let (w, h) = match self.aspect {
            Aspect::Portrait => (1080, 1920),
            Aspect::Square => (1080, 1080),
            Aspect::Landscape => (1920, 1080),
        };
        if self.draft { (w / 2, h / 2) } else { (w, h) }
    }

    /// Images de chaque plan. L'arrondi porte sur les positions, pas sur les
    /// durées : le décalage avec la voix ne s'accumule jamais.
    pub fn frames(&self) -> Vec<u64> {
        let mut elapsed = 0;
        self.clips
            .iter()
            .map(|c| {
                let start = to_frames(elapsed, self.fps);
                elapsed += c.duration_ms;
                (to_frames(elapsed, self.fps) - start).max(1)
            })
            .collect()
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

    #[test]
    fn les_arrondis_ne_s_accumulent_pas() {
        let clip = Clip { source: Source::Missing, in_ms: 0, duration_ms: 1_015, fit: Fit::Cover, volume: 0.0 };
        let montage =
            Montage { aspect: Aspect::Portrait, draft: false, fps: 30, quality: Quality::High, clips: vec![clip; 60], sounds: vec![], captions: vec![], caption_style: CaptionStyle::None, caption_place: CaptionPlace::Bottom };
        assert_eq!(montage.frames().iter().sum::<u64>(), to_frames(60 * 1_015, 30));
    }
}
