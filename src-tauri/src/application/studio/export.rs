//! Du montage au fichier fini.
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    thread,
};

use super::{Notice, Studio, failed, lock, render_job, speed_of};
use crate::{
    application::{
        jobs::{Job, JobKind},
        ports::OnProgress,
    },
    domain::{
        console::Loudness,
        entity::{Aspect, Asset, CaptionStyle, Category, Kind, Origin, Track},
        error::{Error, Result},
        export::Export,
        format::refit_scene,
        media::folder_name,
        montage::{CaptionLook, Clip, Finish, Montage, Source},
        transcript::srt,
    },
};

pub const RENDER_FOLDER: &str = "Montages";

impl Studio {
    pub fn montage(&self, content_id: &str, export: Export) -> Result<Montage> {
        let content = self.content(content_id)?;
        let assets: HashMap<String, Asset> = self.all::<Asset>(Kind::Asset)?.into_iter().collect();
        let local = |asset: &Asset| {
            self.vault
                .path(&asset.hash)
                .ok_or_else(|| Error::Invalid(format!("« {} » n’est pas encore arrivé sur ce PC", asset.title)))
        };
        let aspect = export.aspects.first().copied().unwrap_or(content.aspect);
        let mut scenes = self.scenes(content_id)?;
        scenes.iter_mut().for_each(|(_, s)| refit_scene(s, content.aspect, aspect));
        if scenes.is_empty() {
            return Err(Error::Invalid("Ajoute au moins un plan".into()));
        }
        let mut clips = Vec::new();
        for (_, scene) in &scenes {
            let asset = scene.asset_id.as_ref().and_then(|id| assets.get(id));
            let source = match asset {
                Some(a) if a.category == Category::Video => Source::Video(local(a)?),
                Some(a) if a.is_animated() => Source::Loop(local(a)?),
                Some(a) if a.category == Category::Image => Source::Image(local(a)?),
                None if !scene.backdrop.is_empty() => Source::Plain(scene.backdrop.clone()),
                _ => Source::Missing,
            };
            clips.push(Clip {
                source,
                size: asset.map_or((0, 0), |a| (a.width, a.height)),
                speed: speed_of(scene.speed),
                framing: scene.framing.clone(),
                area: scene.area,
                finish: if export.audio_only {
                    Finish::default()
                } else {
                    self.finish(&scene.grade, &scene.effects, &assets)?
                },
                in_ms: scene.in_ms,
                duration_ms: scene.duration_ms.max(100),
                fit: scene.fit,
                crossing: if export.audio_only { None } else { self.crossing(scene, &assets)? },
                volume: if asset.is_some_and(|a| a.has_audio) { scene.volume } else { 0.0 },
            });
        }
        let missing = clips.iter().position(|c| c.source == Source::Missing);
        if let Some(index) = missing.filter(|_| !export.draft && !export.audio_only) {
            return Err(Error::Invalid(format!("Le plan {} n’a pas d’image. Remplis-le ou retire-le.", index + 1)));
        }
        let mut buses = vec![content.bus(Track::Film, 0)];
        let mut sounds = self.sounds(content_id, &content, &assets, &mut buses, local)?;
        let layers =
            self.layers(content_id, (content.aspect, aspect), &assets, &mut sounds, !export.audio_only, local)?;
        let shown = content.caption_style != CaptionStyle::None || export.subtitles;
        let captions = if shown { self.captions(content_id, &assets)? } else { Vec::new() };
        if export.subtitles && captions.is_empty() {
            return Err(Error::Invalid("Crée d’abord des sous-titres, ou décoche le fichier SRT".into()));
        }
        Ok(Montage {
            aspect,
            export,
            clips,
            layers,
            sounds,
            buses,
            master_volume: content.master_volume,
            loudness: content.loudness.map(|l| l.clamp(-30.0, -9.0)),
            captions,
            look: CaptionLook {
                style: content.caption_style,
                place: content.caption_place,
                effect: content.caption_effect,
                size: content.caption_size,
                color: content.caption_color,
                accent: content.caption_accent,
            },
            ending_ms: content.ending_ms,
        })
    }

    /// Volume perçu de la vidéo telle qu'elle est maintenant.
    pub fn loudness(&self, content_id: &str) -> Result<Loudness> {
        let export = Export { audio_only: true, draft: true, ..Export::new(&self.preferences.get(), true) };
        let montage = self.montage(content_id, export)?;
        self.tools.loudness(&montage, &self.vault.temporary(&format!("mesure-{}", uuid::Uuid::now_v7())))
    }

    /// Assemble avec les réglages habituels.
    pub fn render(self: &Arc<Self>, content_id: &str, draft: bool) -> Result<()> {
        self.export(content_id, Export::new(&self.preferences.get(), draft))
    }

