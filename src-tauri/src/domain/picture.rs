//! Ce qu'on fait d'une image : la cadrer, la poser sur une autre, l'animer.
//! `src/domain/picture.ts` et `src/features/atelier/painter.ts` dessinent la même chose dans l'atelier.
use serde::{Deserialize, Serialize};

/// Partie du fichier montrée à un instant du plan. `x` et `y` désignent le centre, de 0 à 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Framing {
    pub at_ms: u64,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Framing {
    fn default() -> Self {
        Self { at_ms: 0, x: 0.5, y: 0.5, zoom: 1.0 }
    }
}

/// Un point par lequel passe un calque. Il glisse de l'un à l'autre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Move {
    /// Depuis le début du calque.
    pub at_ms: u64,
    pub x: f64,
    pub y: f64,
    /// Par rapport à la taille du calque.
    pub size: f64,
    pub rotation: f64,
    /// De 0 à 100.
    pub opacity: f64,
}

impl Default for Move {
    fn default() -> Self {
        Self { at_ms: 0, x: 0.5, y: 0.5, size: 1.0, rotation: 0.0, opacity: 100.0 }
    }
}

/// Endroit de l'écran occupé par le plan, en fractions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Default for Area {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
    }
}

impl Area {
    /// Rectangle en pixels pairs, à l'intérieur de l'image.
    pub fn pixels(&self, (w, h): (u32, u32)) -> (u32, u32, u32, u32) {
        let even = |v: f64, most: u32| ((v * f64::from(most) / 2.0).round() as u32 * 2).min(most);
        let (x, y) = (even(self.x.clamp(0.0, 0.9), w), even(self.y.clamp(0.0, 0.9), h));
        let side = |v: f64, most: u32, from: u32| even(v.clamp(0.05, 1.0), most).clamp(16, most - from);
        (x, y, side(self.w, w, x), side(self.h, h, y))
    }
}

/// Fenêtre dans le fichier, en pixels : centre, largeur, hauteur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
}

impl Window {
    pub fn left(&self) -> f64 {
        self.cx - self.w / 2.0
    }

    pub fn top(&self) -> f64 {
        self.cy - self.h / 2.0
    }
}

/// `whole` montre tout le fichier au zoom 1, au lieu de remplir le cadre.
pub fn window(framing: &Framing, whole: bool, source: (f64, f64), target: (f64, f64)) -> Window {
    let ((sw, sh), ratio) = (source, target.0 / target.1);
    let wide = sw / sh > ratio;
    let (w, h) = if wide == whole { (sw, sw / ratio) } else { (sh * ratio, sh) };
    let zoom = framing.zoom.clamp(1.0, 12.0);
    let (w, h) = (w / zoom, h / zoom);
    let center = |at: f64, side: f64, size: f64| {
        if size >= side { side / 2.0 } else { (at.clamp(0.0, 1.0) * side).clamp(size / 2.0, side - size / 2.0) }
    };
    Window { cx: center(framing.x, sw, w), cy: center(framing.y, sh, h), w, h }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Blur,
    Glow,
    Sharpen,
    Vignette,
    Grain,
    Film,
    Vhs,
    Glitch,
    Rgb,
    Pixel,
    Scan,
    Mirror,
    Flip,
    Shake,
    Pulse,
    Flash,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub kind: EffectKind,
    /// De 0 à 100.
    pub amount: u32,
}

/// Dosage de chaque ingrédient, de 0 à 1. « Vieux film » et « VHS » en mélangent plusieurs.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Doses {
    pub blur: f64,
    pub glow: f64,
    pub sharpen: f64,
    pub vignette: f64,
    pub grain: f64,
    pub flicker: f64,
    pub glitch: f64,
    pub rgb: f64,
    pub pixel: f64,
    pub scan: f64,
    pub shake: f64,
    pub pulse: f64,
    pub flash: f64,
    pub bars: f64,
    pub mirror: bool,
    pub flip: bool,
}

