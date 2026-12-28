//! Garder l'habillage d'une vidéo, et le reprendre pour une autre.
use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{Notice, Studio, failed, patch};
use crate::domain::{
    entity::{Asset, Cue, Kind, Layer, Scene, SceneState, Track},
    error::{Error, Result},
    storyboard::split_script,
    template::{Middle, SETTINGS, Template, TemplateScene},
};

/// Dossier de la bibliothèque où vont les fichiers des modèles.
const SHELF: &str = "Modèles";

/// Tout ce que l'application du modèle a changé, pour pouvoir l'annuler.
#[derive(Debug, Default, Serialize)]
pub struct Applied {
    pub created: Vec<(Kind, String)>,
    pub changed: Vec<Change>,
    /// Fichiers du modèle introuvables.
    pub missing: usize,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub kind: Kind,
    pub id: String,
    pub before: Map<String, Value>,
    pub after: Map<String, Value>,
}

impl Studio {
    /// `kept` : plans repris avec leur image. Les autres deviennent des emplacements à remplir.
    pub fn save_template(&self, content_id: &str, title: &str, kept: &[String]) -> Result<Value> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("Donne un nom au modèle".into()));
        }
        let scenes = self.scenes(content_id)?;
        if scenes.is_empty() {
            return Err(Error::Invalid("Cette vidéo n’a pas encore de plans".into()));
        }
        let content = self.find_value(Kind::Content, content_id)?;
        let settings = SETTINGS.iter().map(|key| ((*key).to_owned(), content[*key].clone())).collect();

        let mut shelf = HashMap::new();
        let mut time = 0;
        let mut spans = Vec::new();
        let mut saved = Vec::new();
        for (id, mut scene) in scenes {
            let kept = kept.contains(&id);
            let length = scene.duration_ms.max(100);
            spans.push((kept, time, time + length));
            time += length;
            scene.asset_id = match scene.asset_id.filter(|_| kept) {
                Some(asset) => Some(self.shelve(&asset, &mut shelf)?),
                None => None,
            };
            if !kept {
                (scene.in_ms, scene.speed, scene.state) = (0, 1.0, SceneState::Todo);
                scene.framing.clear();
                scene.narration.clear();
                scene.backdrop.clear();
            }
            (scene.content_id, scene.created_at) = (String::new(), None);
            saved.push(TemplateScene { kept, scene });
        }
        let mut layers = Vec::new();
        for (_, mut layer) in self.all::<Layer>(Kind::Layer)? {
            if layer.content_id != content_id {
                continue;
            }
            if !layer.asset_id.is_empty() {
                layer.asset_id = self.shelve(&layer.asset_id, &mut shelf)?;
            }
            (layer.content_id, layer.created_at) = (String::new(), None);
            layers.push(layer);
        }
        let mut cues = Vec::new();
        for (_, mut cue) in self.cues(content_id)? {
            // La voix change à chaque vidéo, sauf celle d'un début ou d'une fin que l'on garde.
            let end = cue.start_ms + cue.duration_ms;
            let inside = spans.iter().any(|(kept, from, to)| *kept && cue.start_ms + 50 >= *from && end <= to + 50);
            if cue.track == Track::Voice && !inside {
                continue;
            }
            cue.asset_id = self.shelve(&cue.asset_id, &mut shelf)?;
            (cue.content_id, cue.created_at) = (String::new(), None);
            cues.push(cue);
        }
        let template = Template { title: title.to_owned(), settings, scenes: saved, layers, cues, created_at: None };
        let mut values = patch(serde_json::to_value(template).map_err(failed)?);
        values.remove("createdAt");
        let made = self.workspace.save(Kind::Template, None, values)?;
        (self.notify)(Notice::Records);
        Ok(made)
    }

    /// Le modèle survit à sa vidéo d'origine : ses fichiers vont dans la bibliothèque commune.
    fn shelve(&self, asset_id: &str, shelf: &mut HashMap<String, String>) -> Result<String> {
        if let Some(known) = shelf.get(asset_id) {
            return Ok(known.clone());
        }
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(failed)?;
        let id = if asset.content_id.is_none() {
            asset_id.to_owned()
        } else {
            let known = self.live_assets()?.into_iter().any(|(_, a)| a.content_id.is_none() && a.hash == asset.hash);
            let copy = self.copy_asset(asset_id, None)?;
            let id = copy["id"].as_str().ok_or(Error::NotFound)?.to_owned();
            if !known {
                self.workspace.save(Kind::Asset, Some(id.clone()), patch(json!({"folder": SHELF})))?;
            }
            id
        };
        shelf.insert(asset_id.to_owned(), id.clone());
        Ok(id)
    }

    /// Habille cette vidéo. Les plans déjà montés restent au milieu ; sinon, le script peut y être découpé.
    pub fn apply_template(&self, content_id: &str, template_id: &str, with_script: bool) -> Result<Applied> {
        let mut applied = Applied::default();
        let done = self.dress(content_id, template_id, with_script, &mut applied);
        if done.is_err() {
            // Rien à moitié : ce qui a été fait est défait.
            for (kind, id) in &applied.created {
                let _ = self.workspace.remove(*kind, id);
            }
            for change in &applied.changed {
                let _ = self.workspace.save(change.kind, Some(change.id.clone()), change.before.clone());
            }
        }
        (self.notify)(Notice::Records);
        done.map(|()| applied)
    }

    fn dress(&self, content_id: &str, template_id: &str, with_script: bool, applied: &mut Applied) -> Result<()> {
        let template: Template =
            serde_json::from_value(self.find_value(Kind::Template, template_id)?).map_err(failed)?;
        let content = self.content(content_id)?;
        let present = self.scenes(content_id)?;
        let present_layers: Vec<_> =
            self.all::<Layer>(Kind::Layer)?.into_iter().filter(|(_, l)| l.content_id == content_id).collect();
        let present_cues = self.cues(content_id)?;
        let middle = if !present.is_empty() {
            Middle::Present(present.iter().map(|(_, s)| s.duration_ms.max(100)).sum())
        } else if with_script {
            let beats = split_script(&content.script, self.preferences.get().words_per_minute);
            Middle::Script(beats.into_iter().map(|b| (b.narration, b.duration_ms)).collect())
        } else {
            Middle::Slots
        };
        let made = template.dress(middle);

        // Les réglages d'abord. Des hashtags déjà écrits restent.
        let former = self.find_value(Kind::Content, content_id)?;
        let mut settings = template.settings.clone();
        settings.retain(|key, value| SETTINGS.contains(&key.as_str()) && !value.is_null() || key == "loudness");
        if !content.hashtags.trim().is_empty() {
            settings.remove("hashtags");
        }
        self.change(applied, Kind::Content, content_id, &former, settings)?;

        // Ce qui était déjà là laisse la place au début du modèle.
        if made.shift_ms > 0 && !present.is_empty() {
            for (id, start) in present_layers.iter().map(|(id, l)| (id, l.start_ms)) {
                let later = patch(json!({"startMs": start + made.shift_ms}));
                self.change(applied, Kind::Layer, id, &json!({"startMs": start}), later)?;
            }
            for (id, start) in present_cues.iter().map(|(id, c)| (id, c.start_ms)) {
                let later = patch(json!({"startMs": start + made.shift_ms}));
                self.change(applied, Kind::Cue, id, &json!({"startMs": start}), later)?;
            }
        }

        let first = present.first().map_or(1.0, |(_, s)| s.position) - made.before.len() as f64;
        let after = present.last().map_or(first + made.before.len() as f64, |(_, s)| s.position + 1.0);
        let mut assets = HashMap::new();
        let numbered = made.before.into_iter().enumerate().map(|(i, s)| (first + i as f64, s));
        let ending = made.after.into_iter().enumerate().map(|(i, s)| (after + i as f64, s));
        for (position, scene) in numbered.chain(ending).collect::<Vec<_>>() {
            let asset_id = match &scene.asset_id {
                Some(id) => self.borrow(content_id, id, &mut assets, applied)?,
                None => None,
            };
            let state =
                if asset_id.is_some() || !scene.backdrop.is_empty() { SceneState::Done } else { SceneState::Todo };
            self.create(
                applied,
                Kind::Scene,
                &Scene { content_id: content_id.to_owned(), position, asset_id, state, ..scene },
            )?;
        }
        let above = present_layers.iter().map(|(_, l)| l.lane + 1).max().unwrap_or(0);
        for layer in made.layers {
            let mut asset_id = String::new();
            if !layer.asset_id.is_empty() {
                let Some(id) = self.borrow(content_id, &layer.asset_id, &mut assets, applied)? else { continue };
                asset_id = id;
            }
            let lane = layer.lane + above;
            self.create(applied, Kind::Layer, &Layer { content_id: content_id.to_owned(), asset_id, lane, ..layer })?;
        }
        // Deux musiques ensemble ne s'écoutent pas : celle de la vidéo reste.
        let has_music = present_cues.iter().any(|(_, c)| c.track == Track::Music);
        for cue in made.cues {
            if has_music && cue.track == Track::Music {
                continue;
            }
            let Some(asset_id) = self.borrow(content_id, &cue.asset_id, &mut assets, applied)? else { continue };
            let length: Asset = serde_json::from_value(self.find_value(Kind::Asset, &asset_id)?).map_err(failed)?;
            let repeat =
                cue.repeat || (cue.track == Track::Music && cue.in_ms + cue.duration_ms > length.duration_ms + 50);
            self.create(applied, Kind::Cue, &Cue { content_id: content_id.to_owned(), asset_id, repeat, ..cue })?;
        }
        Ok(())
    }

    fn change(
        &self,
        applied: &mut Applied,
        kind: Kind,
        id: &str,
        former: &Value,
        after: Map<String, Value>,
    ) -> Result<()> {
        let before = after.keys().map(|key| (key.clone(), former[key].clone())).collect();
        self.workspace.save(kind, Some(id.to_owned()), after.clone())?;
        applied.changed.push(Change { kind, id: id.to_owned(), before, after });
        Ok(())
    }

    fn create(&self, applied: &mut Applied, kind: Kind, record: &impl Serialize) -> Result<()> {
        let mut values = patch(serde_json::to_value(record).map_err(failed)?);
        values.remove("createdAt");
        let made = self.workspace.save(kind, None, values)?;
        applied.created.push((kind, made["id"].as_str().ok_or(Error::NotFound)?.to_owned()));
        Ok(())
    }

    /// Copie un fichier de la bibliothèque dans la vidéo. `None` s'il a été supprimé.
    fn borrow(
        &self,
        content_id: &str,
        asset_id: &str,
        known: &mut HashMap<String, Option<String>>,
        applied: &mut Applied,
    ) -> Result<Option<String>> {
        if let Some(id) = known.get(asset_id) {
            return Ok(id.clone());
        }
        let id = match self.copy_asset(asset_id, Some(content_id)) {
            Ok(copy) => copy["id"].as_str().map(str::to_owned),
            Err(Error::NotFound) => {
                applied.missing += 1;
                None
            }
            Err(e) => return Err(e),
        };
        known.insert(asset_id.to_owned(), id.clone());
        Ok(id)
    }
}
