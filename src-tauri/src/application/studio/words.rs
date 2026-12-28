//! Ce que la transcription lit et écrit dans l'atelier.
use std::collections::HashMap;

use serde_json::json;

use super::{Notice, Studio, failed, patch, speed_of};
use crate::domain::{
    entity::{Asset, CaptionStyle, Kind, Track},
    error::{Error, Result},
    transcript::{Caption, Word, check_captions},
};

impl Studio {
    /// Fichier dans lequel on peut entendre quelqu'un.
    pub(crate) fn heard(&self, asset_id: &str) -> Result<Asset> {
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(failed)?;
        if !asset.has_audio {
            return Err(Error::Invalid("Ce fichier n’a pas de son".into()));
        }
        Ok(asset)
    }

    pub(crate) fn samples(&self, hash: &str, rate: usize) -> Result<Vec<f32>> {
        self.tools.samples(&self.vault.path(hash).ok_or(Error::NotFound)?, rate)
    }

    pub(crate) fn script(&self, content_id: &str) -> Result<String> {
        Ok(self.content(content_id)?.script)
    }

    /// Renvoie le script tel qu'il était avant.
    pub(crate) fn extend_script(&self, content_id: &str, text: &str) -> Result<String> {
        let former = self.script(content_id)?;
        let script =
            if former.trim().is_empty() { text.to_owned() } else { format!("{}\n\n{text}", former.trim_end()) };
        self.workspace.save(Kind::Content, Some(content_id.to_owned()), patch(json!({"script": script})))?;
        (self.notify)(Notice::Records);
        Ok(former)
    }

    /// Sous-titres placés dans le temps du montage : ils suivent les coupes et les déplacements.
    pub(super) fn captions(&self, content_id: &str, assets: &HashMap<String, Asset>) -> Result<Vec<Caption>> {
        let mut heard: Vec<(String, u64, u64, u64, f64)> = Vec::new();
        let content = self.content(content_id)?;
        for (_, cue) in self.cues(content_id)? {
            if cue.track == Track::Voice && cue.volume * content.lane_volume(cue.track, cue.lane) > 0.0 {
                heard.push((cue.asset_id, cue.start_ms, cue.in_ms, cue.duration_ms, 1.0));
            }
        }
        let mut start = 0;
        for (_, scene) in self.scenes(content_id)? {
            let length = scene.duration_ms.max(100);
            if let Some(asset_id) = scene.asset_id.filter(|_| scene.volume > 0.0) {
                let speed = speed_of(scene.speed);
                heard.push((asset_id, start, scene.in_ms, (length as f64 * speed) as u64, speed));
            }
            start += length;
        }
        let mut placed: Vec<Caption> = heard
            .iter()
            .filter_map(|(asset_id, start, from, length, speed)| {
                Some((assets.get(asset_id)?, start, from, from + length, *speed))
            })
            .flat_map(|(asset, start, from, end, speed)| {
                let placed = move |at: u64| ((at - from) as f64 / speed).round() as u64 + start;
                asset.captions.iter().filter(move |c| c.end_ms > *from && c.start_ms < end).map(move |c| Caption {
                    start_ms: placed(c.start_ms.max(*from)),
                    end_ms: placed(c.end_ms.min(end)),
                    text: c.between(*from, end, &asset.words),
                })
            })
            .filter(|c| !c.text.trim().is_empty())
            .collect();
        placed.sort_by_key(|c| c.start_ms);
        // Deux voix qui se chevauchent : une seule ligne à la fois, comme dans l'aperçu.
        let mut end = 0;
        placed.retain_mut(|c| {
            c.start_ms = c.start_ms.max(end);
            let shown = c.start_ms < c.end_ms;
            end = end.max(c.end_ms);
            shown
        });
        Ok(placed)
    }

    pub(crate) fn set_words(&self, asset_id: &str, words: &[Word]) -> Result<()> {
        self.workspace.save(Kind::Asset, Some(asset_id.to_owned()), patch(json!({"words": words})))?;
        (self.notify)(Notice::Records);
        Ok(())
    }

    pub(crate) fn set_captions(&self, content_id: &str, asset_id: &str, captions: &[Caption]) -> Result<()> {
        check_captions(captions)?;
        self.workspace.save(Kind::Asset, Some(asset_id.to_owned()), patch(json!({"captions": captions})))?;
        // Les premiers sous-titres s'affichent tout de suite.
        if self.content(content_id)?.caption_style == CaptionStyle::None {
            let shown = json!({"captionStyle": CaptionStyle::Plate});
            self.workspace.save(Kind::Content, Some(content_id.to_owned()), patch(shown))?;
        }
        (self.notify)(Notice::Records);
        Ok(())
    }
}
