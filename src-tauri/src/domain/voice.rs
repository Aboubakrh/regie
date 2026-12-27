//! Voix off : traitement choisi, passages parlés et silences.
use serde::{Deserialize, Serialize};

use super::error::{Error, Result};

/// Réglages de 0 à 100. Le fichier d'origine n'est jamais modifié.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Treatment {
    /// Réduction du bruit de fond.
    pub noise: u8,
    pub warmth: u8,
    pub clarity: u8,
    /// Écart réduit entre les mots forts et les mots faibles.
    pub compression: u8,
    /// Adoucit les « s » et les « ch ».
    pub sibilance: u8,
    pub room: u8,
    /// Hauteur, en demi-tons.
    pub pitch: i8,
    /// Volume moyen ramené à celui attendu par les plateformes.
    pub leveled: bool,
    /// Deux fois plus fort : sert à entendre dans l'atelier un volume au-delà de 100 %.
    pub loud: bool,
}

impl Treatment {
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    pub fn check(&self) -> Result<()> {
        let amounts = [self.noise, self.warmth, self.clarity, self.compression, self.sibilance, self.room];
        if amounts.iter().any(|a| *a > 100) || !(-6..=6).contains(&self.pitch) {
            return Err(Error::Invalid("Réglage de voix hors limites".into()));
        }
        Ok(())
    }

    /// Nom du fichier traité. Le premier chiffre change avec les filtres.
    pub fn key(&self) -> String {
        let Self { noise, warmth, clarity, compression, sibilance, room, pitch, leveled, loud } = self;
        let (pitch, leveled) = (pitch + 6, u8::from(*leveled));
        let loud = if *loud { "-1" } else { "" };
        format!("1-{noise}-{warmth}-{clarity}-{compression}-{sibilance}-{room}-{pitch}-{leveled}{loud}")
    }
}

/// Passage en millisecondes.
pub type Span = (u64, u64);

/// Un silence plus court fait partie de la phrase.
const PAUSE_MS: u64 = 450;
/// Garde le début et la fin des mots, plus faibles que leur milieu.
const MARGIN_MS: u64 = 120;

/// Passages parlés d'après les niveaux sonores, `rate` par seconde.
pub fn speech(levels: &[u8], rate: usize) -> Vec<Span> {
    let loudest = levels.iter().max().copied().unwrap_or(0);
    let threshold = (loudest / 14).max(3);
    let ms = |i: usize| (i * 1_000 / rate) as u64;
    let mut spans: Vec<Span> = Vec::new();
    for (i, _) in levels.iter().enumerate().filter(|(_, l)| **l > threshold) {
        match spans.last_mut() {
            Some(last) if ms(i) <= last.1 + PAUSE_MS => last.1 = ms(i + 1),
            _ => spans.push((ms(i), ms(i + 1))),
        }
    }
    spans
}

/// Passages à garder quand on retire les silences entre `from` et `to`.
pub fn without_silences(spans: &[Span], from: u64, to: u64) -> Vec<Span> {
    let mut kept: Vec<Span> = Vec::new();
    for (start, end) in spans {
        let (start, end) = (start.saturating_sub(MARGIN_MS).max(from), (end + MARGIN_MS).min(to));
        match kept.last_mut() {
            _ if start >= end => {}
            Some(last) if start <= last.1 => last.1 = end,
            _ => kept.push((start, end)),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separe_les_phrases_sans_couper_les_mots() {
        // Une seconde de voix, un blanc d'une seconde, puis une hésitation courte.
        let levels = [vec![200; 25], vec![2; 25], vec![180; 25], vec![2; 5], vec![190; 20]].concat();
        let spans = speech(&levels, 25);
        assert_eq!(spans, vec![(0, 1_000), (2_000, 4_000)]);
        assert_eq!(without_silences(&spans, 0, 4_000), vec![(0, 1_120), (1_880, 4_000)]);
        assert_eq!(without_silences(&spans, 2_500, 3_000), vec![(2_500, 3_000)]);
        assert!(speech(&[1; 50], 25).is_empty(), "un fichier muet ne contient pas de voix");
    }
}
