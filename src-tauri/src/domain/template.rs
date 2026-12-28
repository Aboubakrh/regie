//! Habillage d'une vidéo réussie, à reprendre pour la suivante : début, fin, textes, musique et réglages.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::entity::{Cue, Layer, Scene, Track};

/// Réglages de la vidéo repris tels quels.
pub const SETTINGS: [&str; 13] = [
    "aspect",
    "style",
    "hashtags",
    "captionStyle",
    "captionPlace",
    "captionEffect",
    "captionSize",
    "captionColor",
    "captionAccent",
    "endingMs",
    "lanes",
    "masterVolume",
    "loudness",
];

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateScene {
    /// Repris avec son image. Sinon, c'est un emplacement à remplir.
    pub kept: bool,
    pub scene: Scene,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Template {
    pub title: String,
    pub settings: Map<String, Value>,
    pub scenes: Vec<TemplateScene>,
    /// Leurs fichiers sont dans la bibliothèque commune.
    pub layers: Vec<Layer>,
    pub cues: Vec<Cue>,
    pub created_at: Option<DateTime<Utc>>,
}

/// Ce qui remplit le milieu, entre le début et la fin du modèle.
pub enum Middle {
    /// Les emplacements du modèle, à remplir.
    Slots,
    /// Un plan par phrase du script : son texte et sa durée.
    Script(Vec<(String, u64)>),
    /// Les plans déjà montés, qui durent ce temps.
    Present(u64),
}

/// Montage obtenu. Avec `Middle::Present`, les plans du milieu ne sont pas dans la liste.
#[derive(Debug, Default)]
pub struct Dressed {
    pub before: Vec<Scene>,
    pub after: Vec<Scene>,
    pub layers: Vec<Layer>,
    pub cues: Vec<Cue>,
    /// Durée du début : ce qui était déjà monté commence après.
    pub shift_ms: u64,
}

const SHORTEST: u64 = 300;

impl Template {
    /// Nombre de plans gardés au début et à la fin.
    fn ends(&self) -> (usize, usize) {
        let count = self.scenes.len();
        let first = self.scenes.iter().take_while(|s| s.kept).count();
        let last = self.scenes.iter().rev().take_while(|s| s.kept).count().min(count - first);
        (first, last)
    }

    pub fn dress(&self, middle: Middle) -> Dressed {
        let (first, last) = self.ends();
        let end = self.scenes.len() - last;
        let length = |scenes: &[TemplateScene]| scenes.iter().map(|s| s.scene.duration_ms.max(100)).sum::<u64>();
        let (head, body) = (length(&self.scenes[..first]), length(&self.scenes[first..end]));
        let whole = |scenes: &[TemplateScene]| scenes.iter().map(|s| s.scene.clone()).collect::<Vec<_>>();

        let mut before = whole(&self.scenes[..first]);
        let slots = &self.scenes[first..end];
        let written = matches!(middle, Middle::Script(_));
        let filled = match middle {
            Middle::Slots => {
                before.extend(whole(slots));
                body
            }
            Middle::Script(beats) => {
                // Chaque phrase reprend l'allure d'un plan du modèle, tour à tour.
                before.extend(beats.iter().enumerate().map(|(i, (narration, duration_ms))| {
                    let like = if slots.is_empty() { Scene::default() } else { slots[i % slots.len()].scene.clone() };
                    let kept = slots.get(i % slots.len().max(1)).is_some_and(|s| s.kept);
                    Scene {
                        title: "Plan".into(),
                        narration: narration.clone(),
                        direction: String::new(),
                        duration_ms: *duration_ms,
                        // Un fond uni sert partout, une image seulement là où elle était.
                        asset_id: None,
                        backdrop: if kept { like.backdrop.clone() } else { String::new() },
                        ..like
                    }
                }));
                beats.iter().map(|b| b.1).sum()
            }
            Middle::Present(length) => length,
        };

        let (tail, moved) = (head + body, head + filled);
        // Le début reste au début, la fin reste à la fin, et ce qui couvre tout s'étire.
        let place = |start: u64, length: u64| -> Option<(u64, u64)> {
            if last > 0 && start + 1 >= tail {
                return Some((start - tail.min(start) + moved, length));
            }
            if start + length > tail + 1 || (last == 0 && start + length + 50 >= tail && start <= head) {
                let stop = (start + length + moved).saturating_sub(tail);
                return (stop >= start + SHORTEST).then(|| (start, stop - start));
            }
            // Au milieu, seul ce qui tient encore est gardé.
            (start < head || start + length <= moved).then_some((start, length))
        };
        let layers = self
            .layers
            .iter()
            .filter_map(|l| {
                place(l.start_ms, l.duration_ms).map(|(start_ms, duration_ms)| Layer {
                    start_ms,
                    duration_ms,
                    ..l.clone()
                })
            })
            .collect();
        let cues = self
            .cues
            .iter()
            // Un bruitage du milieu suivait une image qui n'est plus là.
            .filter(|c| {
                c.track == Track::Music || c.start_ms < head || c.start_ms + 1 >= tail || !(written || filled != body)
            })
            .filter_map(|c| {
                place(c.start_ms, c.duration_ms).map(|(start_ms, duration_ms)| Cue {
                    start_ms,
                    duration_ms,
                    ..c.clone()
                })
            })
            .collect();
        Dressed { before, after: whole(&self.scenes[end..]), layers, cues, shift_ms: head }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template() -> Template {
        let scene = |kept, duration_ms, asset: &str| TemplateScene {
            kept,
            scene: Scene {
                duration_ms,
                asset_id: kept.then(|| asset.to_owned()),
                title: "Plan".into(),
                ..Scene::default()
            },
        };
        let layer = |title: &str, start_ms, duration_ms| Layer {
            title: title.into(),
            start_ms,
            duration_ms,
            ..Layer::default()
        };
        let cue = |title: &str, track, start_ms, duration_ms| Cue {
            title: title.into(),
            track,
            start_ms,
            duration_ms,
            ..Cue::default()
        };
        Template {
            scenes: vec![
                scene(true, 2_000, "intro"),
                scene(false, 5_000, ""),
                scene(false, 5_000, ""),
                scene(true, 3_000, "fin"),
            ],
            layers: vec![
                layer("titre", 200, 1_500),
                layer("logo", 0, 15_000),
                layer("milieu", 9_000, 2_000),
                layer("abonne", 12_500, 2_000),
            ],
            cues: vec![
                cue("musique", Track::Music, 0, 15_000),
                cue("clic", Track::Sfx, 6_000, 300),
                cue("boum", Track::Sfx, 12_000, 300),
            ],
            ..Template::default()
        }
    }

    #[test]
    fn la_fin_reste_a_la_fin() {
        let made = template().dress(Middle::Script(vec![("Un.".into(), 3_000), ("Deux.".into(), 2_000)]));
        assert_eq!(made.before.len(), 3);
        assert_eq!((made.before[1].narration.as_str(), made.before[1].asset_id.as_deref()), ("Un.", None));
        assert_eq!(made.after.len(), 1);
        let layers: Vec<_> = made.layers.iter().map(|l| (l.title.as_str(), l.start_ms, l.duration_ms)).collect();
        assert_eq!(layers, [("titre", 200, 1_500), ("logo", 0, 10_000), ("abonne", 7_500, 2_000)]);
        let cues: Vec<_> = made.cues.iter().map(|c| (c.title.as_str(), c.start_ms, c.duration_ms)).collect();
        assert_eq!(cues, [("musique", 0, 10_000), ("boum", 7_000, 300)]);
    }

    #[test]
    fn les_emplacements_gardent_tout() {
        let made = template().dress(Middle::Slots);
        assert_eq!((made.before.len(), made.after.len(), made.layers.len(), made.cues.len()), (3, 1, 4, 3));
        assert_eq!(made.layers[3].start_ms, 12_500);
    }

    #[test]
    fn un_montage_present_se_glisse_au_milieu() {
        let made = template().dress(Middle::Present(20_000));
        assert_eq!((made.before.len(), made.after.len(), made.shift_ms), (1, 1, 2_000));
        assert!(made.layers.iter().any(|l| l.title == "logo" && l.duration_ms == 25_000));
        assert!(made.cues.iter().all(|c| c.title != "clic"));
    }

    #[test]
    fn un_modele_sans_plan_garde_ne_casse_rien() {
        let mut bare = template();
        bare.scenes.iter_mut().for_each(|s| s.kept = false);
        let made = bare.dress(Middle::Script(vec![("Un.".into(), 4_000)]));
        assert_eq!((made.before.len(), made.after.len(), made.shift_ms), (1, 0, 0));
        assert!(made.cues.iter().any(|c| c.title == "musique" && c.duration_ms == 4_000));
        assert!(Template::default().dress(Middle::Slots).before.is_empty());
    }
}
