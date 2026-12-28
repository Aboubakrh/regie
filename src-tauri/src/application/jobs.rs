//! Travaux longs visibles à l'écran : import, aperçu, assemblage, réception.
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    /// Un autre logiciel écrit encore le fichier dans le dossier surveillé.
    Writing,
    Import,
    Preview,
    Render,
    Receive,
    /// Téléchargement du modèle de transcription.
    Model,
    Transcribe,
    /// Cherche où regarder dans une vidéo.
    Watch,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub kind: JobKind,
    pub content_id: Option<String>,
    pub label: String,
    /// De 0 à 1. `None` quand la fin n'est pas prévisible.
    pub progress: Option<f64>,
    pub bytes: Option<u64>,
}

type Listener = Box<dyn Fn() + Send + Sync>;

pub struct Jobs {
    list: Mutex<Vec<Job>>,
    changed: Listener,
}

impl Jobs {
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self { list: Mutex::default(), changed: Box::new(changed) }
    }

    fn list(&self) -> MutexGuard<'_, Vec<Job>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn all(&self) -> Vec<Job> {
        self.list().clone()
    }

    pub fn put(&self, job: Job) {
        let mut list = self.list();
        match list.iter_mut().find(|j| j.id == job.id) {
            Some(current) => *current = job,
            None => list.push(job),
        }
        drop(list);
        (self.changed)();
    }

    /// N'avertit l'écran que si l'avancement a bougé d'au moins 0,5 %.
    pub fn progress(&self, id: &str, value: f64) {
        let mut list = self.list();
        let Some(job) = list.iter_mut().find(|j| j.id == id) else { return };
        if job.progress.is_some_and(|p| (p - value).abs() < 0.005) {
            return;
        }
        job.progress = Some(value);
        drop(list);
        (self.changed)();
    }

    pub fn finish(&self, id: &str) {
        let mut list = self.list();
        let before = list.len();
        list.retain(|j| j.id != id);
        let changed = list.len() != before;
        drop(list);
        if changed {
            (self.changed)();
        }
    }
}
