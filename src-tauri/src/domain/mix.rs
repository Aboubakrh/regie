//! Volume d'un son au fil du temps : fondus et place laissée à la voix.
//! `src/domain/mix.ts` applique la même règle à la lecture dans l'atelier.
use super::voice::Span;

/// La musique commence à baisser juste avant la voix et remonte sans à-coup.
const ATTACK_MS: f64 = 200.0;
const RELEASE_MS: f64 = 600.0;
/// Valeurs par seconde de la courbe transmise à l'assemblage.
pub const ENVELOPE_RATE: u64 = 1_000;

#[derive(Debug, Clone, Copy)]
pub struct Gain {
    pub volume: f64,
    pub start_ms: u64,
    pub duration_ms: u64,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    /// Part du volume retirée pendant la voix, de 0 à 1.
    pub duck: f64,
}

impl Gain {
    pub fn is_constant(&self) -> bool {
        self.fade_in_ms == 0 && self.fade_out_ms == 0 && self.duck == 0.0
    }

    /// Volume à cet instant du montage.
    pub fn at(&self, time: f64, voice: &[Span]) -> f64 {
        let ramp = |elapsed: f64, length: u64| if length == 0 { 1.0 } else { (elapsed / length as f64).clamp(0.0, 1.0) };
        let elapsed = time - self.start_ms as f64;
        let fades = ramp(elapsed, self.fade_in_ms) * ramp(self.duration_ms as f64 - elapsed, self.fade_out_ms);
        self.volume * fades * (1.0 - self.duck * presence(time, voice))
    }

    /// Courbe entre deux instants du montage.
    pub fn envelope(&self, from_ms: u64, duration_ms: u64, voice: &[Span]) -> Vec<f32> {
        (0..=duration_ms * ENVELOPE_RATE / 1_000)
            .map(|i| self.at((from_ms + i * 1_000 / ENVELOPE_RATE) as f64, voice) as f32)
            .collect()
    }
}

fn presence(time: f64, voice: &[Span]) -> f64 {
    voice
        .iter()
        .map(|(start, end)| {
            let rise = (time - (*start as f64 - ATTACK_MS)) / ATTACK_MS;
            let fall = (*end as f64 + RELEASE_MS - time) / RELEASE_MS;
            rise.min(fall).clamp(0.0, 1.0)
        })
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_musique_laisse_la_place_a_la_voix() {
        let gain = Gain { volume: 0.5, start_ms: 0, duration_ms: 10_000, fade_in_ms: 1_000, fade_out_ms: 2_000, duck: 0.8 };
        let voice = [(3_000, 5_000)];
        let at = |t: f64| (gain.at(t, &voice) * 1_000.0).round();
        assert_eq!([at(0.0), at(500.0), at(2_000.0)], [0.0, 250.0, 500.0]);
        assert_eq!([at(4_000.0), at(5_300.0), at(7_000.0)], [100.0, 300.0, 500.0]);
        assert_eq!([at(9_000.0), at(10_000.0)], [250.0, 0.0]);
    }
}
