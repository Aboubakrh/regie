//! Compositeur : fabrique une musique originale, libre de droits, à partir
//! d'un style, d'un tempo et d'un tirage. Le même tirage redonne la même musique.
use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use super::error::{Error, Result};

pub const SAMPLE_RATE: u32 = 48_000;
pub(super) const SR: f32 = SAMPLE_RATE as f32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    Techno,
    House,
    Afro,
    Trap,
    Lofi,
    Ambient,
}

impl Genre {
    pub fn label(self) -> &'static str {
        match self {
            Genre::Techno => "techno",
            Genre::House => "house",
            Genre::Afro => "afro",
            Genre::Trap => "trap",
            Genre::Lofi => "lo-fi",
            Genre::Ambient => "ambiance",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Recipe {
    pub genre: Genre,
    pub bpm: u32,
    pub seconds: u32,
    /// 1 : discret, 2 : équilibré, 3 : intense.
    pub energy: u8,
    pub seed: u32,
}

impl Recipe {
    pub fn check(&self) -> Result<()> {
        if !(50..=180).contains(&self.bpm) || !(5..=600).contains(&self.seconds) || !(1..=3).contains(&self.energy) {
            return Err(Error::Invalid("Réglage de musique hors limites".into()));
        }
        Ok(())
    }
}

pub(super) struct Random(pub(super) u32);

impl Random {
    pub(super) fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// Entre -1 et 1.
    pub(super) fn noise(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }

    pub(super) fn chance(&mut self, p: f32) -> bool {
        (self.next() as f32 / u32::MAX as f32) < p
    }

    pub(super) fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

/// Filtre à variable d'état : stable même quand la coupure bouge vite.
#[derive(Default, Clone, Copy)]
pub(super) struct Filter {
    a: f32,
    b: f32,
}

impl Filter {
    /// Renvoie le passe-bas et le passe-haut.
    pub(super) fn run(&mut self, x: f32, cutoff: f32, resonance: f32) -> (f32, f32) {
        let g = (PI * cutoff.clamp(20.0, SR * 0.45) / SR).tan();
        let k = 2.0 - 1.9 * resonance;
        let high = (x - (g + k) * self.a - self.b) / (1.0 + g * (g + k));
        let band = g * high + self.a;
        let low = g * band + self.b;
        self.a = g * high + band;
        self.b = g * band + low;
        (low, high)
    }
}

/// Dent de scie adoucie à la cassure, pour éviter les sifflements parasites.
struct Saw {
    phase: f32,
    step: f32,
}

impl Saw {
    fn new(freq: f32, phase: f32) -> Self {
        Self { phase, step: freq / SR }
    }

    fn next(&mut self) -> f32 {
        self.phase = (self.phase + self.step).fract();
        let (p, d) = (self.phase, self.step);
        let bend = if p < d {
            let x = p / d;
            x + x - x * x - 1.0
        } else if p > 1.0 - d {
            let x = (p - 1.0) / d;
            x * x + x + x + 1.0
        } else {
            0.0
        };
        2.0 * p - 1.0 - bend
    }
}

fn hertz(note: i32) -> f32 {
    440.0 * 2f32.powf((note - 69) as f32 / 12.0)
}

pub type Stereo = Vec<[f32; 2]>;

/// Les pistes, mélangées seulement à la fin.
struct Studio {
    drums: Stereo,
    bass: Stereo,
    music: Stereo,
    /// Envoi vers la réverbération.
    space: Stereo,
    kicks: Vec<usize>,
    random: Random,
}

impl Studio {
    fn new(length: usize, seed: u32) -> Self {
        let empty = || vec![[0.0; 2]; length];
        Self {
            drums: empty(),
            bass: empty(),
            music: empty(),
            space: empty(),
            kicks: Vec::new(),
            // Un tirage nul bloquerait le générateur.
            random: Random(seed.wrapping_mul(2_654_435_761) | 1),
        }
    }
}

pub(super) fn add(track: &mut Stereo, at: usize, seconds: f32, pan: f32, mut voice: impl FnMut(f32) -> f32) {
    let (left, right) = ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0));
    let end = track.len().min(at + (seconds * SR) as usize);
    for (i, out) in track.iter_mut().enumerate().take(end).skip(at) {
        let x = voice((i - at) as f32 / SR);
        out[0] += x * left;
        out[1] += x * right;
    }
}

impl Studio {
    fn kick(&mut self, at: usize, gain: f32, depth: f32, length: f32) {
        self.kicks.push(at);
        let mut phase = 0.0;
        add(&mut self.drums, at, length * 2.5, 0.0, |t| {
            phase += (depth + 150.0 * (-t / 0.022).exp() + 40.0 * (-t / 0.09).exp()) / SR;
            let click = (-t / 0.002).exp() * 0.35;
            ((phase * TAU).sin() * 1.6).tanh() * (-t / length).exp() * gain + click * gain * (t * 9_000.0).sin()
        });
    }

