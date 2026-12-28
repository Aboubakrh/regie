//! Parole vers texte : dicter un script et sous-titrer une voix.
//! Tout se passe sur ce PC, avec un modèle téléchargé une seule fois.
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use serde::Serialize;

use super::{
    jobs::{Job, JobKind, Jobs},
    ports::{ModelSource, OnProgress, Transcriber},
    preferences::Preferences,
    studio::Studio,
};
use crate::domain::{
    error::{Error, Result},
    transcript::{Word, captions, passages, settle, spelled_like, text},
};

pub const LISTEN_RATE: usize = 16_000;
const HESITANT: &str = "Euh, alors, hum… je, je voulais dire, euh, voilà.";
const MODEL_JOB: &str = "modele-voix";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechStatus {
    pub installed: bool,
    pub installing: bool,
    pub size: u64,
}

/// Texte ajouté au script, et script d'avant pour pouvoir annuler.
#[derive(Serialize)]
pub struct Dictation {
    pub text: String,
    pub former: String,
}

pub struct Speech {
    studio: Arc<Studio>,
    preferences: Arc<Preferences>,
    jobs: Arc<Jobs>,
    transcriber: Arc<dyn Transcriber>,
    source: Arc<dyn ModelSource>,
    model: PathBuf,
    /// Une transcription occupe déjà tout le processeur.
    listening: Mutex<()>,
    cancel: Mutex<Arc<AtomicBool>>,
    installing: Mutex<Option<Arc<AtomicBool>>>,
    /// Appelé quand le modèle est prêt, ou avec la raison de l'échec.
    installed: Box<dyn Fn(Result<()>) + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Speech {
    pub fn new(
        studio: Arc<Studio>,
        preferences: Arc<Preferences>,
        transcriber: Arc<dyn Transcriber>,
        source: Arc<dyn ModelSource>,
        model: PathBuf,
        installed: impl Fn(Result<()>) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            jobs: studio.jobs.clone(),
            studio,
            preferences,
            transcriber,
            source,
            model,
            listening: Mutex::default(),
            cancel: Mutex::default(),
            installing: Mutex::default(),
            installed: Box::new(installed),
        })
    }

    pub fn status(&self) -> SpeechStatus {
        SpeechStatus {
            installed: self.model.exists(),
            installing: lock(&self.installing).is_some(),
            size: self.source.size(),
        }
    }

    /// Télécharge le modèle en arrière-plan. Une coupure se reprend au même endroit.
    pub fn install(self: &Arc<Self>) {
        let cancel = {
            let mut installing = lock(&self.installing);
            if installing.is_some() || self.model.exists() {
                return;
            }
            installing.insert(Arc::default()).clone()
        };
        self.jobs.put(Job {
            id: MODEL_JOB.into(),
            kind: JobKind::Model,
            content_id: None,
            label: "Modèle de transcription".into(),
            progress: Some(0.0),
            bytes: Some(self.source.size()),
        });
        let speech = self.clone();
        thread::spawn(move || {
            let done = speech.source.fetch(&speech.model, &cancel, &|p| speech.jobs.progress(MODEL_JOB, p));
            *lock(&speech.installing) = None;
            speech.jobs.finish(MODEL_JOB);
            (speech.installed)(done);
        });
    }

    pub fn cancel_install(&self) {
        if let Some(cancel) = lock(&self.installing).as_ref() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn cancel(&self) {
        lock(&self.cancel).store(true, Ordering::Relaxed);
    }

    /// Ajoute ce qui est dit dans ce fichier à la fin du script.
    pub fn dictate(&self, content_id: &str, asset_id: &str, language: Option<String>) -> Result<Dictation> {
        let words = self.listen(content_id, asset_id, language, "", false)?;
        let text = text(&words);
        let former = self.studio.extend_script(content_id, &text)?;
        Ok(Dictation { text, former })
    }

    /// Crée les sous-titres d'une voix. Renvoie leur nombre.
    pub fn caption(&self, content_id: &str, asset_id: &str, language: Option<String>) -> Result<usize> {
        let script = self.studio.script(content_id)?;
        let words = spelled_like(self.listen(content_id, asset_id, language, &script, false)?, &script);
        let lines = captions(&words);
        self.studio.set_captions(content_id, asset_id, &lines)?;
        Ok(lines.len())
    }

    /// Écoute chaque mot, hésitations comprises, pour monter la vidéo en lisant. Renvoie leur nombre.
    pub fn read(&self, content_id: &str, asset_id: &str, language: Option<String>) -> Result<usize> {
        let script = self.studio.script(content_id)?;
        let words = spelled_like(self.listen(content_id, asset_id, language, "", true)?, &script);
        self.studio.set_words(asset_id, &words)?;
        Ok(words.len())
    }

    /// `faithful` : garder les hésitations, et caler les mots au plus juste.
    fn listen(
        &self,
        content_id: &str,
        asset_id: &str,
        language: Option<String>,
        script: &str,
        faithful: bool,
    ) -> Result<Vec<Word>> {
        if !self.model.exists() {
            return Err(Error::Invalid("Le modèle de transcription n’est pas encore installé".into()));
        }
        let _one_at_a_time =
            self.listening.try_lock().map_err(|_| Error::Invalid("Une autre transcription est en cours".into()))?;
        let cancel = Arc::new(AtomicBool::new(false));
        *lock(&self.cancel) = cancel.clone();
        let settings = self.preferences.get();
        let languages = language.map_or(settings.speech_languages, |one| vec![one]);
        let asset = self.studio.heard(asset_id)?;
        let job = format!("transcription-{asset_id}");
        self.jobs.put(Job {
            id: job.clone(),
            kind: JobKind::Transcribe,
            content_id: Some(content_id.to_owned()),
            label: asset.title,
            progress: Some(0.0),
            bytes: None,
        });
        let progress: OnProgress = &|p| self.jobs.progress(&job, p);
        let words = self.studio.samples(&asset.hash, LISTEN_RATE).and_then(|samples| {
            let length = (samples.len() * 1_000 / LISTEN_RATE) as u64;
            let parts = passages(&self.studio.speech_in(&asset.hash)?, languages.len() != 1, length);
            // Le vocabulaire en dernier : c'est ce que le modèle retient le mieux.
            // Un début hésitant montre au modèle qu'il doit tout écrire.
            let start = if faithful { HESITANT } else { "" };
            let hint = format!("{start}{} {}", script.chars().take(300).collect::<String>(), settings.vocabulary);
            let mut words = self.transcriber.transcribe(
                &self.model,
                &samples,
                &parts,
                &languages,
                hint.trim(),
                &cancel,
                progress,
            )?;
            if faithful {
                settle(&mut words, &samples, LISTEN_RATE);
            }
            Ok(words)
        });
        self.jobs.finish(&job);
        let words = words?;
        if words.is_empty() {
            return Err(Error::Invalid("Aucune parole entendue dans ce fichier".into()));
        }
        Ok(words)
    }
}
