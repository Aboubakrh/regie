//! Sous-titres au format ASS, lus par ffmpeg pour les dessiner dans l'image.
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use crate::domain::{
    entity::{Aspect, CaptionPlace, CaptionStyle},
    error::{Error, Result},
    montage::Montage,
};

/// Chemins relatifs : `C:\` casserait la syntaxe des filtres sous Windows.
pub const FILTER: &str = "ass=filename=textes.ass:fontsdir=police";
const FONT: &[u8] = include_bytes!("../../polices/SchibstedGrotesk-Bold.ttf");

/// Dossier de travail, effacé à la fin de l'assemblage.
pub struct Subtitles(PathBuf);

impl Subtitles {
    pub fn write(montage: &Montage, folder: &Path) -> Result<Self> {
        let made = Self(folder.to_owned());
        let write = || {
            fs::create_dir_all(folder.join("police"))?;
            fs::write(folder.join("police/SchibstedGrotesk-Bold.ttf"), FONT)?;
            fs::write(folder.join("textes.ass"), script(montage))
        };
        write().map_err(|e| Error::File(e.to_string()))?;
        Ok(made)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Subtitles {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn script(montage: &Montage) -> String {
    // Taille ASS : du haut au bas de la ligne, soit 1,47 fois celle du CSS.
    let (w, h, size) = match montage.aspect {
        Aspect::Portrait => (1080, 1920, 85),
        Aspect::Square => (1080, 1080, 74),
        Aspect::Landscape => (1920, 1080, 79),
    };
    // En vertical, les boutons des réseaux couvrent la droite et le bas de l'image.
    let (left, right, bottom, top) = match montage.aspect {
        Aspect::Portrait => (90, 150, 520, 250),
        Aspect::Square => (80, 80, 90, 90),
        Aspect::Landscape => (260, 260, 80, 80),
    };
    let (align, edge) = match montage.caption_place {
        CaptionPlace::Bottom => (2, bottom),
        CaptionPlace::Middle => (5, 0),
        CaptionPlace::Top => (8, top),
    };
    // Couleurs en ordre bleu, vert, rouge : #2B2D2F sur #FBFAF6, ou #FFFFFF sur #1B1C1E.
    let (text, edge_color, border, outline) = match montage.caption_style {
        CaptionStyle::Plate | CaptionStyle::None => ("&H002F2D2B", "&H00F6FAFB", 3, 16),
        CaptionStyle::Outline => ("&H00FFFFFF", "&H001E1C1B", 1, 5),
    };
    let mut ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, \
         Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, \
         MarginL, MarginR, MarginV, Encoding\n\
         Style: Voix,Schibsted Grotesk,{size},{text},{text},{edge_color},{edge_color},-1,0,0,0,100,100,0,0,{border},{outline},0,{align},{left},{right},{edge},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    for caption in &montage.captions {
        let _ = writeln!(
            ass,
            "Dialogue: 0,{},{},Voix,,0,0,0,,{}",
            time(caption.start_ms),
            time(caption.end_ms),
            plain(&caption.text)
        );
    }
    ass
}

fn time(ms: u64) -> String {
    let hundredths = (ms + 5) / 10;
    let (seconds, minutes) = (hundredths / 100, hundredths / 6_000);
    format!("{}:{:02}:{:02}.{:02}", minutes / 60, minutes % 60, seconds % 60, hundredths % 100)
}

/// Accolades et barres obliques commandent la mise en forme : le texte n'en contient pas.
fn plain(text: &str) -> String {
    let safe = text.replace('\\', "/").replace('{', "(").replace('}', ")");
    // Un saut de ligne terminerait l'instruction.
    safe.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrit_des_temps_et_des_textes_sans_danger() {
        assert_eq!(time(3_723_456), "1:02:03.46");
        assert_eq!(plain("{\\b1}Une ligne\nqui suit\u{a0}!"), "(/b1)Une ligne qui suit\u{a0}!");
    }
}