    fn noise(&mut self, at: usize, gain: f32, pan: f32, decay: f32, low: f32, high: f32) {
        let random = &mut self.random;
        let (mut a, mut b) = (Filter::default(), Filter::default());
        add(&mut self.drums, at, decay * 7.0, pan, |t| {
            let x = a.run(random.noise(), low, 0.2).1;
            b.run(x, high, 0.0).0 * (-t / decay).exp() * gain
        });
    }

    fn hat(&mut self, at: usize, gain: f32, open: bool) {
        let pan = self.random.noise() * 0.15;
        self.noise(at, gain, pan, if open { 0.11 } else { 0.022 }, 7_500.0, 15_000.0);
    }

    fn clap(&mut self, at: usize, gain: f32) {
        for (delay, part) in [(0.0, 0.5), (0.011, 0.6), (0.023, 1.0)] {
            self.noise(at + (delay * SR) as usize, gain * part, 0.0, if part == 1.0 { 0.085 } else { 0.006 }, 900.0, 5_500.0);
        }
        let random = &mut self.random;
        let mut filter = Filter::default();
        add(&mut self.space, at, 0.2, 0.0, |t| filter.run(random.noise(), 1_200.0, 0.0).1 * (-t / 0.05).exp() * gain * 0.4);
    }

    fn snare(&mut self, at: usize, gain: f32) {
        self.noise(at, gain * 0.8, 0.0, 0.075, 1_400.0, 9_000.0);
        let mut phase = 0.0;
        add(&mut self.drums, at, 0.25, 0.0, |t| {
            phase += (185.0 + 90.0 * (-t / 0.015).exp()) / SR;
            (phase * TAU).sin() * (-t / 0.055).exp() * gain * 0.7
        });
    }

    /// Percussion de peau ou de bois, selon la hauteur.
    fn tom(&mut self, at: usize, note: i32, gain: f32, pan: f32) {
        let (freq, mut phase) = (hertz(note), 0.0);
        add(&mut self.drums, at, 0.4, pan, |t| {
            phase += freq * (1.0 + 0.5 * (-t / 0.012).exp()) / SR;
            (phase * TAU).sin() * (-t / 0.06).exp() * gain
        });
    }

    fn bass(&mut self, at: usize, note: i32, seconds: f32, gain: f32, bright: f32) {
        let (mut saw, mut filter, mut sub) = (Saw::new(hertz(note), 0.0), Filter::default(), 0.0);
        let step = hertz(note) / SR;
        add(&mut self.bass, at, seconds + 0.06, 0.0, |t| {
            sub += step;
            let shape = (t / 0.004).min(1.0) * (1.0 - ((t - seconds) / 0.06).clamp(0.0, 1.0));
            let cutoff = 90.0 + bright * (0.25 + (-t / 0.09).exp());
            (filter.run(saw.next(), cutoff, 0.45).0 * 0.8 + (sub * TAU).sin() * 0.6) * shape * gain
        });
    }

    /// Basse ronde et longue, qui glisse au départ.
    fn deep(&mut self, at: usize, note: i32, seconds: f32, gain: f32, slide: f32) {
        let (freq, mut phase) = (hertz(note), 0.0);
        add(&mut self.bass, at, seconds + 0.08, 0.0, |t| {
            phase += freq * (1.0 + slide * (-t / 0.035).exp()) / SR;
            let shape = (t / 0.003).min(1.0) * (-t / (seconds * 0.9)).exp() * (1.0 - ((t - seconds) / 0.08).clamp(0.0, 1.0));
            ((phase * TAU).sin() * 1.7).tanh() * shape * gain
        });
    }

