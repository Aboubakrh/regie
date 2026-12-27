//! Couleurs d'un plan. Tous les réglages tiennent dans une seule table : la même
//! sert à l'aperçu et à l'export, qui ne peuvent donc pas se contredire.
use serde::{Deserialize, Serialize};

use super::error::{Error, Result};

/// Points par côté de la table.
pub const SIDE: usize = 33;

/// Ambiance prête à l'emploi.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    None,
    Clean,
    Vivid,
    Warm,
    Cold,
    Cinema,
    Film,
    Night,
    Retro,
    Sepia,
    Mono,
    Noir,
    Negative,
}

/// Réglages de -100 à 100, sauf `fade` et `strength`, de 0 à 100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Grade {
    pub exposure: i32,
    pub contrast: i32,
    pub highlights: i32,
    pub shadows: i32,
    pub saturation: i32,
    /// Ravive surtout les couleurs ternes et épargne la peau.
    pub vibrance: i32,
    pub temperature: i32,
    pub tint: i32,
    pub fade: i32,
    pub filter: Filter,
    pub strength: i32,
    /// Table « .cube » importée, appliquée en dernier.
    pub lut: Option<String>,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0,
            contrast: 0,
            highlights: 0,
            shadows: 0,
            saturation: 0,
            vibrance: 0,
            temperature: 0,
            tint: 0,
            fade: 0,
            filter: Filter::None,
            strength: 100,
            lut: None,
        }
    }
}

type Color = [f64; 3];

fn luma(c: Color) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn mix(a: Color, b: Color, part: f64) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
}

fn clamp(c: Color) -> Color {
    c.map(|v| v.clamp(0.0, 1.0))
}

fn saturate(c: Color, amount: f64) -> Color {
    let y = luma(c);
    c.map(|v| y + (v - y) * amount)
}

/// Courbe en S autour du gris moyen. Une valeur négative adoucit.
fn contrast(c: Color, amount: f64) -> Color {
    if amount < 0.0 {
        return c.map(|v| 0.5 + (v - 0.5) * (1.0 + 0.7 * amount));
    }
    c.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let curve = if v < 0.5 { 4.0 * v.powi(3) } else { 1.0 - 4.0 * (1.0 - v).powi(3) };
        v + (curve - v) * amount
    })
}

/// Gains appliqués à la lumière, comme le ferait un filtre devant l'objectif.
fn light(c: Color, gains: Color) -> Color {
    std::array::from_fn(|i| (c[i].max(0.0).powf(2.2) * gains[i]).powf(1.0 / 2.2))
}

/// Teinte différente dans les ombres et dans les lumières.
fn split_tone(c: Color, shadows: Color, highlights: Color) -> Color {
    let y = luma(c).clamp(0.0, 1.0);
    std::array::from_fn(|i| c[i] + shadows[i] * (1.0 - y) + highlights[i] * y)
}

impl Filter {
    fn apply(self, c: Color) -> Color {
        match self {
            Self::None => c,
            Self::Clean => contrast(light(saturate(c, 1.05), [1.12, 1.12, 1.14]), 0.18),
            Self::Vivid => contrast(saturate(c, 1.45), 0.25),
            Self::Warm => saturate(light(c, [1.2, 1.03, 0.78]), 1.08),
            Self::Cold => saturate(light(c, [0.82, 1.0, 1.22]), 0.95),
            Self::Cinema => split_tone(contrast(saturate(c, 0.92), 0.35), [-0.05, 0.01, 0.06], [0.06, 0.01, -0.07]),
            Self::Film => split_tone(contrast(saturate(c, 0.8), -0.18), [0.03, 0.035, 0.05], [0.02, 0.01, -0.03]),
            Self::Night => saturate(light(contrast(c, 0.3), [0.42, 0.55, 0.95]), 0.75),
            Self::Retro => split_tone(contrast(saturate(c, 0.7), -0.1), [0.07, 0.02, 0.04], [0.04, 0.02, -0.1]),
            Self::Sepia => {
                let y = luma(c);
                [y * 1.08 + 0.05, y * 0.9 + 0.03, y * 0.68]
            }
            Self::Mono => [luma(c); 3],
            Self::Noir => contrast([luma(c); 3], 0.75),
            Self::Negative => c.map(|v| 1.0 - v),
        }
    }
}

