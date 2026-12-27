//! Ce qu'un nom de fichier dit de son rôle dans la vidéo.
use super::entity::Category;

pub fn category_of(name: &str) -> Category {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => Category::Video,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => Category::Image,
        "mp3" | "wav" | "m4a" | "aac" | "ogg" | "opus" | "flac" => Category::Audio,
        _ => Category::File,
    }
}

/// « plan-03.mp4 », « Scène 3.mov » ou « 03_intro.mp4 » désignent le plan 3.
pub fn scene_number(name: &str) -> Option<usize> {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).to_lowercase();
    let after = ["plan", "scene", "scène", "shot"]
        .iter()
        .find_map(|word| stem.split_once(word).map(|(_, rest)| rest.trim_start_matches([' ', '-', '_'])));
    let text = after.unwrap_or(&stem);
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    // Au-delà de trois chiffres, c'est une date ou un numéro d'appareil photo.
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
}

pub fn is_voice(name: &str) -> bool {
    let name = name.to_lowercase();
    ["voix", "voice", "narration", "elevenlabs"].iter().any(|w| name.contains(w))
}

/// Fichiers en cours de téléchargement ou d'écriture par un autre logiciel.
pub fn is_temporary(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || lower.starts_with('~')
        || [".part", ".tmp", ".crdownload", ".download"].iter().any(|e| lower.ends_with(e))
}

/// Nom de dossier valable sous Windows comme sous Linux.
pub fn folder_name(title: &str) -> String {
    let clean: String =
        title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let short: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let short = short.trim_matches([' ', '.']).to_owned();
    if short.is_empty() { "Sans titre".into() } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_le_numero_du_plan() {
        for (name, expected) in [
            ("plan-03.mp4", Some(3)),
            ("Scène 12 finale.mov", Some(12)),
            ("04_intro.mp4", Some(4)),
            ("20261227_1200.mp4", None),
            ("intro.mp4", None),
        ] {
            assert_eq!(scene_number(name), expected, "{name}");
        }
    }

    #[test]
    fn nettoie_les_noms_de_dossier() {
        assert_eq!(folder_name("Git : annuler ? oui."), "Git annuler oui");
        assert_eq!(folder_name("???"), "Sans titre");
    }
}