    fn pad(&mut self, at: usize, notes: &[i32], seconds: f32, gain: f32, cutoff: f32, attack: f32) {
        for &note in notes {
            for (cents, pan) in [(-9.0f32, -0.7f32), (0.0, 0.0), (8.0, 0.7)] {
                let start = self.random.noise().abs();
                let mut saw = Saw::new(hertz(note) * 2f32.powf(cents / 1_200.0), start);
                let mut filter = Filter::default();
                let release = (seconds * 0.35).min(1.2);
                let mut voice = |t: f32| {
                    let shape = (t / attack).min(1.0) * (1.0 - ((t - seconds) / release).clamp(0.0, 1.0));
                    let sweep = 1.0 + 0.35 * (t * 0.9 + start * TAU).sin();
                    filter.run(saw.next(), cutoff * sweep, 0.15).0 * shape * gain
                };
                let length = seconds + release;
                let end = self.music.len().min(at + (length * SR) as usize);
                for i in at.min(end)..end {
                    let x = voice((i - at) as f32 / SR);
                    let (l, r) = (x * (1.0 - pan).min(1.0), x * (1.0 + pan).min(1.0));
                    self.music[i][0] += l;
                    self.music[i][1] += r;
                    self.space[i][0] += l * 0.35;
                    self.space[i][1] += r * 0.35;
                }
            }
        }
    }

    /// Note courte, avec deux échos qui passent d'un côté à l'autre.
    fn pluck(&mut self, at: usize, note: i32, gain: f32, bright: f32, echo: f32) {
        for (n, (level, pan)) in [(1.0, 0.0), (0.38, -0.6), (0.18, 0.6)].into_iter().enumerate() {
            let (mut saw, mut filter) = (Saw::new(hertz(note), 0.0), Filter::default());
            let start = at + (n as f32 * echo * SR) as usize;
            let mut voice = |t: f32| {
                filter.run(saw.next(), 250.0 + bright * (-t / 0.07).exp(), 0.35).0 * (t / 0.002).min(1.0) * (-t / 0.14).exp() * gain * level
            };
            add(&mut self.music, start, 0.9, pan, &mut voice);
        }
        let mut phase = 0.0;
        add(&mut self.space, at, 0.6, 0.0, |t| {
            phase += hertz(note) / SR;
            (phase * TAU).sin() * (-t / 0.12).exp() * gain * 0.25
        });
    }

    /// Piano électrique : une sinusoïde qui en fait vibrer une autre.
    fn keys(&mut self, at: usize, note: i32, seconds: f32, gain: f32) {
        let (step, mut phase) = (hertz(note) / SR, 0.0);
        let pan = ((note - 62) as f32 / 40.0).clamp(-0.5, 0.5);
        let mut voice = |t: f32| {
            phase += step * (1.0 + 0.0025 * (t * 5.0 * TAU).sin());
            let tine = (phase * 2.0 * TAU).sin() * 0.9 * (-t / 0.35).exp();
            (phase * TAU + tine).sin() * (t / 0.004).min(1.0) * (-t / 1.1).exp() * (1.0 - ((t - seconds) / 0.2).clamp(0.0, 1.0)) * gain
        };
        add(&mut self.music, at, seconds + 0.2, pan, &mut voice);
        let mut phase = 0.0;
        add(&mut self.space, at, seconds, pan, |t| {
            phase += step;
            (phase * TAU).sin() * (-t / 0.6).exp() * gain * 0.25
        });
    }
}

/// Place d'une mesure dans le morceau.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Intro,
    Build,
    Main,
    Break,
    Outro,
}

fn part(bar: usize, bars: usize) -> Part {
    let place = bar as f32 / bars as f32;
    // Une vidéo courte n'a pas le temps d'installer une longue introduction.
    match () {
        _ if bars < 6 => Part::Main,
        _ if place < 0.08 => Part::Intro,
        _ if place < 0.2 => Part::Build,
        _ if bars >= 16 && (0.55..0.66).contains(&place) => Part::Break,
        _ if place >= 0.93 => Part::Outro,
        _ => Part::Main,
    }
}

const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];

/// Note de la gamme, `degree` pouvant dépasser une octave.
fn degree(root: i32, degree: i32) -> i32 {
    root + 12 * degree.div_euclid(7) + MINOR[degree.rem_euclid(7) as usize]
}