impl Grade {
    pub fn is_neutral(&self) -> bool {
        *self == Self { strength: self.strength, ..Self::default() }
    }

    pub fn check(&self) -> Result<()> {
        let signed = [
            self.exposure,
            self.contrast,
            self.highlights,
            self.shadows,
            self.saturation,
            self.vibrance,
            self.temperature,
            self.tint,
        ];
        let share = [self.fade, self.strength];
        if signed.iter().any(|v| v.abs() > 100) || share.iter().any(|v| !(0..=100).contains(v)) {
            return Err(Error::Invalid("Réglage de couleur hors limites".into()));
        }
        Ok(())
    }

    fn apply(&self, color: Color) -> Color {
        let part = |v: i32| f64::from(v) / 100.0;
        let (warm, tint) = (part(self.temperature), part(self.tint));
        let gain = 2f64.powf(1.6 * part(self.exposure));
        let balance = [1.0 + 0.35 * warm + 0.12 * tint, 1.0 - 0.22 * tint, 1.0 - 0.35 * warm + 0.12 * tint];
        let mut c = light(color, balance.map(|b| b * gain));
        if self.highlights != 0 || self.shadows != 0 {
            let y = luma(c).clamp(0.0, 1.0);
            // Le noir et le blanc purs ne bougent pas : seul le détail s'ouvre ou se referme.
            let move_ = part(self.shadows) * 1.6 * y * (1.0 - y).powi(3) + part(self.highlights) * 1.6 * y.powi(3) * (1.0 - y);
            let ratio = if y > 0.001 { (y + move_) / y } else { 1.0 };
            c = c.map(|v| v * ratio);
        }
        if self.contrast != 0 {
            c = contrast(c, part(self.contrast));
        }
        let spread = c.iter().copied().fold(0.0, f64::max) - c.iter().copied().fold(1.0, f64::min);
        let vivid = 1.0 + part(self.vibrance) * (1.0 - spread.clamp(0.0, 1.0));
        c = clamp(saturate(c, (1.0 + part(self.saturation)) * vivid));
        if self.fade > 0 {
            c = c.map(|v| v * (1.0 - 0.22 * part(self.fade)) + 0.13 * part(self.fade));
        }
        clamp(mix(c, clamp(self.filter.apply(c)), part(self.strength)))
    }

    /// Table complète, le rouge variant le plus vite. `last` est une table importée.
    pub fn table(&self, last: Option<&Table>) -> Table {
        let at = |i: usize| i as f64 / (SIDE - 1) as f64;
        let mut colors = Vec::with_capacity(SIDE.pow(3));
        for b in 0..SIDE {
            for g in 0..SIDE {
                for r in 0..SIDE {
                    let c = self.apply([at(r), at(g), at(b)]);
                    colors.push(match last {
                        Some(table) => mix(c, table.at(c), f64::from(self.strength) / 100.0),
                        None => c,
                    });
                }
            }
        }
        Table { side: SIDE, colors }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    side: usize,
    colors: Vec<Color>,
}

impl Table {
    /// Lit un fichier « .cube » en trois dimensions.
    pub fn parse(text: &str) -> Result<Self> {
        let refused = || Error::Invalid("Ce fichier .cube est illisible, ou n’est pas une table 3D".into());
        let mut side: usize = 0;
        let (mut low, mut high) = ([0.0; 3], [1.0; 3]);
        let mut colors = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let triple = |words: &[&str]| -> Option<Color> {
                let values: Vec<f64> = words.iter().filter_map(|w| w.parse().ok()).filter(|v: &f64| v.is_finite()).collect();
                values.try_into().ok()
            };
            match words[0] {
                "LUT_3D_SIZE" => side = words.get(1).and_then(|w| w.parse().ok()).ok_or_else(refused)?,
                "DOMAIN_MIN" => low = triple(&words[1..]).ok_or_else(refused)?,
                "DOMAIN_MAX" => high = triple(&words[1..]).ok_or_else(refused)?,
                word if word.starts_with(|c: char| c.is_ascii_alphabetic()) => {}
                _ => colors.push(triple(&words).ok_or_else(refused)?),
            }
        }
        let plain = low == [0.0; 3] && high == [1.0; 3];
        if !(2..=129).contains(&side) || colors.len() != side.pow(3) || !plain {
            return Err(refused());
        }
        Ok(Self { side, colors })
    }

