//! Surveille le dossier de chaque vidéo. Ce qu'un autre logiciel y écrit
//! (rendu, export, téléchargement) rejoint l'atelier dès que c'est complet.
use std::{
    collections::HashMap,
    fs::{self, Metadata},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, UNIX_EPOCH},
};

use crate::{
    application::{
        jobs::{Job, JobKind},
        ports::{FileStamp, Store},
        studio::Studio,
    },
    domain::media::is_temporary,
};

const PERIOD: Duration = Duration::from_millis(1_500);

pub struct Inbox {
    store: Arc<dyn Store>,
    studio: Arc<Studio>,
    /// Dernier état vu, et échec éventuel pour cet état.
    pending: HashMap<PathBuf, (FileStamp, bool)>,
}

impl Inbox {
    pub fn start(store: Arc<dyn Store>, studio: Arc<Studio>) {
        let mut inbox = Self { store, studio, pending: HashMap::new() };
        thread::spawn(move || {
            loop {
                inbox.scan();
                thread::sleep(PERIOD);
            }
        });
    }

    fn scan(&mut self) {
        let mut present = Vec::new();
        for (content_id, folder) in self.store.folders().unwrap_or_default() {
            // Les sous-dossiers contiennent ce que Régie produit elle-même.
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Some(metadata) = entry.metadata().ok().filter(Metadata::is_file) else { continue };
                if is_temporary(&name) {
                    continue;
                }
                let path = entry.path();
                self.examine(&content_id, &path, &name, stamp_of(&metadata));
                present.push(path);
            }
        }
        let studio = &self.studio;
        self.pending.retain(|path, _| {
            let keep = present.contains(path);
            if !keep {
                studio.jobs.finish(&job_id(path));
            }
            keep
        });
    }

    fn examine(&mut self, content_id: &str, path: &Path, name: &str, stamp: FileStamp) {
        if self.store.stamp(path).is_ok_and(|s| s == Some(stamp)) {
            return;
        }
        match self.pending.get(path) {
            // Déjà essayé sans succès : on attend que le fichier change.
            Some((seen, true)) if *seen == stamp => return,
            Some((seen, false)) if *seen == stamp && stamp.size > 0 => {}
            _ => {
                self.pending.insert(path.to_owned(), (stamp, false));
                self.announce(content_id, path, name, stamp);
                return;
            }
        }
        match self.studio.import(Some(content_id), path, name) {
            Ok(_) => {
                let _ = self.store.set_stamp(path, stamp);
                self.pending.remove(path);
                self.studio.jobs.finish(&job_id(path));
            }
            // Un rendu en pause ressemble à un fichier terminé mais illisible.
            Err(_) => {
                self.pending.insert(path.to_owned(), (stamp, true));
            }
        }
    }

    fn announce(&self, content_id: &str, path: &Path, name: &str, stamp: FileStamp) {
        self.studio.jobs.put(Job {
            id: job_id(path),
            kind: JobKind::Writing,
            content_id: Some(content_id.to_owned()),
            label: name.to_owned(),
            progress: None,
            bytes: Some(stamp.size),
        });
    }
}

fn job_id(path: &Path) -> String {
    format!("ecriture-{}", path.display())
}

fn stamp_of(metadata: &Metadata) -> FileStamp {
    let modified = metadata.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok());
    FileStamp { size: metadata.len(), modified_ms: modified.map_or(0, |d| d.as_millis() as i64) }
}
