//! Sous-titres au format ASS, lus par ffmpeg pour les dessiner dans l'image.
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use crate::domain::{
    entity::{Aspect, CaptionEffect, CaptionPlace, CaptionStyle},
    error::{Error, Result},
    montage::Montage,
    transcript::Caption,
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
    let look = &montage.look;
    let size = size * look.size.clamp(50, 200) / 100;
    let (align, edge) = match look.place {
        CaptionPlace::Bottom => (2, bottom),
        CaptionPlace::Middle => (5, 0),
        CaptionPlace::Top => (8, top),
    };
    let place = Place {
        x: (left + w - right) / 2,
        y: match look.place {
            CaptionPlace::Bottom => h - edge,
            CaptionPlace::Middle => h / 2,
            CaptionPlace::Top => edge,
        },
    };
    let (text, behind, border, outline, shadow, accent) = match look.style {
        CaptionStyle::Plate | CaptionStyle::None => ("#2B2D2F", "#FBFAF6", 3, 16, 0, "#2E4A96"),
        CaptionStyle::Dark => ("#FBFAF6", "#1B1C1E", 3, 16, 0, "#8FB4FF"),
        CaptionStyle::Outline => ("#FFFFFF", "#1E1C1B", 1, 5, 0, "#8FB4FF"),
        CaptionStyle::Soft => ("#FFFFFF", "#1B1C1E", 1, 1, 4, "#8FB4FF"),
    };
    let text = colour(&look.color).or_else(|| colour(text)).unwrap_or_default();
    let accent = colour(&look.accent).or_else(|| colour(accent)).unwrap_or_default();
    let edge_color = colour(behind).unwrap_or_default();
    let mut ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, \
         Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, \
         MarginL, MarginR, MarginV, Encoding\n\
         Style: Voix,Schibsted Grotesk,{size},{text},{text},{edge_color},{edge_color},-1,0,0,0,100,100,0,0,{border},{outline},{shadow},{align},{left},{right},{edge},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    for caption in &montage.captions {
        for (start, end, line) in lines(caption, look.effect, place, &text, &accent) {
            let _ = writeln!(ass, "Dialogue: 0,{},{},Voix,,0,0,0,,{line}", time(start), time(end));
        }
    }
    ass
}

/// Point d'ancrage du texte, en pixels du script.
#[derive(Clone, Copy)]
struct Place {
    x: i32,
    y: i32,
}

/// « #RRGGBB » devient « &H00BBGGRR ».
fn colour(hex: &str) -> Option<String> {
    let digits = hex.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(format!("&H00{}{}{}", &digits[4..], &digits[2..4], &digits[..2]).to_uppercase())
}

/// Mêmes durées que `CaptionLayer` dans l'atelier.
const POP: &str = r"{\fscx70\fscy70\t(0,120,\fscx100\fscy100)}";

fn lines(caption: &Caption, effect: CaptionEffect, place: Place, text: &str, accent: &str) -> Vec<(u64, u64, String)> {
    let whole = |tags: &str| vec![(caption.start_ms, caption.end_ms, format!("{tags}{}", plain(&caption.text)))];
    let words = || caption.words();
    match effect {
        CaptionEffect::None => whole(""),
        CaptionEffect::Fade => whole(r"{\fad(180,120)}"),
        CaptionEffect::Pop => whole(POP),
        CaptionEffect::Rise => {
            let Place { x, y } = place;
            whole(&format!(r"{{\move({x},{},{x},{y},0,180)\fad(120,0)}}", y + 60))
        }
        CaptionEffect::Solo => {
            words().into_iter().map(|(from, to, word)| (from, to, format!("{POP}{}", plain(word)))).collect()
        }
        CaptionEffect::Words | CaptionEffect::Highlight => {
            let words = words();
            (0..words.len())
                .map(|now| {
                    let line: Vec<String> = words
                        .iter()
                        .enumerate()
                        .map(|(i, (.., word))| match effect {
                            // Déjà en place mais invisible : la ligne ne bouge pas.
                            CaptionEffect::Words if i == now + 1 => {
                                format!(r"{{\alpha&HFF&}}{}", plain(word))
                            }
                            CaptionEffect::Highlight if i == now => {
                                format!(r"{{\1c{accent}&}}{}{{\1c{text}&}}", plain(word))
                            }
                            _ => plain(word),
                        })
                        .collect();
                    (words[now].0, words[now].1, line.join(" "))
                })
                .collect()
        }
    }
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
    fn anime_les_mots_sans_trou_entre_eux() {
        let caption = Caption { start_ms: 1_000, end_ms: 2_000, text: "Chez toi, tout marche".into() };
        let lines = |effect| lines(&caption, effect, Place { x: 500, y: 900 }, "&H00FFFFFF", "&H00FFB48F");
        let marked = lines(CaptionEffect::Highlight);
        assert_eq!((marked[0].0, marked[3].1, marked.len()), (1_000, 2_000, 4));
        assert!(marked.windows(2).all(|w| w[0].1 == w[1].0));
        assert_eq!(marked[1].2, r"Chez {\1c&H00FFB48F&}toi,{\1c&H00FFFFFF&} tout marche");
        assert_eq!(lines(CaptionEffect::Words)[1].2, r"Chez toi, {\alpha&HFF&}tout marche");
        assert!(lines(CaptionEffect::Rise)[0].2.starts_with(r"{\move(500,960,500,900,0,180)"));
        assert_eq!(colour("#2E4A96").as_deref(), Some("&H00964A2E"));
        assert_eq!(colour("rouge"), None);
    }

    #[test]
    fn ecrit_des_temps_et_des_textes_sans_danger() {
        assert_eq!(time(3_723_456), "1:02:03.46");
        assert_eq!(plain("{\\b1}Une ligne\nqui suit\u{a0}!"), "(/b1)Une ligne qui suit\u{a0}!");
    }
}