impl Doses {
    pub fn of(effects: &[Effect]) -> Self {
        let mut d = Self::default();
        for effect in effects {
            let a = f64::from(effect.amount.min(100)) / 100.0;
            if a == 0.0 {
                continue;
            }
            let add = |dose: &mut f64, more: f64| *dose = (*dose + more).min(1.0);
            match effect.kind {
                EffectKind::Blur => add(&mut d.blur, a),
                EffectKind::Glow => add(&mut d.glow, a),
                EffectKind::Sharpen => add(&mut d.sharpen, a),
                EffectKind::Vignette => add(&mut d.vignette, a),
                EffectKind::Grain => add(&mut d.grain, a),
                EffectKind::Glitch => add(&mut d.glitch, a),
                EffectKind::Rgb => add(&mut d.rgb, a),
                EffectKind::Pixel => add(&mut d.pixel, a),
                EffectKind::Scan => add(&mut d.scan, a),
                EffectKind::Shake => add(&mut d.shake, a),
                EffectKind::Pulse => add(&mut d.pulse, a),
                EffectKind::Flash => add(&mut d.flash, a),
                EffectKind::Bars => add(&mut d.bars, a),
                EffectKind::Mirror => d.mirror = true,
                EffectKind::Flip => d.flip = true,
                EffectKind::Film => {
                    add(&mut d.grain, 0.6 * a);
                    add(&mut d.vignette, 0.7 * a);
                    add(&mut d.flicker, a);
                }
                EffectKind::Vhs => {
                    add(&mut d.rgb, 0.4 * a);
                    add(&mut d.scan, 0.6 * a);
                    add(&mut d.grain, 0.5 * a);
                    add(&mut d.blur, 0.05 * a);
                }
            }
        }
        d
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Mélange d'un calque avec ce qui est dessous.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Normal,
    Screen,
    Multiply,
    Overlay,
    Softlight,
    Lighten,
    Darken,
    Difference,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Rect,
    Rounded,
    Circle,
}

/// Couleur de fond à rendre transparente.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    #[default]
    None,
    Green,
    Blue,
}

/// Arrivée et départ d'un calque.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entrance {
    None,
    #[default]
    Fade,
    Left,
    Right,
    Up,
    Down,
    /// Grandit d'un coup sec, en dépassant un peu sa taille.
    Pop,
    /// Grandit depuis un point.
    Grow,
    /// Arrive de plus près que l'écran.
    Zoom,
    /// Se trace, ou s'écrit lettre après lettre. Textes et dessins seulement.
    Write,
    /// Mot après mot. Textes seulement.
    Words,
}

/// Mouvement d'un calque tant qu'il est là.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Idle {
    #[default]
    None,
    /// Grandit lentement.
    Zoom,
    /// Monte et descend.
    Float,
    /// Bat comme un cœur.
    Pulse,
    /// Se balance.
    Swing,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadre_un_ecran_large_dans_une_video_verticale() {
        let (screen, phone) = ((1920.0, 1080.0), (1080.0, 1920.0));
        let cover = window(&Framing::default(), false, screen, phone);
        assert_eq!((cover.w, cover.h, cover.cx), (607.5, 1080.0, 960.0));
        // Un point trop près du bord ne montre jamais de vide.
        let corner = window(&Framing { x: 0.0, y: 1.0, zoom: 2.0, ..Framing::default() }, false, screen, phone);
        assert_eq!((corner.left(), corner.top() + corner.h), (0.0, 1080.0));
        let whole = window(&Framing::default(), true, screen, phone);
        assert_eq!((whole.w, whole.cy), (1920.0, 540.0));
        assert!(whole.h > 1080.0);
    }

    #[test]
    fn une_zone_garde_des_pixels_pairs() {
        assert_eq!(Area::default().pixels((1080, 1920)), (0, 0, 1080, 1920));
        assert_eq!(Area { x: 0.0, y: 0.6, w: 1.0, h: 0.4 }.pixels((1080, 1920)), (0, 1152, 1080, 768));
        let (x, y, w, h) = Area { x: 0.8, y: 0.9, w: 1.0, h: 1.0 }.pixels((1080, 1920));
        assert!(x + w <= 1080 && y + h <= 1920 && w % 2 == 0 && h % 2 == 0);
    }
}
