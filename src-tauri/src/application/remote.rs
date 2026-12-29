//! Ce qu'un téléphone a le droit de demander. Tout le reste est refusé : ni réglages, ni dossiers,
//! ni autres PC, ni suppression d'un contenu ou d'un fichier.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{preferences::Preferences, speech::Speech, studio::Studio, workspace::Workspace};
use crate::domain::{
    entity::{Aspect, Kind},
    error::{Error, Result},
    export::Export,
    sfx,
};

pub enum Answer {
    Json(Value),
    Bytes(Vec<u8>),
}

pub struct Remote {
    workspace: Arc<Workspace>,
    studio: Arc<Studio>,
    preferences: Arc<Preferences>,
    speech: Arc<Speech>,
    /// Un élément vient d'être modifié depuis un téléphone.
    changed: Box<dyn Fn() + Send + Sync>,
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args[name].clone()).map_err(|_| Error::Invalid(format!("Demande incomplète : {name}")))
}

fn view(value: impl Serialize) -> Result<Answer> {
    Ok(Answer::Json(serde_json::to_value(value)?))
}

fn check(allowed: bool) -> Result<()> {
    if allowed { Ok(()) } else { Err(Error::Invalid("Cette action se fait sur le PC".into())) }
}

/// Éléments du montage : les seuls qu'un téléphone peut retirer.
fn is_piece(kind: Kind) -> bool {
    matches!(kind, Kind::Scene | Kind::Cue | Kind::Layer)
}

impl Remote {
    pub fn new(
        workspace: Arc<Workspace>,
        studio: Arc<Studio>,
        preferences: Arc<Preferences>,
        speech: Arc<Speech>,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self { workspace, studio, preferences, speech, changed: Box::new(changed) }
    }

    /// Mêmes noms et mêmes données que les commandes de la fenêtre.
    pub fn call(&self, command: &str, args: &Value) -> Result<Answer> {
        let content = || arg::<String>(args, "contentId");
        // Sans vidéo : la bibliothèque commune.
        let shelf = || arg::<Option<String>>(args, "contentId");
        match command {
            "list_records" => {
                let kind: Kind = arg(args, "kind")?;
                check(is_piece(kind) || matches!(kind, Kind::Content | Kind::Asset))?;
                view(self.workspace.list(kind)?)
            }
            "save_record" => {
                let (kind, id): (Kind, Option<String>) = (arg(args, "kind")?, arg(args, "id")?);
                let patch: Map<String, Value> = arg(args, "patch")?;
                // D'un fichier, seuls les sous-titres se corrigent.
                let captions = kind == Kind::Asset && id.is_some() && patch.keys().all(|k| k == "captions");
                check(is_piece(kind) || kind == Kind::Content || captions)?;
                let saved = self.workspace.save(kind, id, patch)?;
                (self.changed)();
                view(saved)
            }
            "remove_record" | "restore_record" => {
                let (kind, id): (Kind, String) = (arg(args, "kind")?, arg(args, "id")?);
                check(is_piece(kind))?;
                if command == "remove_record" {
                    self.workspace.remove(kind, &id)?;
                } else {
                    self.workspace.restore(kind, &id)?;
                }
                (self.changed)();
                view(())
            }
            "settings" => {
                let settings = self.preferences.get();
                view(json!({
                    "wordsPerMinute": settings.words_per_minute,
                    "speechLanguages": settings.speech_languages,
                }))
            }
            "library" => view(self.studio.library()?),
            "list_jobs" => view(self.studio.jobs.all()),
            "waveform" => view(self.studio.waveform(&self.known(&arg::<String>(args, "hash")?)?)),
            "voice_spans" => view(self.studio.voice_spans(&content()?)?),
            "treat_voice" => {
                let hash = self.known(&arg::<String>(args, "hash")?)?;
                let treatment: crate::domain::voice::Treatment = arg(args, "treatment")?;
                self.studio.treated(&hash, &treatment)?;
                view(format!("{hash}.{}", treatment.key()))
            }
            "color_table" => {
                let table = self.studio.table(&arg(args, "grade")?)?;
                Ok(Answer::Bytes(table.map(|t| t.pixels()).unwrap_or_default()))
            }
            "transition_strip" => {
                view(self.studio.transition_strip(&arg::<String>(args, "assetId")?, arg(args, "aspect")?)?)
            }
            "animation_frames" => view(self.studio.animation_frames(&arg::<String>(args, "assetId")?)?),
            "speech_status" => view(self.speech.status()),
            "install_speech" => {
                self.speech.install();
                view(())
            }
            "cancel_install_speech" => {
                self.speech.cancel_install();
                view(())
            }
            "caption" => {
                let language: Option<String> = arg(args, "language")?;
                view(self.speech.caption(&content()?, &arg::<String>(args, "assetId")?, language)?)
            }
            "dictate" => {
                let language: Option<String> = arg(args, "language")?;
                view(self.speech.dictate(&content()?, &arg::<String>(args, "assetId")?, language)?)
            }
            "cancel_transcription" => {
                self.speech.cancel();
                view(())
            }
            "split_script" => view(self.studio.split_script(&content()?)?),
            "fit_to_voice" => view(self.studio.fit_to_voice(&content()?)?),
            "sound_effects" => view(sfx::catalog()),
            "use_effect" => view(self.studio.use_effect(shelf()?.as_deref(), &arg::<String>(args, "id")?)?),
            "copy_asset" => view(self.studio.copy_asset(&arg::<String>(args, "assetId")?, shelf()?.as_deref())?),
            "compose_music" => view(self.studio.compose(&content()?, &arg(args, "recipe")?)?),
            "export" => {
                let asked = &args["export"];
                let aspects: Vec<Aspect> = arg(asked, "aspects")?;
                // Taille, dossier et nom restent ceux du PC : le téléphone n'écrit nulle part ailleurs.
                let export = Export { aspects, ..Export::new(&self.preferences.get(), arg(asked, "draft")?) };
                view(self.studio.export(&content()?, export)?)
            }
            "cancel_render" => {
                self.studio.cancel_render(&content()?);
                view(())
            }
            _ => check(false).and_then(view),
        }
    }

    /// Une empreinte sert de nom de fichier : seule celle d'un fichier connu est acceptée.
    fn known(&self, hash: &str) -> Result<String> {
        let assets = self.workspace.list(Kind::Asset)?;
        assets.iter().any(|a| a["hash"] == hash).then(|| hash.to_owned()).ok_or(Error::NotFound)
    }

    /// Vidéo, image ou son choisi dans le téléphone.
    pub fn receive(&self, content_id: &str, path: &Path, name: &str) -> Result<Value> {
        self.studio.import_from_phone(content_id, path, name)
    }

    /// Fichier à enregistrer dans le téléphone, et son nom.
    pub fn file(&self, asset_id: &str) -> Result<(PathBuf, String)> {
        self.studio.file_of(asset_id)
    }
}
