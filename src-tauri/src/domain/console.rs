//! Table de mixage : le réglage de chaque piste, puis le son final.
//! `src/features/audio/engine.ts` fait entendre la même chose dans l'atelier.
use serde::{Deserialize, Serialize};

/// Une bande de l'égaliseur. La première et la dernière agissent sur tout le bas ou tout le haut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub freq: f64,
    /// En décibels.
    pub gain: f64,
}

pub fn flat() -> [Band; 4] {
    [100.0, 400.0, 2_500.0, 9_000.0].map(|freq| Band { freq, gain: 0.0 })
}

/// Largeur des deux bandes du milieu.
pub const PEAK_Q: f64 = 1.0;

/// Une piste prête à mélanger.
#[derive(Debug, Clone, PartialEq)]
pub struct Bus {
    pub volume: f64,
    /// De -1, tout à gauche, à 1.
    pub pan: f64,
    pub bands: [Band; 4],
    /// Retire les graves sous cette fréquence. 0 : rien.
    pub low_cut: f64,
    /// De 0 à 1.
    pub compression: f64,
}

/// Seuil en dB, rapport, et volume rendu en dB. Le navigateur impose ce dernier.
pub fn compressor(amount: f64) -> (f64, f64, f64) {
    let (threshold, ratio) = (-10.0 - 22.0 * amount, 1.5 + 4.5 * amount);
    (threshold, ratio, -0.6 * threshold * (1.0 - 1.0 / ratio))
}

/// Résultat d'une écoute du mélange complet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Loudness {
    /// Volume perçu, en LUFS.
    pub lufs: f64,
    /// Crête la plus haute, en dB.
    pub peak: f64,
}

/// Correction pour atteindre ce volume perçu, sans excès sur un son presque muet.
pub fn correction(measured: Loudness, target: f64) -> f64 {
    if measured.lufs < -60.0 { 0.0 } else { (target - measured.lufs).clamp(-24.0, 24.0) }
}
