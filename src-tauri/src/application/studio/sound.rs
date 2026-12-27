//! Voix et musique de l'atelier : traitement, silences, place laissée à la voix.
use std::{collections::HashMap, fs, path::PathBuf};

use serde_json::{Value, json};

use super::{Notice, Studio, failed, lock, patch};
use crate::{
    application::{
        ports::{Preview, WAVE_RATE},
        wav::WavWriter,
    },
    domain::{
        console::Bus,
        entity::{Asset, Content, Cue, Kind, Origin, Track},
        error::{Error, Result},
        mix::Gain,
        montage::Sound,
        music::{Recipe, SAMPLE_RATE, compose},
        voice::{Span, Treatment, speech, without_silences},
    },
};

impl Studio {
    /// Fichier traité, fabriqué à la première demande.
    pub fn treated(&self, hash: &str, treatment: &Treatment) -> Result<PathBuf> {
        treatment.check()?;
        let source = self.vault.path(hash).ok_or(Error::NotFound)?;
        if treatment.is_neutral() {
            return Ok(source);
        }
        let target = self.vault.treated(hash, &treatment.key());
        let _guard = lock(&self.treating);
        if !target.exists() {
            self.tools.treat(&source, treatment, &target)?;
            self.vault.trim_treated(hash);
        }
        Ok(target)
    }

    pub(crate) fn speech_in(&self, hash: &str) -> Result<Vec<Span>> {
        let levels = self.vault.preview(hash, Preview::Waveform);
        if !levels.exists() {
            self.tools.waveform(&self.vault.path(hash).ok_or(Error::NotFound)?, &levels)?;
        }
        Ok(speech(&fs::read(levels).map_err(failed)?, WAVE_RATE))
    }

    /// Moments du montage où quelqu'un parle.
    pub fn voice_spans(&self, content_id: &str) -> Result<Vec<Span>> {
        let assets: HashMap<String, Asset> = self.all::<Asset>(Kind::Asset)?.into_iter().collect();
        let cues = self.cues(content_id)?;
        Ok(self.spans_of(&self.content(content_id)?, &cues, &assets))
    }

    fn spans_of(&self, content: &Content, cues: &[(String, Cue)], assets: &HashMap<String, Asset>) -> Vec<Span> {
        let mut spans = Vec::new();
        let heard = |c: &Cue| c.track == Track::Voice && c.volume > 0.0 && content.lane_volume(c.track, c.lane) > 0.0;
        for (_, cue) in cues.iter().filter(|(_, c)| heard(c)) {
            // Une voix absente de ce PC est signalée par l'assemblage, pas ici.
            let Some(heard) = assets.get(&cue.asset_id).and_then(|a| self.speech_in(&a.hash).ok()) else {
                continue;
            };
            let end = cue.in_ms + cue.duration_ms;
            spans.extend(
                heard
                    .into_iter()
                    .filter(|(a, b)| *b > cue.in_ms && *a < end)
                    .map(|(a, b)| (a.max(cue.in_ms) - cue.in_ms + cue.start_ms, b.min(end) - cue.in_ms + cue.start_ms)),
            );
        }
        spans.sort_unstable();
        spans
    }

