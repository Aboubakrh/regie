//! Couleurs, effets et calques de l'atelier.
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::{Notice, Studio, failed};
use crate::domain::{
    entity::{Asset, Category, Kind, Layer, Origin},
    error::{Error, Result},
    grade::{Grade, Table},
    montage::{Finish, Overlay, Sound},
    picture::{Area, Doses, Effect, Key, Shape},
};

const CUBE: &str = ".cube";

pub fn is_table(name: &str) -> bool {
    name.to_lowercase().ends_with(CUBE)
}

impl Studio {
    /// Ajoute une table de couleurs, disponible pour toutes les vidéos.
    pub fn import_table(&self, path: &Path) -> Result<Value> {
        let name = path.file_name().ok_or(Error::NotFound)?.to_string_lossy().into_owned();
        if !is_table(&name) {
            return Err(Error::Invalid(format!("« {name} » n’est pas un fichier .cube")));
        }
        Table::parse(&String::from_utf8_lossy(&fs::read(path).map_err(failed)?))?;
        let made = self.import_file(None, path, &name, Origin::Import, None)?;
        (self.notify)(Notice::Records);
        (self.notify)(Notice::Media);
        Ok(made)
    }

    /// Table finale d'un réglage, ou `None` s'il ne change rien.
    pub fn table(&self, grade: &Grade) -> Result<Option<Table>> {
        let assets = self.all::<Asset>(Kind::Asset)?.into_iter().collect();
        self.table_of(grade, &assets)
    }

    fn table_of(&self, grade: &Grade, assets: &HashMap<String, Asset>) -> Result<Option<Table>> {
        if grade.is_neutral() {
            return Ok(None);
        }
        grade.check()?;
        // Une table supprimée laisse les autres réglages.
        let last = match grade.lut.as_ref().and_then(|id| assets.get(id)) {
            Some(asset) => {
                let path = self.vault.path(&asset.hash).ok_or_else(|| {
                    Error::Invalid(format!("La table « {} » n’est pas encore arrivée sur ce PC", asset.title))
                })?;
                Some(Table::parse(&String::from_utf8_lossy(&fs::read(path).map_err(failed)?))?)
            }
            None => None,
        };
        Ok(Some(grade.table(last.as_ref())))
    }

    pub(super) fn finish(&self, grade: &Grade, effects: &[Effect], assets: &HashMap<String, Asset>) -> Result<Finish> {
        Ok(Finish { table: self.table_of(grade, assets)?, doses: Doses::of(effects) })
    }

    /// Calques du dessous vers le dessus. Leur son rejoint la piste des plans.
    pub(super) fn layers(
        &self,
        content_id: &str,
        assets: &HashMap<String, Asset>,
        sounds: &mut Vec<Sound>,
        with_picture: bool,
        local: impl Fn(&Asset) -> Result<PathBuf>,
    ) -> Result<Vec<Overlay>> {
        let mut layers = self.all::<Layer>(Kind::Layer)?;
        layers.retain(|(_, l)| l.content_id == content_id && l.duration_ms > 0);
        layers.sort_by(|a, b| (a.1.lane, a.1.start_ms, &a.0).cmp(&(b.1.lane, b.1.start_ms, &b.0)));
        let mut placed = Vec::new();
        for (_, layer) in &layers {
            let place = Overlay {
                card: layer.card.clone(),
                path: PathBuf::new(),
                still: true,
                size: (0, 0),
                start_ms: layer.start_ms,
                in_ms: layer.in_ms,
                duration_ms: layer.duration_ms,
                repeat: layer.repeat,
                place: Area { x: layer.x, y: layer.y, w: layer.w.clamp(0.02, 4.0), h: layer.h.clamp(0.02, 4.0) },
                rotation: layer.rotation,
                opacity: f64::from(layer.opacity.min(100)) / 100.0,
                mode: layer.mode,
                shape: Shape::Rect,
                key: Key::None,
                entrance: layer.entrance,
                exit: layer.exit,
                idle: layer.idle,
                motion_ms: layer.motion_ms.min(5_000),
                finish: Finish::default(),
            };
            if layer.card.is_some() {
                if with_picture {
                    placed.push(place);
                }
                continue;
            }
            let Some(asset) = assets.get(&layer.asset_id) else { continue };
            let still = asset.category == Category::Image;
            if !still && asset.category != Category::Video {
                continue;
            }
            let path = local(asset)?;
            if layer.volume > 0.0 && asset.has_audio {
                let from = if layer.repeat { 0 } else { layer.in_ms };
                let round = asset.duration_ms.saturating_sub(from).max(100);
                let length = if layer.repeat { round } else { layer.duration_ms };
                for start in (0..layer.duration_ms).step_by(length as usize) {
                    sounds.push(Sound {
                        bus: 0,
                        path: path.clone(),
                        start_ms: layer.start_ms + start,
                        in_ms: from,
                        duration_ms: length.min(layer.duration_ms - start),
                        volume: layer.volume,
                        envelope: Vec::new(),
                        extends: false,
                    });
                }
            }
            if !with_picture {
                continue;
            }
            placed.push(Overlay {
                path,
                still: still && !asset.is_animated(),
                size: (asset.width, asset.height),
                shape: layer.shape,
                key: layer.key,
                finish: self.finish(&layer.grade, &layer.effects, assets)?,
                ..place
            });
        }
        Ok(placed)
    }
}
