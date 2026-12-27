//! Sonothèque : bruitages fabriqués par calcul, donc libres de droits.
//! Un même nom redonne toujours exactement le même son.
use std::{f32::consts::TAU, sync::OnceLock};

use serde::Serialize;

use super::music::{Filter, Random, SR, Stereo, add, reverb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Keyboard,
    Mouse,
    Interface,
    Whoosh,
    Bell,
    Result,
    Impact,
    Rise,
    Desk,
    Ambience,
}

/// Ce que l'interface doit savoir d'un bruitage.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub id: &'static str,
    pub name: &'static str,
    pub family: Family,
    /// Autres mots pour le trouver.
    pub words: &'static str,
    pub duration_ms: u64,
    /// Moment le plus fort : c'est lui qui doit tomber sur l'action.
    pub peak_ms: u64,
}

struct Take {
    sound: Stereo,
    random: Random,
}

/// Monte en `rise` secondes, puis s'éteint avec la constante `fall`.
fn hit(t: f32, rise: f32, fall: f32) -> f32 {
    (t / rise).min(1.0) * (-(t - rise).max(0.0) / fall).exp()
}

/// Cloche douce : nulle aux deux bouts, au plus haut à `peak`, entre 0 et 1.
fn hill(x: f32, peak: f32) -> f32 {
    let side = if x < peak { x / peak } else { (1.0 - x) / (1.0 - peak) };
    let s = side.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

impl Take {
    fn new(seed: u32) -> Self {
        Self { sound: Vec::new(), random: Random(seed.wrapping_mul(0x9E37_79B9) | 1) }
    }

    fn put(&mut self, at: f32, seconds: f32, pan: f32, voice: impl FnMut(f32) -> f32) {
        let (from, length) = ((at * SR) as usize, (seconds * SR) as usize);
        if self.sound.len() < from + length {
            self.sound.resize(from + length, [0.0; 2]);
        }
        add(&mut self.sound, from, seconds, pan, voice);
    }

    /// Résonance d'un objet frappé.
    fn mode(&mut self, at: f32, freq: f32, fall: f32, gain: f32) {
        self.put(at, fall * 7.0, 0.0, |t| (TAU * freq * t).sin() * hit(t, 0.0012, fall) * gain);
    }

    /// Note dont la hauteur glisse.
    fn glide(&mut self, at: f32, from: f32, to: f32, slide: f32, fall: f32, gain: f32) {
        let mut phase = 0.0;
        self.put(at, slide + fall * 6.0, 0.0, move |t| {
            phase += TAU * from * (to / from).powf((t / slide).min(1.0)) / SR;
            phase.sin() * hit(t, 0.003, fall) * gain
        });
    }

    /// Souffle entre deux fréquences, qui suit `shape` (temps en secondes).
    fn breath(&mut self, at: f32, seconds: f32, low: f32, high: f32, pan: f32, shape: impl Fn(f32) -> f32) {
        self.sweep(at, seconds, (low, low), (high, high), pan, shape);
    }

    /// Souffle dont les deux bornes glissent.
    fn sweep(
        &mut self,
        at: f32,
        seconds: f32,
        low: (f32, f32),
        high: (f32, f32),
        pan: f32,
        shape: impl Fn(f32) -> f32,
    ) {
        let mut random = Random(self.random.next() | 1);
        let (mut a, mut b) = (Filter::default(), Filter::default());
        self.put(at, seconds, pan, move |t| {
            let x = (t / seconds).min(1.0);
            let bright = a.run(random.noise(), high.0 * (high.1 / high.0).powf(x), 0.0).0;
            b.run(bright, low.0 * (low.1 / low.0).powf(x), 0.0).1 * shape(t)
        });
    }

    fn vary(&mut self, around: f32, part: f32) -> f32 {
        around * (1.0 + part * self.random.noise())
    }

    /// Touche de clavier : l'appui, le fond du boîtier, puis le retour plus léger.
    fn key(&mut self, at: f32, weight: f32) {
        let (bright, body) = (self.vary(5_200.0, 0.2), self.vary(210.0 / weight, 0.12));
        let force = self.vary(0.8, 0.2);
        self.breath(at, 0.05, 1_400.0, bright, 0.0, |t| hit(t, 0.0008, 0.006) * 1.5 * force);
        self.mode(at + 0.002, body, 0.014, 0.34 * force * weight);
        self.mode(at + 0.001, body * 4.7, 0.006, 0.18 * force);
        let back = self.vary(0.075, 0.2);
        self.breath(at + back, 0.04, 2_200.0, bright * 1.2, 0.0, |t| hit(t, 0.0008, 0.004) * 0.45 * force);
    }

    fn typing(&mut self, seconds: f32, gap: f32) {
        let mut at = 0.0;
        while at < seconds - 0.15 {
            let weight = if self.random.chance(0.15) { 1.35 } else { 1.0 };
            self.key(at, weight);
            at += self.vary(gap, 0.4) + if self.random.chance(0.08) { gap * 1.6 } else { 0.0 };
        }
    }

    fn click(&mut self, at: f32, tone: f32, gain: f32) {
        self.breath(at, 0.03, 1_800.0, tone, 0.0, |t| hit(t, 0.0005, 0.0025) * 1.7 * gain);
        self.mode(at, tone * 0.45, 0.004, 0.35 * gain);
    }

    fn pop(&mut self, at: f32, from: f32, to: f32, gain: f32) {
        self.glide(at, from, to, 0.045, 0.028, 0.8 * gain);
        self.breath(at, 0.02, 600.0, 3_000.0, 0.0, |t| hit(t, 0.0008, 0.003) * 0.35 * gain);
    }

    /// Lame de bois : trois partiels, le plus aigu s'éteint le premier.
    fn wood(&mut self, at: f32, freq: f32, fall: f32, gain: f32) {
        self.mode(at, freq, fall, 0.6 * gain);
        self.mode(at, freq * 3.93, fall * 0.3, 0.18 * gain);
        self.mode(at, freq * 9.2, fall * 0.1, 0.08 * gain);
        self.breath(at, 0.015, 900.0, 5_000.0, 0.0, |t| hit(t, 0.0008, 0.002) * 0.3 * gain);
    }

    fn metal(&mut self, at: f32, freq: f32, fall: f32, gain: f32) {
        for (ratio, level) in [(1.0, 0.5), (2.01, 0.28), (2.76, 0.22), (4.07, 0.14), (5.4, 0.1), (8.93, 0.05)] {
            self.mode(at, freq * ratio, fall / f32::sqrt(ratio), level * gain);
        }
    }

    /// Objet frotté : des grains irréguliers plutôt qu'un souffle lisse.
    fn scratch(&mut self, at: f32, seconds: f32, low: f32, high: f32, rate: f32, gain: f32) {
        let mut time = 0.0;
        while time < seconds {
            let force = hill(time / seconds, 0.4) * self.vary(0.7, 0.4) * gain;
            self.breath(at + time, 0.03, low, high, 0.0, move |t| hit(t, 0.004, 0.008) * force);
            time += self.vary(1.0 / rate, 0.5);
        }
    }

    fn room(&mut self, wet: f32) {
        self.sound.resize(self.sound.len() + (SR * 0.9) as usize, [0.0; 2]);
        let echo = reverb(&self.sound);
        for (dry, far) in self.sound.iter_mut().zip(echo) {
            for side in 0..2 {
                dry[side] += far[side] * wet;
            }
        }
    }

    /// Même force à l'oreille pour tous, ni claquement ni blanc aux deux bouts.
    fn finish(mut self, level: f32) -> Stereo {
        let loud = |s: &[f32; 2]| s[0].abs().max(s[1].abs());
        let window = (SR * 0.05) as usize;
        let power =
            |part: &[[f32; 2]]| part.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>() / window as f32 / 2.0;
        let strongest = self.sound.chunks(window).map(power).fold(1e-12, f32::max).sqrt();
        let peak = self.sound.iter().map(loud).fold(1e-6, f32::max);
        let gain = (level / strongest).min(0.8 / peak);
        for s in &mut self.sound {
            *s = s.map(|v| v * gain);
        }
        let end = self.sound.iter().rposition(|s| loud(s) > 0.001).map_or(0, |n| n + 1);
        self.sound.truncate(end);
        let (length, rise, fall) = (self.sound.len(), 24, (SR * 0.012) as usize);
        for n in 0..length {
            let level = (n as f32 / rise as f32).min((length - 1 - n) as f32 / fall as f32).min(1.0);
            self.sound[n] = self.sound[n].map(|v| v * level);
        }
        self.sound
    }
}

type Maker = fn(&mut Take);
type Entry = (&'static str, &'static str, Family, &'static str, Maker);

use Family::{Ambience, Bell, Desk, Impact, Interface, Keyboard, Mouse, Result, Rise, Whoosh};

const ALL: &[Entry] = &[
    ("touche", "Une touche", Keyboard, "clavier frappe key", |s| s.key(0.0, 1.0)),
    ("espace", "Barre d’espace", Keyboard, "clavier touche space", |s| {
        s.key(0.0, 1.6);
        s.mode(0.004, 130.0, 0.03, 0.4);
    }),
    ("entree", "Touche Entrée", Keyboard, "clavier valider enter", |s| {
        s.key(0.0, 1.35);
        s.mode(0.003, 165.0, 0.028, 0.45);
    }),
    ("frappe", "Frappe au clavier", Keyboard, "clavier écrire taper code typing", |s| s.typing(5.0, 0.145)),
    ("frappe-rapide", "Frappe rapide", Keyboard, "clavier écrire taper code typing vite", |s| s.typing(4.0, 0.085)),
    ("machine", "Machine à écrire", Keyboard, "clavier vieux texte typewriter", |s| {
        let mut at = 0.0;
        while at < 3.4 {
            let force = s.vary(0.9, 0.15);
            s.breath(at, 0.06, 900.0, 6_500.0, 0.0, |t| hit(t, 0.0008, 0.009) * 1.6 * force);
            s.metal(at + 0.001, 640.0, 0.022, 0.5 * force);
            s.mode(at, 150.0, 0.02, 0.5 * force);
            at += s.vary(0.17, 0.35);
        }
    }),
    ("clic", "Clic de souris", Mouse, "click bouton", |s| {
        s.click(0.0, 5_600.0, 1.0);
        s.click(0.085, 6_400.0, 0.55);
    }),
    ("double-clic", "Double clic", Mouse, "click souris ouvrir", |s| {
        for at in [0.0, 0.16] {
            s.click(at, 5_600.0, 1.0);
            s.click(at + 0.06, 6_400.0, 0.5);
        }
    }),
    ("clic-doux", "Clic doux", Mouse, "click souris léger", |s| {
        s.click(0.0, 3_400.0, 0.8);
        s.mode(0.0, 320.0, 0.012, 0.3);
    }),
    ("molette", "Molette", Mouse, "souris défiler scroll", |s| {
        for n in 0..9 {
            let at = n as f32 * 0.052 + 0.004 * s.random.noise().abs();
            s.click(at, 3_800.0, 0.5 + 0.05 * n as f32);
        }
    }),
    ("pop", "Pop", Interface, "apparition bulle texte", |s| s.pop(0.0, 380.0, 820.0, 1.0)),
    ("pop-grave", "Pop grave", Interface, "apparition bulle", |s| s.pop(0.0, 170.0, 390.0, 1.0)),
    ("pop-double", "Double pop", Interface, "apparition bulle deux", |s| {
        s.pop(0.0, 330.0, 640.0, 0.8);
        s.pop(0.1, 430.0, 920.0, 1.0);
    }),
    ("bulles", "Bulles", Interface, "eau pop liquide", |s| {
        let mut at = 0.0;
        for _ in 0..7 {
            let from = s.vary(480.0, 0.4);
            s.glide(at, from, from * 2.1, 0.05, 0.022, 0.6);
            at += s.vary(0.085, 0.5);
        }
    }),
    ("goutte", "Goutte d’eau", Interface, "eau plouf", |s| {
        s.glide(0.0, 620.0, 1_450.0, 0.07, 0.035, 0.7);
        s.glide(0.09, 900.0, 1_700.0, 0.05, 0.02, 0.25);
        s.room(0.25);
    }),
    ("bascule", "Interrupteur", Interface, "bouton activer switch lumière", |s| {
        s.click(0.0, 3_000.0, 0.7);
        s.mode(0.0, 260.0, 0.014, 0.4);
        s.click(0.055, 4_600.0, 1.0);
        s.mode(0.055, 390.0, 0.012, 0.4);
    }),
    ("tac", "Tac de bois", Interface, "poser bloc court", |s| s.wood(0.0, 520.0, 0.035, 1.0)),
    ("poser", "Poser un objet", Interface, "déposer placer bloc", |s| {
        s.breath(0.0, 0.12, 500.0, 2_600.0, 0.0, |t| hill(t / 0.12, 0.8) * 0.25);
        s.wood(0.11, 230.0, 0.045, 1.0);
        s.mode(0.112, 95.0, 0.04, 0.5);
    }),
    ("glisse-doux", "Glissement doux", Whoosh, "whoosh transition souffle", |s| {
        s.sweep(0.0, 0.55, (180.0, 420.0), (900.0, 3_200.0), 0.0, |t| hill(t / 0.55, 0.5));
    }),
    ("glisse-rapide", "Glissement rapide", Whoosh, "whoosh swish transition vite", |s| {
        s.sweep(0.0, 0.26, (500.0, 900.0), (2_400.0, 7_500.0), 0.0, |t| hill(t / 0.26, 0.55));
    }),
    ("glisse-grave", "Glissement grave", Whoosh, "whoosh lourd transition", |s| {
        s.sweep(0.0, 0.8, (60.0, 110.0), (260.0, 900.0), 0.0, |t| hill(t / 0.8, 0.5) * 1.4);
        s.sweep(0.05, 0.7, (300.0, 600.0), (1_200.0, 2_600.0), 0.0, |t| hill(t / 0.7, 0.5) * 0.3);
    }),
    ("glisse-aigu", "Glissement aigu", Whoosh, "whoosh léger swish", |s| {
        s.sweep(0.0, 0.32, (2_200.0, 4_200.0), (6_000.0, 12_000.0), 0.0, |t| hill(t / 0.32, 0.45));
    }),
    ("glisse-long", "Grand passage", Whoosh, "whoosh long transition ample", |s| {
        for (pan, late) in [(-0.7, 0.0), (0.7, 0.12)] {
            s.sweep(late, 1.3, (120.0, 520.0), (700.0, 5_000.0), pan, |t| hill(t / 1.3, 0.6));
        }
    }),
    ("aller-retour", "Aller et retour", Whoosh, "whoosh double swish", |s| {
        s.sweep(0.0, 0.28, (400.0, 800.0), (2_000.0, 5_500.0), -0.6, |t| hill(t / 0.28, 0.5));
        s.sweep(0.27, 0.3, (700.0, 350.0), (5_000.0, 1_800.0), 0.6, |t| hill(t / 0.3, 0.5));
    }),
    ("tissu", "Tissu", Whoosh, "vêtement drap frottement", |s| s.scratch(0.0, 0.42, 700.0, 4_200.0, 170.0, 1.0)),
    ("corde", "Coup de fouet", Whoosh, "fouet zip rapide snap", |s| {
        s.sweep(0.0, 0.16, (300.0, 2_400.0), (1_500.0, 11_000.0), 0.0, |t| hill(t / 0.16, 0.85));
        s.breath(0.145, 0.05, 1_500.0, 9_000.0, 0.0, |t| hit(t, 0.0006, 0.007) * 1.8);
    }),
    ("carillon", "Carillon", Bell, "notification cloche doux", |s| {
        s.metal(0.0, 880.0, 0.32, 0.6);
        s.metal(0.13, 1_318.5, 0.4, 0.6);
        s.room(0.18);
    }),
    ("cloche", "Petite cloche", Bell, "notification sonnette ding", |s| {
        s.metal(0.0, 1_174.7, 0.55, 0.8);
        s.room(0.12);
    }),
    ("marimba", "Marimba", Bell, "notification bois trois notes", |s| {
        for (n, freq) in [523.3, 659.3, 784.0].into_iter().enumerate() {
            s.wood(n as f32 * 0.11, freq, 0.13, 0.8);
        }
        s.room(0.1);
    }),
    ("message", "Message reçu", Bell, "notification téléphone sms", |s| {
        s.wood(0.0, 698.5, 0.08, 0.8);
        s.wood(0.12, 1_046.5, 0.11, 0.9);
    }),
    ("envoye", "Message envoyé", Bell, "notification téléphone partir", |s| {
        s.sweep(0.0, 0.24, (500.0, 1_400.0), (1_800.0, 6_500.0), 0.0, |t| hill(t / 0.24, 0.6) * 0.7);
        s.wood(0.17, 880.0, 0.06, 0.7);
    }),
    ("vibreur", "Vibreur", Bell, "téléphone notification table buzz", |s| {
        for start in [0.0, 0.42] {
            s.put(start, 0.3, 0.0, move |t| {
                let wave = (TAU * 158.0 * t).sin() + 0.45 * (TAU * 316.0 * t).sin() + 0.2 * (TAU * 632.0 * t).sin();
                wave * 0.5 * hill(t / 0.3, 0.2).sqrt()
            });
            s.scratch(start + 0.01, 0.28, 900.0, 3_200.0, 158.0, 0.35);
        }
    }),
    ("succes", "Réussite", Result, "bravo valide correct succès", |s| {
        for (at, freq) in [(0.0, 523.3), (0.1, 659.3), (0.2, 1_046.5)] {
            s.wood(at, freq, 0.16, 0.7);
            s.mode(at, freq * 2.0, 0.12, 0.12);
        }
        s.room(0.15);
    }),
    ("coche-verte", "Bonne réponse", Result, "correct valide oui succès", |s| {
        s.wood(0.0, 784.0, 0.1, 0.8);
        s.wood(0.1, 1_174.7, 0.18, 0.9);
        s.room(0.1);
    }),
    ("piece", "Pièce de monnaie", Result, "argent prix gain", |s| {
        s.metal(0.0, 2_093.0, 0.09, 0.5);
        s.metal(0.075, 2_793.8, 0.26, 0.7);
    }),
    ("erreur", "Erreur", Result, "faux non échec bug", |s| {
        s.wood(0.0, 233.1, 0.1, 1.0);
        s.wood(0.15, 185.0, 0.16, 1.0);
        s.mode(0.15, 92.5, 0.1, 0.4);
    }),
    ("refus", "Refus", Result, "faux non interdit buzzer", |s| {
        for at in [0.0, 0.17] {
            s.put(at, 0.12, 0.0, |t| {
                let wave: f32 = (1..8).step_by(2).map(|n| (TAU * 116.5 * n as f32 * t).sin() / n as f32).sum();
                wave * 0.6 * hill(t / 0.12, 0.15).sqrt()
            });
        }
    }),
    ("triste", "Raté", Result, "échec descend perdu trombone", |s| {
        for (n, freq) in [392.0, 370.0, 349.2, 311.1].into_iter().enumerate() {
            let last = n == 3;
            s.glide(
                n as f32 * 0.24,
                freq,
                if last { freq * 0.9 } else { freq },
                0.4,
                if last { 0.2 } else { 0.07 },
                0.6,
            );
            s.glide(n as f32 * 0.24, freq * 2.0, freq * if last { 1.8 } else { 2.0 }, 0.4, 0.06, 0.2);
        }
    }),
    ("boum", "Boum", Impact, "impact choc grave explosion", |s| {
        s.glide(0.0, 120.0, 42.0, 0.12, 0.22, 1.0);
        s.breath(0.0, 0.5, 60.0, 900.0, 0.0, |t| hit(t, 0.001, 0.06) * 1.1);
        s.room(0.2);
    }),
    ("sub", "Impact profond", Impact, "basse sub cinéma choc", |s| {
        s.glide(0.0, 85.0, 34.0, 0.35, 0.45, 1.0);
        s.glide(0.0, 170.0, 68.0, 0.3, 0.2, 0.35);
        s.breath(0.0, 0.2, 200.0, 2_500.0, 0.0, |t| hit(t, 0.0008, 0.02) * 0.6);
    }),
    ("coup-sourd", "Coup sourd", Impact, "choc poing tomber", |s| {
        s.glide(0.0, 150.0, 70.0, 0.05, 0.05, 1.0);
        s.breath(0.0, 0.1, 150.0, 1_300.0, 0.0, |t| hit(t, 0.001, 0.018) * 0.9);
    }),
    ("metal", "Choc métallique", Impact, "métal impact fer", |s| {
        s.metal(0.0, 310.0, 0.5, 0.8);
        s.metal(0.0, 437.0, 0.35, 0.5);
        s.breath(0.0, 0.08, 1_000.0, 8_000.0, 0.0, |t| hit(t, 0.0006, 0.01));
        s.room(0.25);
    }),
    ("claque", "Clap", Impact, "applaudir main claquement", |s| {
        for at in [0.0, 0.011, 0.024] {
            s.breath(at, 0.12, 800.0, 4_800.0, 0.0, move |t| {
                hit(t, 0.0006, if at > 0.02 { 0.026 } else { 0.004 }) * 1.3
            });
        }
        s.room(0.12);
    }),
    ("porte", "Porte qui se ferme", Impact, "claquer fermer", |s| {
        s.breath(0.0, 0.2, 120.0, 900.0, 0.0, |t| hill(t / 0.2, 0.9) * 0.35);
        s.glide(0.2, 135.0, 62.0, 0.05, 0.07, 1.0);
        s.breath(0.2, 0.15, 150.0, 2_200.0, 0.0, |t| hit(t, 0.0008, 0.022) * 1.1);
        s.click(0.285, 2_600.0, 0.6);
        s.room(0.18);
    }),
    ("tambour", "Tambour", Impact, "caisse percussion coup", |s| {
        s.glide(0.0, 210.0, 105.0, 0.06, 0.14, 1.0);
        s.mode(0.0, 268.0, 0.07, 0.3);
        s.breath(0.0, 0.08, 400.0, 3_500.0, 0.0, |t| hit(t, 0.0008, 0.009) * 0.7);
    }),
    ("bug", "Image qui saute", Impact, "glitch bug coupure numérique", |s| {
        let mut at = 0.0;
        for _ in 0..9 {
            let (freq, length) = (s.vary(420.0, 0.8), s.vary(0.028, 0.6));
            s.put(at, length, 0.0, move |t| (TAU * freq * (t * 6_000.0).floor() / 6_000.0).sin().signum() * 0.35);
            s.breath(at, length, 900.0, 7_500.0, 0.0, |_| 0.45);
            at += length + s.vary(0.014, 0.8);
        }
    }),
    ("montee-courte", "Montée courte", Rise, "riser suspense avant", |s| {
        s.sweep(0.0, 1.0, (200.0, 1_800.0), (700.0, 9_000.0), 0.0, |t| t.powi(3));
    }),
    ("montee", "Montée longue", Rise, "riser suspense avant tension", |s| {
        s.sweep(0.0, 3.0, (150.0, 2_200.0), (500.0, 11_000.0), 0.0, |t| (t / 3.0).powi(2));
        let mut phase = 0.0f32;
        s.put(0.0, 3.0, 0.0, move |t| {
            phase += 90.0 * 4f32.powf(t / 3.0) / SR;
            (TAU * phase).sin() * 0.22 * (t / 3.0).powi(2)
        });
    }),
    ("descente", "Descente", Rise, "tomber chute baisse", |s| {
        s.sweep(0.0, 1.4, (1_500.0, 90.0), (8_000.0, 450.0), 0.0, |t| hill(t / 1.4, 0.12) * 0.8);
        s.glide(0.0, 520.0, 65.0, 1.2, 0.5, 0.35);
    }),
    ("aspiration", "Aspiration", Rise, "inverse retour arrière reverse", |s| {
        s.sweep(0.0, 0.9, (300.0, 700.0), (1_200.0, 7_000.0), 0.0, |t| ((t - 0.9) / 0.16).exp() * 1.2);
    }),
    ("roulement", "Roulement de tambour", Rise, "suspense annonce drumroll", |s| {
        let mut at = 0.0;
        while at < 2.4 {
            let force = 0.35 + 0.65 * (at / 2.4);
            s.mode(at, 192.0, 0.045, 0.45 * force);
            s.breath(at, 0.07, 1_200.0, 7_000.0, 0.0, |t| hit(t, 0.001, 0.022) * 0.7 * force);
            at += s.vary(0.045, 0.12);
        }
        s.glide(2.44, 190.0, 95.0, 0.06, 0.15, 1.3);
        s.breath(2.44, 0.3, 300.0, 7_000.0, 0.0, |t| hit(t, 0.0008, 0.05) * 1.2);
    }),
    ("page", "Page tournée", Desk, "papier livre feuille", |s| {
        s.scratch(0.0, 0.34, 1_300.0, 7_500.0, 240.0, 0.8);
        s.sweep(0.12, 0.3, (500.0, 900.0), (3_000.0, 6_500.0), 0.0, |t| hill(t / 0.3, 0.5) * 0.7);
        s.breath(0.4, 0.06, 600.0, 4_500.0, 0.0, |t| hit(t, 0.002, 0.012) * 0.7);
    }),
    ("froisser", "Papier froissé", Desk, "feuille boule jeter", |s| {
        let mut at = 0.0;
        while at < 0.85 {
            let (force, tone) = (s.vary(0.7, 0.5), s.vary(5_000.0, 0.4));
            s.breath(at, 0.03, 1_500.0, tone, 0.0, |t| hit(t, 0.0006, 0.005) * force * 1.5);
            at += s.vary(0.017, 0.8);
        }
    }),
    ("dechirer", "Papier déchiré", Desk, "feuille arracher", |s| s.scratch(0.0, 0.6, 1_000.0, 6_800.0, 420.0, 1.0)),
    ("marqueur", "Marqueur", Desk, "feutre écrire dessiner tracer flèche", |s| {
        s.scratch(0.0, 0.5, 1_800.0, 5_200.0, 310.0, 0.8);
        s.glide(0.04, 1_150.0, 1_320.0, 0.35, 0.09, 0.05);
    }),
    ("crayon", "Crayon", Desk, "écrire dessiner papier", |s| {
        for (at, length) in [(0.0, 0.16), (0.2, 0.12), (0.36, 0.2), (0.62, 0.14), (0.8, 0.22)] {
            s.scratch(at, length, 2_400.0, 8_500.0, 380.0, 0.9);
        }
    }),
    ("coche", "Case cochée", Desk, "check marqueur valider liste", |s| {
        s.scratch(0.0, 0.09, 1_900.0, 5_800.0, 330.0, 0.8);
        s.scratch(0.11, 0.17, 2_100.0, 6_800.0, 360.0, 1.0);
    }),
    ("ciseaux", "Ciseaux", Desk, "couper découper papier", |s| {
        s.sweep(0.0, 0.17, (2_600.0, 3_800.0), (7_000.0, 11_000.0), 0.0, |t| hill(t / 0.17, 0.7) * 0.8);
        s.metal(0.16, 3_150.0, 0.03, 0.5);
        s.click(0.165, 5_200.0, 0.8);
    }),
    ("tampon", "Tampon", Desk, "cachet valider officiel", |s| {
        s.glide(0.0, 165.0, 82.0, 0.035, 0.035, 1.0);
        s.breath(0.0, 0.06, 300.0, 2_600.0, 0.0, |t| hit(t, 0.0008, 0.011));
        s.click(0.13, 2_300.0, 0.35);
    }),
    ("photo", "Appareil photo", Desk, "capture déclencheur screenshot flash", |s| {
        s.click(0.0, 4_800.0, 0.9);
        s.breath(0.012, 0.05, 900.0, 5_500.0, 0.0, |t| hit(t, 0.002, 0.012) * 0.7);
        s.click(0.095, 3_900.0, 1.0);
        s.mode(0.095, 410.0, 0.012, 0.35);
    }),
    ("horloge", "Tic-tac", Ambience, "temps montre attente horloge", |s| {
        for n in 0..10 {
            let (at, tone) = (n as f32 * 0.5, if n % 2 == 0 { 2_300.0 } else { 1_750.0 });
            s.wood(at, tone, 0.012, 0.8);
            s.click(at, tone * 2.2, 0.4);
        }
    }),
    ("coeur", "Battement de cœur", Ambience, "stress tension pouls", |s| {
        for n in 0..5 {
            let at = n as f32 * 0.92;
            s.glide(at, 74.0, 46.0, 0.06, 0.06, 1.0);
            s.glide(at + 0.24, 88.0, 52.0, 0.05, 0.045, 0.7);
        }
    }),
    ("pluie", "Pluie", Ambience, "eau météo calme", |s| {
        for pan in [-0.8, 0.8] {
            s.breath(0.0, 8.0, 900.0, 7_500.0, pan, |t| 0.3 * (t.min(8.0 - t) / 0.6).min(1.0));
        }
        for _ in 0..420 {
            let (at, tone, pan) = (3.9 + 3.8 * s.random.noise(), s.vary(4_200.0, 0.5), s.random.noise() * 0.9);
            s.breath(at.max(0.0), 0.012, 1_500.0, tone, pan, |t| hit(t, 0.0005, 0.002) * 0.7);
        }
    }),
    ("vent", "Vent", Ambience, "souffle dehors froid", |s| {
        for (pan, turn) in [(-0.7, 0.0), (0.7, 1.9)] {
            s.breath(0.0, 8.0, 160.0, 750.0, pan, move |t| {
                (0.55 + 0.45 * (t * 0.9 + turn).sin()) * (t.min(8.0 - t) / 1.2).clamp(0.0, 1.0)
            });
        }
    }),
    ("vinyle", "Vinyle", Ambience, "disque craquement vieux rétro", |s| {
        s.breath(0.0, 6.0, 2_000.0, 6_000.0, 0.0, |t| 0.05 * (t.min(6.0 - t) / 0.3).min(1.0));
        for _ in 0..150 {
            let (at, force) = (2.95 + 2.9 * s.random.noise(), s.random.noise().powi(4) + 0.12);
            s.breath(at.max(0.0), 0.012, 800.0, 6_500.0, 0.0, move |t| hit(t, 0.0004, 0.0018) * force * 2.0);
        }
    }),
    ("feu", "Feu de bois", Ambience, "cheminée flammes crépiter", |s| {
        s.breath(0.0, 7.0, 90.0, 620.0, 0.0, |t| {
            0.35 * (0.8 + 0.2 * (t * 5.3).sin()) * (t.min(7.0 - t) / 0.7).min(1.0)
        });
        for _ in 0..90 {
            let (at, force) = (3.45 + 3.35 * s.random.noise(), s.random.noise().powi(2) + 0.1);
            let tone = s.vary(3_600.0, 0.5);
            s.breath(at.max(0.0), 0.025, 700.0, tone, 0.0, move |t| hit(t, 0.0005, 0.004) * force * 2.2);
        }
    }),
    ("serveurs", "Salle de serveurs", Ambience, "ordinateur ventilateur machine data center", |s| {
        for pan in [-0.6, 0.6] {
            s.breath(0.0, 8.0, 130.0, 1_900.0, pan, |t| 0.4 * (t.min(8.0 - t) / 0.8).min(1.0));
        }
        for (freq, level) in [(98.0, 0.12), (196.5, 0.07), (293.0, 0.05), (1_170.0, 0.012)] {
            s.put(0.0, 8.0, 0.0, move |t| (TAU * freq * t).sin() * level * (t.min(8.0 - t) / 0.8).min(1.0));
        }
    }),
    ("suspense", "Suspense", Ambience, "tension grave mystère nappe", |s| {
        for (freq, turn) in [(55.0, 0.0), (55.4, 1.0), (82.6, 2.0), (110.3, 0.5), (116.5, 3.0)] {
            s.put(0.0, 8.0, 0.0, move |t| {
                (TAU * freq * t + turn).sin()
                    * 0.16
                    * (0.7 + 0.3 * (t * 0.8 + turn).sin())
                    * (t.min(8.0 - t) / 2.0).clamp(0.0, 1.0)
            });
        }
        s.breath(0.0, 8.0, 200.0, 700.0, 0.0, |t| 0.09 * (t.min(8.0 - t) / 2.0).clamp(0.0, 1.0));
    }),
];

/// Fabrique un bruitage. `None` si le nom est inconnu.
pub fn make(id: &str) -> Option<Stereo> {
    let (rank, (_, _, family, _, maker)) = ALL.iter().enumerate().find(|(_, e)| e.0 == id)?;
    let mut take = Take::new(rank as u32 + 1);
    maker(&mut take);
    // Une ambiance reste derrière le reste.
    Some(take.finish(if *family == Ambience { 0.07 } else { 0.16 }))
}

/// Mesuré une seule fois, à la première ouverture de la sonothèque.
pub fn catalog() -> &'static [Effect] {
    static KNOWN: OnceLock<Vec<Effect>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let describe = |&(id, name, family, words, _): &Entry| {
            let sound = make(id).unwrap_or_default();
            let ms = |n: usize| (n as f32 * 1_000.0 / SR) as u64;
            let window = (SR * 0.01) as usize;
            let power = |part: &[[f32; 2]]| part.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>();
            let best = sound.chunks(window).map(power).enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
            Effect {
                id,
                name,
                family,
                words,
                duration_ms: ms(sound.len()),
                peak_ms: ms(best.map_or(0, |(n, _)| n * window)),
            }
        };
        ALL.iter().map(describe).collect()
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn chaque_bruitage_est_propre_et_different() {
        let all = catalog();
        assert!(all.len() >= 60, "{} bruitages", all.len());
        assert_eq!(all.iter().map(|e| e.id).collect::<HashSet<_>>().len(), all.len());
        assert_eq!(all.iter().map(|e| e.name).collect::<HashSet<_>>().len(), all.len());
        for effect in all {
            let sound = make(effect.id).unwrap();
            let peak = sound.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
            assert!(sound.iter().flatten().all(|v| v.is_finite()), "{}", effect.id);
            assert!((0.1..=0.81).contains(&peak), "{} : crête {peak}", effect.id);
            assert!((20..=9_500).contains(&effect.duration_ms), "{} : {} ms", effect.id, effect.duration_ms);
            // Ni claquement au début, ni coupure à la fin.
            assert!(sound[0].iter().chain(sound.last().unwrap()).all(|v| v.abs() < 0.002), "{}", effect.id);
            let mean = sound.iter().map(|s| s[0]).sum::<f32>() / sound.len() as f32;
            assert!(mean.abs() < 0.02, "{} : décalage {mean}", effect.id);
            assert_eq!(sound, make(effect.id).unwrap(), "{}", effect.id);
        }
        assert!(make("inconnu").is_none());
    }
}
