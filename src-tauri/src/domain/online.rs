//! Recherche de sons, d'images et de vidéos gratuits sur Internet.
use serde::{Deserialize, Serialize};

use super::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Medium {
    Sound,
    Music,
    Image,
    Video,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub medium: Medium,
    pub text: String,
    pub page: u32,
    /// Accepte aussi ce qui demande de citer l'auteur.
    pub credited: bool,
}

impl Query {
    pub fn check(&self) -> Result<()> {
        let length = self.text.trim().chars().count();
        if !(2..=100).contains(&length) {
            return Err(Error::Invalid("Écris entre 2 et 100 caractères".into()));
        }
        if !(1..=20).contains(&self.page) {
            return Err(Error::Invalid("Précise ta recherche pour voir d’autres résultats".into()));
        }
        Ok(())
    }

    /// Ces bibliothèques sont surtout en anglais : les mots courants sont traduits.
    pub fn english(&self) -> String {
        let text = self.text.trim().to_lowercase().replace('’', "'");
        if let Some((_, english)) = WORDS.iter().find(|(french, _)| *french == text) {
            return (*english).to_owned();
        }
        let translate = |word: &str| {
            let single = word.strip_suffix('s').unwrap_or(word);
            WORDS.iter().find(|(f, _)| *f == word || *f == single).map_or(word.to_owned(), |(_, e)| (*e).to_owned())
        };
        let kept = text
            .split_whitespace()
            .filter(|w| !["de", "du", "des", "la", "le", "les", "un", "une", "d'un", "au"].contains(w));
        let words: Vec<_> = kept.map(translate).collect();
        if words.is_empty() { text } else { words.join(" ") }
    }
}

const WORDS: &[(&str, &str)] = &[
    ("clavier", "keyboard typing"),
    ("frappe", "typing"),
    ("souris", "mouse"),
    ("clic", "click"),
    ("glissement", "whoosh"),
    ("souffle", "whoosh"),
    ("passage", "whoosh"),
    ("montée", "riser"),
    ("explosion", "explosion"),
    ("impact", "impact"),
    ("coup", "hit"),
    ("porte", "door"),
    ("pluie", "rain"),
    ("vent", "wind"),
    ("orage", "thunder"),
    ("tonnerre", "thunder"),
    ("eau", "water"),
    ("mer", "sea waves"),
    ("vague", "waves"),
    ("goutte", "water drop"),
    ("feu", "fire"),
    ("oiseau", "birds"),
    ("chien", "dog"),
    ("chat", "cat"),
    ("foule", "crowd"),
    ("rire", "laugh"),
    ("applaudissement", "applause"),
    ("cloche", "bell"),
    ("sonnette", "doorbell"),
    ("alarme", "alarm"),
    ("téléphone", "phone"),
    ("horloge", "clock"),
    ("montre", "watch"),
    ("tic-tac", "ticking clock"),
    ("cœur", "heartbeat"),
    ("coeur", "heartbeat"),
    ("voiture", "car"),
    ("moto", "motorcycle"),
    ("train", "train"),
    ("avion", "airplane"),
    ("rue", "street"),
    ("ville", "city"),
    ("bureau", "office"),
    ("ordinateur", "computer"),
    ("serveur", "server"),
    ("code", "code"),
    ("argent", "money"),
    ("pièce", "coin"),
    ("caisse", "cash register"),
    ("papier", "paper"),
    ("page", "page turn"),
    ("livre", "book"),
    ("stylo", "pen"),
    ("crayon", "pencil"),
    ("marqueur", "marker"),
    ("photo", "camera shutter"),
    ("appareil photo", "camera shutter"),
    ("réussite", "success"),
    ("succès", "success"),
    ("erreur", "error"),
    ("victoire", "win"),
    ("notification", "notification"),
    ("suspense", "suspense"),
    ("peur", "horror"),
    ("magie", "magic"),
    ("robot", "robot"),
    ("pas", "footsteps"),
    ("cuisine", "kitchen"),
    ("nature", "nature"),
    ("forêt", "forest"),
    ("nuit", "night"),
    ("école", "school"),
    ("étudiant", "student"),
    ("réseau", "network"),
    ("données", "data"),
    ("sécurité", "security"),
    ("cadenas", "lock"),
    ("fusée", "rocket"),
    ("piano", "piano"),
    ("guitare", "guitar"),
    ("tambour", "drum"),
    ("musique", "music"),
    ("calme", "calm"),
    ("joyeux", "happy"),
    ("triste", "sad"),
    ("rapide", "fast"),
    ("lent", "slow"),
    ("doux", "soft"),
    ("écran", "screen"),
    ("sablier", "hourglass"),
    ("machine à écrire", "typewriter"),
    ("ampoule", "light bulb"),
    ("idée", "idea"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Lettres, chiffres et tirets seulement.
    pub id: String,
    pub medium: Medium,
    pub title: String,
    pub author: String,
    /// « CC0 », « CC BY 4.0 », « Pixabay ».
    pub license: String,
    /// Phrase à recopier sous la vidéo. Vide : rien à citer.
    pub credit: String,
    /// Page d'origine, pour vérifier.
    pub page: String,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub tags: Vec<String>,
    pub url: String,
    /// Version légère à montrer avant de choisir. Vide : le fichier lui-même.
    pub preview: String,
    pub thumbnail: String,
    pub extension: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub found: Vec<Found>,
    pub more: bool,
    /// Recherches encore permises aujourd'hui, si la bibliothèque le dit.
    pub left: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduit_les_mots_courants() {
        let ask = |text: &str| Query { medium: Medium::Sound, text: text.into(), page: 1, credited: false };
        for (french, english) in [
            ("clavier", "keyboard typing"),
            ("Bruits de porte", "bruits door"),
            ("machine à écrire", "typewriter"),
            ("goutte d’eau", "water drop d'eau"),
            ("whoosh", "whoosh"),
        ] {
            assert_eq!(ask(french).english(), english);
        }
        assert!(ask(" a ").check().is_err() && ask("ab").check().is_ok());
    }
}
