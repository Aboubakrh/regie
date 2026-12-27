//! Enregistrement de la voix. Le micro s'ouvre avant la prise, pour voir le
//! niveau et ne pas perdre le premier mot.
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use serde::Serialize;
use serde_json::Value;

use super::{
    ports::{Input, MIC_RATE, MediaVault, Microphone},
    studio::Studio,
    wav::WavWriter,
};
use crate::domain::error::{Error, Result};

/// Une prise plus courte est un clic involontaire.
const SHORTEST_MS: u64 = 400;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    /// Crête de 0 à 1.
    pub level: f64,
    pub recorded_ms: u64,
    pub recording: bool,
    pub error: Option<String>,
}

struct Take {
    wav: WavWriter,
    path: PathBuf,
    samples: u64,
    paused: bool,
}

impl Take {
    fn length_ms(&self) -> u64 {
        self.samples * 1_000 / u64::from(MIC_RATE)
    }
}

struct Session {
    content_id: String,
    /// Début du nom des prises : « Voix » ou « Dictée ».
    name: String,
    stop: Arc<AtomicBool>,
    take: Arc<Mutex<Option<Take>>>,
}

pub struct Recordings {
    microphone: Arc<dyn Microphone>,
    vault: Arc<dyn MediaVault>,
    studio: Arc<Studio>,
    session: Mutex<Option<Session>>,
    notify: Arc<dyn Fn(Level) + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Recordings {
    pub fn new(
        microphone: Arc<dyn Microphone>,
        vault: Arc<dyn MediaVault>,
        studio: Arc<Studio>,
        notify: impl Fn(Level) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self { microphone, vault, studio, session: Mutex::default(), notify: Arc::new(notify) })
    }

    pub fn inputs(&self) -> Result<Vec<Input>> {
        self.microphone.inputs()
    }

    /// Ouvre le micro sans rien enregistrer.
    pub fn open(&self, content_id: &str, input: &str, name: &str) -> Result<()> {
        self.close()?;
        let stop = Arc::new(AtomicBool::new(false));
        let take: Arc<Mutex<Option<Take>>> = Arc::default();
        *lock(&self.session) =
            Some(Session { content_id: content_id.to_owned(), name: name.to_owned(), stop: stop.clone(), take: take.clone() });
        let (microphone, notify, input) = (self.microphone.clone(), self.notify.clone(), input.to_owned());
        thread::spawn(move || {
            let heard = microphone.listen(&input, &stop, &mut |samples| {
                let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
                let mut level = Level { level: f64::from(peak) / 32_768.0, ..Level::default() };
                if let Some(take) = lock(&take).as_mut() {
                    if !take.paused {
                        take.wav.write(samples.iter().copied())?;
                        take.samples += samples.len() as u64;
                    }
                    level.recorded_ms = take.length_ms();
                    level.recording = !take.paused;
                }
                notify(level);
                Ok(())
            });
            if !stop.load(Ordering::Relaxed) {
                let error = heard.err().map_or("Le micro s’est arrêté".into(), |e| e.to_string());
                let recorded_ms = lock(&take).as_ref().map_or(0, Take::length_ms);
                notify(Level { error: Some(error), recorded_ms, ..Level::default() });
            }
        });
        Ok(())
    }

    /// Commence une prise, ou reprend celle qui est en pause.
    pub fn record(&self) -> Result<()> {
        let session = lock(&self.session);
        let session = session.as_ref().ok_or_else(|| Error::Invalid("Le micro est fermé".into()))?;
        let mut take = lock(&session.take);
        if let Some(take) = take.as_mut() {
            take.paused = false;
            return Ok(());
        }
        let path = self.vault.temporary(&format!("voix-{}.wav", uuid::Uuid::now_v7()));
        *take = Some(Take { wav: WavWriter::create(&path, 1, MIC_RATE)?, path, samples: 0, paused: false });
        Ok(())
    }

    pub fn pause(&self) {
        if let Some(session) = lock(&self.session).as_ref()
            && let Some(take) = lock(&session.take).as_mut()
        {
            take.paused = true;
        }
    }

    /// Termine la prise et la range dans les fichiers. `None` si elle est vide.
    pub fn finish(&self) -> Result<Option<Value>> {
        let Some((content_id, base, take)) = self.end_take() else { return Ok(None) };
        let length = take.length_ms();
        let path = take.path;
        let saved = take.wav.finish().and_then(|()| {
            if length < SHORTEST_MS {
                return Ok(None);
            }
            let name = self.studio.free_name(&content_id, &base)?;
            self.studio.import(Some(&content_id), &path, &name).map(Some)
        });
        let _ = fs::remove_file(&path);
        saved
    }

    pub fn discard(&self) {
        if let Some((_, _, take)) = self.end_take() {
            let _ = fs::remove_file(&take.path);
        }
    }

    /// Ferme le micro. Une prise en cours est gardée : on peut la supprimer,
    /// pas la redire à l'identique.
    pub fn close(&self) -> Result<()> {
        let kept = self.finish();
        if let Some(session) = lock(&self.session).take() {
            session.stop.store(true, Ordering::Relaxed);
        }
        kept.map(|_| ())
    }

    fn end_take(&self) -> Option<(String, String, Take)> {
        let session = lock(&self.session);
        let session = session.as_ref()?;
        let take = lock(&session.take).take()?;
        Some((session.content_id.clone(), session.name.clone(), take))
    }
}