    /// Lance l'assemblage en arrière-plan.
    pub fn export(self: &Arc<Self>, content_id: &str, export: Export) -> Result<()> {
        export.check()?;
        if !self.tools.available() {
            return Err(Error::NoTools);
        }
        let content = self.content(content_id)?;
        let title = content.title;
        let mut aspects = export.aspects.clone();
        aspects.dedup();
        if aspects.is_empty() || export.audio_only {
            aspects = vec![content.aspect];
        }
        // Tout est vérifié avant de commencer : un fichier manquant n'arrête pas l'export à moitié.
        let montages = aspects
            .iter()
            .enumerate()
            .map(|(i, aspect)| {
                let subtitles = export.subtitles && i == 0;
                self.montage(content_id, Export { aspects: vec![*aspect], subtitles, ..export.clone() })
            })
            .collect::<Result<Vec<_>>>()?;
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut renders = lock(&self.renders);
            if renders.contains_key(content_id) {
                return Err(Error::Invalid("Un assemblage est déjà en cours".into()));
            }
            renders.insert(content_id.to_owned(), cancel.clone());
        }
        let job = render_job(content_id);
        self.jobs.put(Job {
            id: job.clone(),
            kind: JobKind::Render,
            content_id: Some(content_id.to_owned()),
            label: title.clone(),
            progress: Some(0.0),
            bytes: None,
        });
        let (studio, content_id) = (self.clone(), content_id.to_owned());
        thread::spawn(move || {
            let count = montages.len();
            let mut result = Err(Error::NotFound);
            for (i, montage) in montages.iter().enumerate() {
                let progress = |p: f64| studio.jobs.progress(&job, (i as f64 + p) / count as f64);
                result = studio.run_render(&content_id, montage, &cancel, &job, &progress);
                if result.is_err() {
                    break;
                }
                (studio.notify)(Notice::Records);
            }
            lock(&studio.renders).remove(&content_id);
            studio.jobs.finish(&job);
            match result {
                Ok(path) => {
                    (studio.notify)(Notice::Media);
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    (studio.notify)(Notice::Message(match count {
                        1 => format!("Export terminé : {name}"),
                        _ => format!("Export terminé : {count} formats de « {title} »"),
                    }));
                }
                Err(Error::Cancelled) => {}
                Err(e) => (studio.notify)(Notice::Message(format!("Export de « {title} » : {e}"))),
            }
        });
        Ok(())
    }

    fn run_render(
        &self,
        content_id: &str,
        montage: &Montage,
        cancel: &AtomicBool,
        job: &str,
        progress: OnProgress,
    ) -> Result<PathBuf> {
        let export = &montage.export;
        let output = self.vault.temporary(&format!("{job}.{}", export.extension()));
        let live = self.live_image(content_id);
        let rendered = self
            .tools
            .render(montage, &output, &live, cancel, progress)
            .and_then(|()| self.deliver(content_id, montage, &output));
        let _ = fs::remove_file(&output);
        let _ = fs::remove_file(&live);
        let path = rendered?;
        lock(&self.exported).insert(content_id.to_owned(), path.clone());
        Ok(path)
    }

    /// Range le fichier fini, sans jamais écraser une version précédente.
    fn deliver(&self, content_id: &str, montage: &Montage, output: &Path) -> Result<PathBuf> {
        let export = &montage.export;
        let folder = match &export.folder {
            Some(folder) => folder.clone(),
            None => self.folder(content_id)?.join(RENDER_FOLDER),
        };
        fs::create_dir_all(&folder).map_err(failed)?;
        let known: Vec<String> = self.all::<Asset>(Kind::Asset)?.into_iter().map(|(_, a)| a.title).collect();
        let extension = export.extension();
        let suffix = if export.draft { " brouillon" } else { "" };
        let chosen = export.name.trim();
        let content = self.content(content_id)?;
        // Le format n'est écrit que s'il n'est pas celui de la vidéo.
        let shape = match montage.aspect {
            same if same == content.aspect => "",
            Aspect::Portrait => " vertical",
            Aspect::Square => " carré",
            Aspect::Landscape => " horizontal",
        };
        let base = format!("{}{shape}", folder_name(if chosen.is_empty() { &content.title } else { chosen }));
        let first = (!chosen.is_empty() && !export.draft).then(|| base.clone());
        let stem = first
            .into_iter()
            .chain((1..).map(|n| format!("{base} v{n}{suffix}")))
            .find(|n| {
                let name = format!("{n}.{extension}");
                !folder.join(&name).exists()
                    && !(export.subtitles && folder.join(format!("{n}.srt")).exists())
                    && !known.contains(&name)
            })
            .ok_or(Error::NotFound)?;
        let name = format!("{stem}.{extension}");
        self.import_file(Some(content_id), output, &name, Origin::Render, None)?;
        fs::copy(output, folder.join(&name)).map_err(failed)?;
        if export.subtitles {
            fs::write(folder.join(format!("{stem}.srt")), srt(&montage.captions)).map_err(failed)?;
        }
        Ok(folder.join(name))
    }

    /// Dernier export de cette session, s'il est toujours là.
    pub fn last_export(&self, content_id: &str) -> Option<PathBuf> {
        lock(&self.exported).get(content_id).filter(|p| p.exists()).cloned()
    }

    /// Enregistre une copie d'un fichier là où l'utilisateur le demande.
    pub fn save_copy(&self, asset_id: &str, target: &Path) -> Result<()> {
        fs::copy(self.file_of(asset_id)?.0, target).map(|_| ()).map_err(failed)
    }

    /// Emplacement d'un fichier du coffre, et son nom.
    pub fn file_of(&self, asset_id: &str) -> Result<(PathBuf, String)> {
        let asset: Asset = serde_json::from_value(self.find_value(Kind::Asset, asset_id)?).map_err(failed)?;
        let source = self
            .vault
            .path(&asset.hash)
            .ok_or_else(|| Error::Invalid("Ce fichier n’est pas encore sur ce PC".into()))?;
        Ok((source, asset.title))
    }
}