fn chord(root: i32, first: i32, size: i32) -> Vec<i32> {
    (0..size).map(|i| degree(root, first + 2 * i)).collect()
}

/// Musique en stéréo, à 48 000 valeurs par seconde.
pub fn compose(recipe: &Recipe) -> Stereo {
    let length = (recipe.seconds * SAMPLE_RATE) as usize;
    let mut s = Studio::new(length, recipe.seed);
    let sixteenth = 60.0 / recipe.bpm as f32 / 4.0;
    let bars = (recipe.seconds as f32 / (sixteenth * 16.0)).ceil() as usize;
    let root = 33 + s.random.below(8) as i32;
    match recipe.genre {
        Genre::Techno => techno(&mut s, recipe, bars, sixteenth, root),
        Genre::House => house(&mut s, recipe, bars, sixteenth, root),
        Genre::Afro => afro(&mut s, recipe, bars, sixteenth, root),
        Genre::Trap => trap(&mut s, recipe, bars, sixteenth, root),
        Genre::Lofi => lofi(&mut s, recipe, bars, sixteenth, root),
        Genre::Ambient => ambient(&mut s, recipe, bars, sixteenth, root),
    }
    master(s, recipe)
}

/// Position d'une double croche. `swing` retarde une sur deux.
fn position(bar: usize, step: usize, sixteenth: f32, swing: f32) -> usize {
    let late = if step % 2 == 1 { swing * sixteenth } else { 0.0 };
    (((bar * 16 + step) as f32 * sixteenth + late) * SR) as usize
}

fn techno(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let energy = recipe.energy as f32;
    // Un motif court, répété : c'est son filtre qui raconte l'histoire.
    let riff: Vec<Option<i32>> = (0..16).map(|i| (i % 4 != 0 && s.random.chance(0.42)).then(|| s.random.pick(&[0, 0, 2, 4, 6, 7]))).collect();
    let rolling: Vec<i32> = (0..16).map(|_| if s.random.chance(0.15) { 12 } else { 0 }).collect();
    let stab = s.random.pick(&[[3, 6, 11], [2, 7, 10], [6, 11, 14]]);
    for bar in 0..bars {
        let part = part(bar, bars);
        let shift = if bar % 8 >= 6 { s.random.pick(&[0, 0, -2]) } else { 0 };
        let open = 700.0 + 1_500.0 * energy / 3.0 * (0.5 + 0.5 * (bar as f32 / 8.0 * TAU).sin());
        for i in 0..16 {
            let at = position(bar, i, step, 0.0);
            if i % 4 == 0 && part != Part::Break {
                s.kick(at, 0.95, 47.0, 0.16);
            }
            if i % 4 == 2 && part != Part::Intro {
                s.hat(at, 0.16, true);
            }
            if part != Part::Break && energy >= 2.0 {
                let accent = if i % 2 == 0 { 0.07 } else { 0.045 };
                s.hat(at, accent, false);
            }
            if i % 8 == 4 && matches!(part, Part::Main) {
                s.clap(at, 0.26);
            }
            if i % 4 != 0 && !matches!(part, Part::Intro | Part::Break) {
                s.bass(at, root + rolling[i] + shift, step * 0.75, 0.42, 380.0 + open * 0.3);
            }
            if let Some(note) = riff[i].filter(|_| matches!(part, Part::Main | Part::Break | Part::Build)) {
                s.pluck(at, degree(root + 24, note) + shift, 0.17, open, step * 3.0);
            }
            if energy >= 3.0 && part == Part::Main && [3, 11].contains(&i) {
                for note in stab {
                    s.pluck(at, root + 24 + note, 0.08, open * 1.2, step * 2.0);
                }
            }
        }
        if bar % 4 == 0 && matches!(part, Part::Break | Part::Main) {
            let level = if part == Part::Break { 0.05 } else { 0.02 };
            s.pad(position(bar, 0, step, 0.0), &chord(root + 24, 0, 3), step * 62.0, level, open, 0.8);
        }
    }
}

