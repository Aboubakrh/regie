//! Cadrage automatique d'un plan : suivre l'action à l'écran, ou suivre un visage.
use super::{Studio, failed, speed_of};
use crate::{
    application::{
        jobs::{Job, JobKind},
        ports::Preview,
    },
    domain::{
        attention::{follow_action, follow_face},
        entity::{Asset, Category, Fit, Kind, Scene},
        error::{Error, Result},
        format::sides,
        picture::{Framing, window},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    Action,
    Face,
}

impl Studio {
    /// Points de cadrage proposés pour ce plan. Rien n'est enregistré.
    pub fn follow(&self, scene_id: &str, subject: Subject) -> Result<Vec<Framing>> {
        let scene: Scene = serde_json::from_value(self.find_value(Kind::Scene, scene_id)?).map_err(failed)?;
        let asset_id =
            scene.asset_id.as_ref().ok_or_else(|| Error::Invalid("Ce plan n’a pas encore de vidéo".into()))?;
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(failed)?;
        if asset.category != Category::Video || asset.width == 0 || asset.height == 0 {
            return Err(Error::Invalid("Ce plan n’est pas une vidéo".into()));
        }
        // La version légère suffit, et se lit bien plus vite.
        let light = self.vault.preview(&asset.hash, Preview::Proxy);
        let source = if light.exists() { light } else { self.vault.path(&asset.hash).ok_or(Error::NotFound)? };
        let content = self.content(&scene.content_id)?;
        let (w, h) = sides(content.aspect);
        let size = (f64::from(asset.width), f64::from(asset.height));
        let view = window(&Framing::default(), scene.fit != Fit::Cover, size, (w * scene.area.w, h * scene.area.h));
        let shown = ((view.w / size.0).min(1.0), (view.h / size.1).min(1.0));
        let speed = speed_of(scene.speed);
        let length = (scene.duration_ms as f64 * speed) as u64;
        let (pixels, from) = ((asset.width, asset.height), scene.in_ms);

        let job = format!("regard-{scene_id}");
        self.jobs.put(Job {
            id: job.clone(),
            kind: JobKind::Watch,
            content_id: Some(scene.content_id.clone()),
            label: asset.title,
            progress: Some(0.0),
            bytes: None,
        });
        let progress = |p: f64| self.jobs.progress(&job, p);
        let found = match subject {
            Subject::Action => self.tools.changes(&source, pixels, from, length, &progress).and_then(|changes| {
                let points = follow_action(&changes, shown, length);
                if points.is_empty() {
                    return Err(Error::Invalid(
                        "Rien de précis à suivre ici : l’image bouge partout, ou ne bouge pas".into(),
                    ));
                }
                Ok(points)
            }),
            Subject::Face => self.tools.faces(&source, pixels, from, length, &progress).and_then(|faces| {
                let zoom = scene.framing.first().map_or(1.0, |f| f.zoom);
                follow_face(&faces, (shown.0 / zoom, shown.1 / zoom), zoom)
                    .ok_or_else(|| Error::Invalid("Aucun visage bien visible dans ce plan".into()))
            }),
        };
        self.jobs.finish(&job);
        // Les points comptent dans le temps du montage.
        Ok(found?.into_iter().map(|p| Framing { at_ms: (p.at_ms as f64 / speed).round() as u64, ..p }).collect())
    }
}
