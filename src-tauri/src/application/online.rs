//! Trouve des fichiers gratuits en ligne, les fait écouter, puis les range.
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{ports::OnlineCatalog, preferences::Preferences, studio::Studio};
use crate::domain::{
    error::{Error, Result},
    media::folder_name,
    online::{Found, Medium, Page, Query},
};

/// Pixabay demande de garder les réponses une journée. Openverse limite les recherches.
const FRESH: Duration = Duration::from_secs(24 * 3_600);
const KEPT: Duration = Duration::from_secs(7 * 24 * 3_600);
const MB: u64 = 1 << 20;

pub struct Finder {
    studio: Arc<Studio>,
    preferences: Arc<Preferences>,
    catalog: Arc<dyn OnlineCatalog>,
    dir: PathBuf,
    known: Mutex<HashMap<String, Found>>,
    /// Un téléchargement à la fois par fichier.
    busy: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn age(path: &Path) -> Option<Duration> {
    SystemTime::now().duration_since(fs::metadata(path).ok()?.modified().ok()?).ok()
}

impl Finder {
    /// `dir` ne contient que des copies : tout peut y être effacé.
    pub fn new(
        studio: Arc<Studio>,
        preferences: Arc<Preferences>,
        catalog: Arc<dyn OnlineCatalog>,
        dir: PathBuf,
    ) -> Result<Self> {
        fs::create_dir_all(&dir).map_err(failed)?;
        for entry in fs::read_dir(&dir).map_err(failed)?.flatten() {
            if age(&entry.path()).is_some_and(|a| a > KEPT) {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(Self { studio, preferences, catalog, dir, known: Mutex::default(), busy: Mutex::default() })
    }

    pub fn search(&self, query: &Query) -> Result<Page> {
        query.check()?;
        let query = Query { text: query.text.trim().to_lowercase(), ..query.clone() };
        let key = Sha256::digest(serde_json::to_vec(&query)?);
        let file =
            self.dir.join(format!("{}.json", key.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>()));
        let kept = age(&file).filter(|a| *a < FRESH).and_then(|_| fs::read(&file).ok());
        let page = match kept.and_then(|data| serde_json::from_slice::<Page>(&data).ok()) {
            // Cette réponse n'a rien coûté : le nombre restant n'est plus à jour.
            Some(page) => Page { left: None, ..page },
            None => {
                let mut page = self.catalog.search(&query, &self.preferences.get())?;
                page.found.retain(|f| safe(&f.id));
                let _ = fs::write(&file, serde_json::to_vec(&page)?);
                page
            }
        };
        lock(&self.known).extend(page.found.iter().map(|f| (f.id.clone(), f.clone())));
        Ok(page)
    }

    fn found(&self, id: &str) -> Result<Found> {
        lock(&self.known).get(id).cloned().ok_or(Error::NotFound)
    }

    /// Fichier à écouter ou à regarder avant de choisir.
    pub fn preview(&self, id: &str) -> Result<PathBuf> {
        let found = self.found(id)?;
        let url = if found.preview.is_empty() { &found.url } else { &found.preview };
        self.fetch(id, "essai", url, 60 * MB)
    }

    pub fn thumbnail(&self, id: &str) -> Result<PathBuf> {
        self.fetch(id, "vignette", &self.found(id)?.thumbnail, 5 * MB)
    }

    fn fetch(&self, id: &str, role: &str, url: &str, limit: u64) -> Result<PathBuf> {
        let name = format!("{id}.{role}");
        let target = self.dir.join(&name);
        let turn = lock(&self.busy).entry(name.clone()).or_default().clone();
        let _turn = lock(&turn);
        if !target.exists() {
            let draft = self.dir.join(format!("{name}.partiel"));
            let done =
                self.catalog.download(url, limit, &draft).and_then(|()| fs::rename(&draft, &target).map_err(failed));
            if done.is_err() {
                let _ = fs::remove_file(&draft);
            }
            done?;
        }
        Ok(target)
    }

    /// Range le fichier dans une vidéo, ou dans la bibliothèque sans `content_id`.
    pub fn take(&self, content_id: Option<&str>, id: &str) -> Result<Value> {
        let found = self.found(id)?;
        let limit = if found.medium == Medium::Video { 500 * MB } else { 80 * MB };
        let file = self.fetch(id, "fichier", &found.url, limit)?;
        let name = format!("{}.{}", folder_name(&found.title), found.extension);
        let made = self.studio.add_found(content_id, &file, &name, &found.credit, &found.tags);
        // Le coffre en a sa copie, ou le fichier était mauvais.
        let _ = fs::remove_file(&file);
        made
    }

    pub fn register(&self, email: &str) -> Result<()> {
        let email = email.trim();
        let looks_right = email.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'));
        if !looks_right || email.contains(char::is_whitespace) {
            return Err(Error::Invalid("Cette adresse e-mail semble incomplète".into()));
        }
        let (openverse_id, openverse_secret) = self.catalog.register(email)?;
        self.preferences.save(crate::domain::settings::Settings {
            openverse_id,
            openverse_secret,
            ..self.preferences.get()
        })
    }
}

/// L'identifiant devient un nom de fichier et une adresse.
fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