fn house(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let changes = s.random.pick(&[[0, 5, 2, 6], [0, 3, 5, 6], [5, 6, 0, 0], [0, 2, 5, 3]]);
    let stabs = s.random.pick(&[[0, 3, 6, 10], [2, 5, 8, 11], [0, 6, 9, 14]]);
    let walk = s.random.pick(&[[0, 3, 6, 11], [2, 6, 10, 14], [0, 6, 10, 13]]);
    for bar in 0..bars {
        let part = part(bar, bars);
        let first = changes[bar % 4];
        for i in 0..16 {
            let at = position(bar, i, step, 0.14);
            if i % 4 == 0 && part != Part::Break {
                s.kick(at, 0.9, 50.0, 0.14);
            }
            if i % 4 == 2 {
                s.hat(at, 0.15, true);
            }
            if i % 8 == 4 && part != Part::Intro {
                s.clap(at, 0.3);
            }
            if recipe.energy >= 2 && part == Part::Main {
                s.hat(at, if i % 4 == 3 { 0.08 } else { 0.035 }, false);
            }
            if walk.contains(&i) && !matches!(part, Part::Intro | Part::Break) {
                let octave = if i > 9 && s.random.chance(0.35) { 12 } else { 0 };
                s.bass(at, degree(root, first) + octave, step * 1.6, 0.46, 700.0);
            }
            if stabs.contains(&i) && part != Part::Intro {
                for note in chord(root + 24, first, 4) {
                    s.pluck(at, note, 0.1, 1_500.0 + 500.0 * recipe.energy as f32, step * 3.0);
                }
            }
        }
        if part != Part::Intro {
            s.pad(position(bar, 0, step, 0.0), &chord(root + 24, first, 3), step * 15.0, 0.022, 1_100.0, 0.25);
        }
    }
}

fn afro(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let changes = s.random.pick(&[[0, 0, 5, 6], [0, 3, 0, 6], [5, 5, 6, 0]]);
    let drums: Vec<Option<i32>> = (0..32).map(|i| (i % 8 != 0 && s.random.chance(0.4)).then(|| s.random.pick(&[52, 55, 59, 64]))).collect();
    let tune: Vec<Option<i32>> = (0..32).map(|_| s.random.chance(0.26).then(|| s.random.pick(&[0, 2, 4, 6, 7, 9]))).collect();
    for bar in 0..bars {
        let part = part(bar, bars);
        let first = changes[bar % 4];
        for i in 0..16 {
            let at = position(bar, i, step, 0.1);
            if i % 4 == 0 && !matches!(part, Part::Break) {
                s.kick(at, 0.72, 48.0, 0.13);
            }
            // Le shaker donne le mouvement, plus fort à contretemps.
            s.noise(at, if i % 4 == 2 { 0.1 } else { 0.05 }, 0.25, 0.03, 5_500.0, 12_000.0);
            if [3, 6, 10, 12].contains(&i) && part != Part::Intro {
                s.tom(at, 81, 0.13, -0.3);
            }
            if let Some(note) = drums[(bar % 2) * 16 + i].filter(|_| recipe.energy >= 2 || part == Part::Main) {
                let pan = s.random.noise() * 0.6;
                s.tom(at, note, 0.2, pan);
            }
            // Basse percussive, posée autour des temps plutôt que dessus.
            if [3, 6, 11, 14].contains(&i) && !matches!(part, Part::Intro | Part::Break) {
                s.deep(at, degree(root, first), step * 2.6, 0.55, 0.9);
            }
            if let Some(note) = tune[(bar % 2) * 16 + i].filter(|_| matches!(part, Part::Main | Part::Break)) {
                s.pluck(at, degree(root + 36, note), 0.12, 1_300.0, step * 3.0);
            }
        }
        if part != Part::Intro {
            s.pad(position(bar, 0, step, 0.0), &chord(root + 24, first, 4), step * 15.0, 0.026, 900.0, 0.3);
        }
    }
}

