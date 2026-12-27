//! Passage d'un plan au suivant. Il se joue au début du plan : la durée du
//! montage et le calage sur la voix ne changent jamais.
//! `src/domain/transitions.ts` dessine les mêmes dans l'atelier.
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transition {
    #[default]
    None,
    Fade,
    Black,
    White,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    CircleOpen,
    CircleClose,
    SmoothLeft,
    SmoothRight,
    Zoom,
    /// Modèle importé.
    Custom,
}

impl Transition {
    /// Nom chez ffmpeg.
    pub fn filter(self) -> Option<&'static str> {
        Some(match self {
            Self::None | Self::Custom => return None,
            Self::Fade => "fade",
            Self::Black => "fadeblack",
            Self::White => "fadewhite",
            Self::SlideLeft => "slideleft",
            Self::SlideRight => "slideright",
            Self::SlideUp => "slideup",
            Self::SlideDown => "slidedown",
            Self::WipeLeft => "wipeleft",
            Self::WipeRight => "wiperight",
            Self::WipeUp => "wipeup",
            Self::WipeDown => "wipedown",
            Self::CircleOpen => "circleopen",
            Self::CircleClose => "circleclose",
            Self::SmoothLeft => "smoothleft",
            Self::SmoothRight => "smoothright",
            Self::Zoom => "zoomin",
        })
    }
}

/// Façon dont un modèle importé se mélange aux deux plans.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blend {
    /// Noir et blanc : le nouveau plan apparaît dans les zones blanches.
    Mask,
    /// Noir et blanc inversé.
    Reverse,
    /// Vidéo à fond transparent posée sur la coupe.
    Alpha,
    /// Vidéo à fond noir : seule la lumière s'ajoute.
    Black,
    /// Vidéo à fond vert, retiré.
    Green,
}

/// Devine le mélange d'après de petites images RGBA, dans l'ordre du film.
pub fn guess_blend(frames: &[&[u8]], still: bool) -> Blend {
    let pixels = || frames.iter().flat_map(|f| f.chunks_exact(4));
    let total = pixels().count().max(1);
    let share = |test: &dyn Fn(&[u8]) -> bool| pixels().filter(|p| test(p)).count() as f64 / total as f64;
    if !still && share(&|p| p[3] < 240) > 0.02 {
        return Blend::Alpha;
    }
    let level = |frame: Option<&&[u8]>| {
        let frame = frame.copied().unwrap_or_default();
        frame.chunks_exact(4).map(|p| f64::from(p[1])).sum::<f64>() / (frame.len() / 4).max(1) as f64
    };
    let (first, last) = (level(frames.first()), level(frames.last()));
    let gray = share(&|p| p[..3].iter().max().unwrap_or(&0) - p[..3].iter().min().unwrap_or(&0) > 24) < 0.03;
    match () {
        () if still => Blend::Mask,
        () if gray && first < 60.0 && last > 195.0 => Blend::Mask,
        () if gray && first > 195.0 && last < 60.0 => Blend::Reverse,
        () if share(&|p| p[1] > 110 && p[1] as u16 > p[0] as u16 + 50 && p[1] as u16 > p[2] as u16 + 40) > 0.25 => {
            Blend::Green
        }
        () => Blend::Black,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devine_comment_poser_un_modele() {
        let plain = |r, g, b, a| [r, g, b, a].repeat(64);
        let (black, white) = (plain(0, 0, 0, 255), plain(255, 255, 255, 255));
        let (green, orange) = (plain(10, 200, 40, 255), plain(220, 120, 20, 255));
        let clear = plain(200, 30, 30, 0);
        assert_eq!(guess_blend(&[&black, &white], false), Blend::Mask);
        assert_eq!(guess_blend(&[&white, &black], false), Blend::Reverse);
        assert_eq!(guess_blend(&[&black, &orange, &black], false), Blend::Black);
        assert_eq!(guess_blend(&[&green, &orange, &green], false), Blend::Green);
        assert_eq!(guess_blend(&[&clear, &orange], false), Blend::Alpha);
        assert_eq!(guess_blend(&[&black], true), Blend::Mask);
    }
}