    /// Sons du montage, prêts à mélanger.
    pub(super) fn sounds(
        &self,
        content_id: &str,
        content: &Content,
        assets: &HashMap<String, Asset>,
        buses: &mut Vec<Bus>,
        local: impl Fn(&Asset) -> Result<PathBuf>,
    ) -> Result<Vec<Sound>> {
        let cues = self.cues(content_id)?;
        let voice =
            if cues.iter().any(|(_, c)| c.duck > 0.0) { self.spans_of(content, &cues, assets) } else { Vec::new() };
        let mut sounds = Vec::new();
        let mut lanes: Vec<(Track, u32)> = Vec::new();
        for (_, cue) in &cues {
            let Some(asset) = assets.get(&cue.asset_id) else {
                continue;
            };
            let volume = cue.volume;
            let heard = volume > 0.0 && content.lane_volume(cue.track, cue.lane) > 0.0;
            if cue.duration_ms == 0 || !heard || !asset.has_audio {
                continue;
            }
            let lane = (cue.track, cue.lane);
            let rank = lanes.iter().position(|l| *l == lane).unwrap_or_else(|| {
                lanes.push(lane);
                buses.push(content.bus(cue.track, cue.lane));
                lanes.len() - 1
            });
            let mut path = local(asset)?;
            if cue.track == Track::Voice {
                path = self.treated(&asset.hash, &cue.treatment)?;
            }
            let gain = Gain {
                volume,
                start_ms: cue.start_ms,
                duration_ms: cue.duration_ms,
                fade_in_ms: cue.fade_in_ms,
                fade_out_ms: cue.fade_out_ms,
                duck: if cue.track == Track::Voice { 0.0 } else { cue.duck },
            };
            // Un son répété devient plusieurs passages posés bout à bout.
            let round = asset.duration_ms.saturating_sub(cue.in_ms).max(100);
            let length = if cue.repeat { round } else { cue.duration_ms };
            for start in (0..cue.duration_ms).step_by(length as usize) {
                let duration_ms = length.min(cue.duration_ms - start);
                let start_ms = cue.start_ms + start;
                sounds.push(Sound {
                    // La première piste est celle des plans.
                    bus: rank + 1,
                    path: path.clone(),
                    start_ms,
                    in_ms: cue.in_ms,
                    duration_ms,
                    volume,
                    envelope: if gain.is_constant() {
                        Vec::new()
                    } else {
                        gain.envelope(start_ms, duration_ms, &voice)
                    },
                    extends: cue.track == Track::Voice,
                });
            }
        }
        Ok(sounds)
    }

    /// Retire les blancs d'une voix. L'original reste dans les fichiers.
    /// Renvoie la durée gagnée.
    pub fn cut_silences(&self, cue_id: &str) -> Result<u64> {
        let cue: Cue = serde_json::from_value(self.find_value(Kind::Cue, cue_id)?).map_err(failed)?;
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, &cue.asset_id)?).map_err(failed)?;
        let kept = without_silences(&self.speech_in(&asset.hash)?, cue.in_ms, cue.in_ms + cue.duration_ms);
        let duration: u64 = kept.iter().map(|(a, b)| b - a).sum();
        let saved = cue.duration_ms.saturating_sub(duration);
        if duration == 0 || saved < 200 {
            return Err(Error::Invalid("Aucun silence à retirer".into()));
        }
        let stem = asset.title.rsplit_once('.').map_or(asset.title.as_str(), |(s, _)| s).trim_end_matches(TIGHT);
        let title = format!("{stem}{TIGHT}.wav");
        let temporary = self.vault.temporary(&format!("silences-{}.wav", asset.hash));
        let source = self.vault.path(&asset.hash).ok_or(Error::NotFound)?;
        let made = self
            .tools
            .keep(&source, &kept, &temporary)
            .and_then(|()| self.import_file(asset.content_id.as_deref(), &temporary, &title, Origin::Import, None));
        let _ = fs::remove_file(&temporary);
        let made = made?;
        let change = json!({"assetId": made["id"], "title": title, "inMs": 0, "durationMs": made["durationMs"]});
        self.workspace.save(Kind::Cue, Some(cue_id.to_owned()), patch(change))?;
        (self.notify)(Notice::Records);
        (self.notify)(Notice::Media);
        Ok(saved)
    }

    /// Premier nom libre : « Voix 3.wav », « Musique techno 2.wav ».
    pub(crate) fn free_name(&self, content_id: &str, base: &str) -> Result<String> {
        let assets = self.all::<Asset>(Kind::Asset)?;
        let used =
            |name: &String| assets.iter().any(|(_, a)| a.content_id.as_deref() == Some(content_id) && a.title == *name);
        (1..).map(|n| format!("{base} {n}.wav")).find(|n| !used(n)).ok_or(Error::NotFound)
    }

    /// Compose une musique et la range dans les fichiers de la vidéo.
    pub fn compose(&self, content_id: &str, recipe: &Recipe) -> Result<Value> {
        recipe.check()?;
        let name = self.free_name(content_id, &format!("Musique {}", recipe.genre.label()))?;
        let temporary = self.vault.temporary(&format!("musique-{}.wav", uuid::Uuid::now_v7()));
        let written = WavWriter::create(&temporary, 2, SAMPLE_RATE).and_then(|mut wav| {
            wav.write(compose(recipe).into_iter().flatten().map(|x| (x * f32::from(i16::MAX)) as i16))?;
            wav.finish()
        });
        let made = written.and_then(|()| self.import(Some(content_id), &temporary, &name));
        let _ = fs::remove_file(&temporary);
        made
    }
}

const TIGHT: &str = " sans silences";