fn trap(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let changes = s.random.pick(&[[0, 0, 5, 4], [0, 5, 3, 4], [0, 0, 3, 6]]);
    let kicks = s.random.pick(&[[0, 7, 10], [0, 6, 11], [0, 3, 10]]);
    let bell: Vec<Option<i32>> = (0..32).map(|i| (i % 2 == 0 && s.random.chance(0.5)).then(|| s.random.pick(&[0, 2, 4, 4, 5, 7]))).collect();
    for bar in 0..bars {
        let part = part(bar, bars);
        let first = changes[bar % 4];
        let busy = !matches!(part, Part::Intro | Part::Break);
        for i in 0..16 {
            // La batterie va deux fois moins vite que les charlestons.
            let at = position(bar, i, step, 0.0);
            if busy && kicks.contains(&i) {
                s.kick(at, 0.8, 45.0, 0.12);
                s.deep(at, degree(root - 5, first), step * 5.0, 0.62, 0.6);
            }
            if busy && i == 8 {
                s.snare(at, 0.5);
                s.clap(at, 0.22);
            }
            if part != Part::Intro && i % 2 == 0 {
                s.hat(at, 0.11, false);
                // Roulements en triolets ou en triples croches.
                if recipe.energy >= 2 && s.random.chance(0.05 * recipe.energy as f32) {
                    let parts = s.random.pick(&[3usize, 4, 6]);
                    for n in 1..parts {
                        s.hat(at + (n as f32 * 2.0 * step / parts as f32 * SR) as usize, 0.05 + 0.05 * n as f32 / parts as f32, false);
                    }
                }
            }
            if let Some(note) = bell[(bar % 2) * 16 + i] {
                s.keys(at, degree(root + 36, first + note), step * 4.0, 0.13);
            }
        }
        s.pad(position(bar, 0, step, 0.0), &chord(root + 24, first, 3), step * 15.0, 0.02, 650.0, 0.4);
    }
}

fn lofi(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let changes = s.random.pick(&[[3, 6, 2, 5], [0, 5, 3, 4], [5, 4, 2, 0]]);
    let swing = 0.28;
    for bar in 0..bars {
        let part = part(bar, bars);
        let first = changes[bar % 4];
        let drums = !matches!(part, Part::Intro | Part::Break);
        for i in 0..16 {
            // Un léger retard au hasard : personne ne joue comme une horloge.
            let human = (s.random.noise().abs() * 0.008 * SR) as usize;
            let at = position(bar, i, step, swing) + human;
            if drums && (i == 0 || i == 10 || (i == 7 && bar % 2 == 1)) {
                s.kick(at, 0.62, 50.0, 0.1);
            }
            if drums && i % 8 == 4 {
                s.snare(at, 0.32);
            }
            if drums && i % 2 == 0 && recipe.energy >= 2 {
                s.hat(at, if i % 4 == 2 { 0.07 } else { 0.045 }, false);
            }
            if i == 0 || (i == 10 && s.random.chance(0.6)) {
                for (n, note) in chord(root + 24, first, 4).into_iter().enumerate() {
                    s.keys(at + n * 500, note, step * if i == 0 { 9.0 } else { 6.0 }, 0.15);
                }
            }
            if [0, 6, 10].contains(&i) && part != Part::Intro {
                s.deep(at, degree(root, first), step * 3.5, 0.36, 0.05);
            }
            if i % 2 == 0 && part != Part::Intro && s.random.chance(0.16) {
                let note = s.random.pick(&[0, 2, 4, 6, 7, 9]);
                s.keys(at, degree(root + 36, first + note), step * 3.0, 0.1);
            }
        }
    }
    // Souffle de vieux disque, très bas.
    let random = &mut s.random;
    let mut filter = Filter::default();
    for out in &mut s.music {
        let dust = if random.chance(0.000_06) { random.noise() * 0.12 } else { 0.0 };
        let x = filter.run(random.noise(), 3_000.0, 0.0).0 * 0.006 + dust;
        out[0] += x;
        out[1] += x;
    }
}

fn ambient(s: &mut Studio, recipe: &Recipe, bars: usize, step: f32, root: i32) {
    let changes = s.random.pick(&[[0, 5, 3, 6], [5, 2, 0, 3], [0, 3, 5, 3]]);
    for bar in 0..bars {
        let first = changes[bar / 2 % 4];
        if bar % 2 == 0 {
            let at = position(bar, 0, step, 0.0);
            s.pad(at, &chord(root + 24, first, 4), step * 31.0, 0.05, 750.0, 1.4);
            s.pad(at, &[degree(root + 12, first)], step * 31.0, 0.06, 300.0, 1.0);
        }
        for i in 0..16 {
            if i % 2 == 0 && s.random.chance(0.1 * recipe.energy as f32) {
                let note = s.random.pick(&[0, 2, 4, 6, 7, 9, 11]);
                s.keys(position(bar, i, step, 0.0), degree(root + 36, first + note), step * 8.0, 0.13);
            }
        }
    }
}