    /// Couleur entre les points voisins.
    fn at(&self, c: Color) -> Color {
        let last = self.side - 1;
        let place = c.map(|v| v.clamp(0.0, 1.0) * last as f64);
        let base = place.map(|v| (v as usize).min(last.saturating_sub(1)));
        let mut sum = [0.0; 3];
        for corner in 0..8 {
            let step = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
            let share: f64 = (0..3)
                .map(|i| {
                    let part = place[i] - base[i] as f64;
                    if step[i] == 1 { part } else { 1.0 - part }
                })
                .product();
            let index = |i: usize| base[i] + step[i];
            let color = self.colors[(index(2) * self.side + index(1)) * self.side + index(0)];
            for i in 0..3 {
                sum[i] += color[i] * share;
            }
        }
        sum
    }

    pub fn cube(&self) -> String {
        let mut text = format!("LUT_3D_SIZE {}\n", self.side);
        for [r, g, b] in &self.colors {
            text += &format!("{r:.5} {g:.5} {b:.5}\n");
        }
        text
    }

    /// Octets RGBA, pour la carte graphique.
    pub fn pixels(&self) -> Vec<u8> {
        self.colors
            .iter()
            .flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).into_iter().chain([255]))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_reglage_neutre_ne_change_rien() {
        let neutral = Grade::default();
        assert!(neutral.is_neutral());
        for c in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.2, 0.5, 0.9]] {
            let out = neutral.apply(c);
            assert!((0..3).all(|i| (out[i] - c[i]).abs() < 1e-9), "{out:?}");
        }
    }

    #[test]
    fn chaque_curseur_va_dans_le_bon_sens() {
        let gray = [0.4, 0.4, 0.4];
        let set = |change: fn(&mut Grade)| {
            let mut grade = Grade::default();
            change(&mut grade);
            grade
        };
        assert!(set(|g| g.exposure = 50).apply(gray)[1] > 0.5);
        assert!(set(|g| g.exposure = -50).apply(gray)[1] < 0.35);
        assert!(set(|g| g.shadows = 80).apply([0.15; 3])[1] > 0.2);
        assert!(set(|g| g.highlights = -80).apply([0.8; 3])[1] < 0.75);
        let warm = set(|g| g.temperature = 60).apply(gray);
        assert!(warm[0] > gray[0] && warm[2] < gray[2]);
        let flat = set(|g| g.saturation = -100).apply([0.8, 0.3, 0.1]);
        assert!((flat[0] - flat[2]).abs() < 1e-9);
        assert!(set(|g| g.contrast = 50).apply([0.2; 3])[0] < 0.2);
        // Aucun curseur poussé à fond ne sort des couleurs possibles.
        for v in [-100, 100] {
            let mut wild = Grade { exposure: v, contrast: v, highlights: v, shadows: v, saturation: v, ..Grade::default() };
            (wild.vibrance, wild.temperature, wild.tint) = (v, v, v);
            let extreme = wild.table(None);
            assert!(extreme.colors.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
        }
    }

    #[test]
    fn lit_une_table_importee() {
        let grade = Grade { filter: Filter::Cinema, ..Grade::default() };
        let table = grade.table(None);
        let read = Table::parse(&format!("TITLE \"x\"\n# essai\n{}", table.cube())).unwrap();
        let (a, b) = (table.at([0.31, 0.62, 0.47]), read.at([0.31, 0.62, 0.47]));
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-4));
        assert_eq!(table.pixels().len(), SIDE.pow(3) * 4);
        assert!(Table::parse("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(Table::parse("bonjour").is_err());
    }
}
