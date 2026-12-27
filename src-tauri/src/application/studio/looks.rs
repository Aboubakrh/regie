//! Transitions entre les plans, natives ou importées.
use std::{collections::HashMap, path::Path};

use serde_json::{Value, json};

use super::{Notice, Studio};
use crate::domain::{
    entity::{Aspect, Asset, Category, Kind, Origin, Scene},
    error::{Error, Result},
    media::category_of,
    montage::{Crossing, Look, Template},
    transition::Transition,
};

impl Studio {
    /// Ajoute un modèle de transition, disponible pour toutes les vidéos.
    pub fn import_transition(&self, path: &Path) -> Result<Value> {
        let name = path.file_name().ok_or(Error::NotFound)?.to_string_lossy().into_owned();
        let category = category_of(&name);
        if !matches!(category, Category::Video | Category::Image) {
            return Err(Error::Invalid(format!(
                "« {name} » n’est ni une vidéo ni une image. Les modèles CapCut, Premiere ou After Effects ne s’ouvrent que dans leur logiciel."
            )));
        }
        let blend = self.tools.inspect(path, category == Category::Image)?;
        let made = self.import_file(None, path, &name, Origin::Import, Some(blend))?;
        (self.notify)(Notice::Records);
        (self.notify)(Notice::Media);
        Ok(made)
    }

    fn template(&self, asset: &Asset) -> Result<Template> {
        let path = self.vault.path(&asset.hash).ok_or_else(|| {
            Error::Invalid(format!("Le modèle « {} » n’est pas encore arrivé sur ce PC", asset.title))
        })?;
        let blend = asset.blend.ok_or(Error::NotFound)?;
        let duration_ms = if asset.category == Category::Image { 0 } else { asset.duration_ms.max(40) };
        Ok(Template { path, blend, duration_ms })
    }

    /// Prépare les images d'un modèle et renvoie leur nom auprès du lecteur.
    pub fn transition_strip(&self, asset_id: &str, aspect: Aspect) -> Result<String> {
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(super::failed)?;
        let template = self.template(&asset)?;
        let word = |v: Value| v.as_str().unwrap_or_default().to_owned();
        let key = format!("{}-{}", word(json!(template.blend)), word(json!(aspect)));
        let target = self.vault.strip(&asset.hash, &key);
        if !target.exists() {
            self.tools.strip(&template, aspect, &target)?;
        }
        Ok(format!("{}.{key}", asset.hash))
    }

    /// Prépare les images d'un GIF et renvoie leur nom auprès du lecteur.
    pub fn animation_frames(&self, asset_id: &str) -> Result<String> {
        const KEY: &str = "images";
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(super::failed)?;
        let source = self.vault.path(&asset.hash).filter(|_| asset.is_animated()).ok_or(Error::NotFound)?;
        let target = self.vault.strip(&asset.hash, KEY);
        if !target.exists() {
            self.tools.frames(&source, asset.duration_ms, &target)?;
        }
        Ok(format!("{}.{KEY}", asset.hash))
    }

    pub(super) fn crossing(&self, scene: &Scene, assets: &HashMap<String, Asset>) -> Result<Option<Crossing>> {
        let look = match scene.transition {
            Transition::None => return Ok(None),
            Transition::Custom => {
                // Un modèle supprimé laisse une coupe franche.
                let model = scene.transition_asset.as_ref().and_then(|id| assets.get(id)).filter(|a| a.blend.is_some());
                let Some(asset) = model else { return Ok(None) };
                Look::Template(self.template(asset)?)
            }
            native => Look::Native(native),
        };
        Ok(Some(Crossing { look, duration_ms: scene.transition_ms.clamp(100, 5_000) }))
    }
}