/// Réverbération : des échos très serrés, de longueurs sans rapport entre elles.
pub(super) fn reverb(input: &Stereo) -> Stereo {
    const COMBS: [usize; 6] = [1_687, 1_861, 2_053, 2_251, 2_399, 2_617];
    const DIFFUSERS: [usize; 2] = [605, 241];
    let mut out = vec![[0.0; 2]; input.len()];
    for side in 0..2 {
        let spread = side * 37;
        let mut combs: Vec<(Vec<f32>, usize, f32)> = COMBS.iter().map(|n| (vec![0.0; n + spread], 0, 0.0)).collect();
        let mut diffusers: Vec<(Vec<f32>, usize)> = DIFFUSERS.iter().map(|n| (vec![0.0; n + spread], 0)).collect();
        for (i, x) in input.iter().enumerate() {
            let mut sum = 0.0;
            for (line, at, tone) in &mut combs {
                let echo = line[*at];
                *tone = echo * 0.7 + *tone * 0.3;
                line[*at] = x[side] + *tone * 0.83;
                *at = (*at + 1) % line.len();
                sum += echo;
            }
            let mut y = sum / COMBS.len() as f32;
            for (line, at) in &mut diffusers {
                let old = line[*at];
                line[*at] = y + old * 0.5;
                y = old - y * 0.5;
                *at = (*at + 1) % line.len();
            }
            out[i][side] = y;
        }
    }
    out
}

const PEAK: f32 = 0.84;

fn master(s: Studio, recipe: &Recipe) -> Stereo {
    let wet = reverb(&s.space);
    // La grosse caisse écarte brièvement le reste : c'est ce qui donne le rebond.
    let depth = match recipe.genre {
        Genre::Techno | Genre::House => 0.7,
        Genre::Afro | Genre::Trap => 0.45,
        Genre::Lofi | Genre::Ambient => 0.2,
    };
    let mut kicks = s.kicks.iter().copied().peekable();
    let mut since = f32::MAX;
    let mut low = [Filter::default(); 2];
    let mut out: Stereo = (0..s.drums.len())
        .map(|i| {
            since += 1.0 / SR;
            while kicks.next_if(|k| *k <= i).is_some() {
                since = 0.0;
            }
            let room = 1.0 - depth * (-since / 0.1).exp();
            std::array::from_fn(|c| {
                let x = s.drums[i][c] + s.bass[i][c] * room + (s.music[i][c] + wet[i][c] * 1.1) * (0.35 + 0.65 * room);
                (low[c].run(x, 28.0, 0.0).1 * 1.25).tanh()
            })
        })
        .collect();
    let peak = out.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs())).max(0.001);
    let fade_out = (SR * 1.5).min(out.len() as f32 / 4.0);
    let length = out.len() as f32;
    for (i, frame) in out.iter_mut().enumerate() {
        let shape = (i as f32 / 480.0).min(1.0) * ((length - i as f32) / fade_out).min(1.0);
        *frame = frame.map(|x| x / peak * PEAK * shape);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(genre: Genre, seed: u32) -> Recipe {
        Recipe { genre, bpm: 180, seconds: 9, energy: 3, seed }
    }

    #[test]
    fn chaque_style_donne_un_son_propre() {
        for genre in [Genre::Techno, Genre::House, Genre::Afro, Genre::Trap, Genre::Lofi, Genre::Ambient] {
            let music = compose(&recipe(genre, 7));
            assert_eq!(music.len(), 9 * SAMPLE_RATE as usize);
            let peak = music.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((0.7..=0.85).contains(&peak), "{genre:?} : crête {peak}");
            // Aucune seconde vide au milieu, aucune valeur impossible.
            for second in music.chunks(SAMPLE_RATE as usize).take(7) {
                let power = second.iter().flatten().map(|x| x * x).sum::<f32>() / second.len() as f32;
                assert!(power.is_finite() && power > 1e-5, "{genre:?} : {power}");
            }
        }
    }

    #[test]
    fn le_tirage_decide_de_la_musique() {
        let short = |seed| Recipe { seconds: 5, ..recipe(Genre::Techno, seed) };
        assert!(compose(&short(3)) == compose(&short(3)));
        assert!(compose(&short(3)) != compose(&short(4)));
    }
}
