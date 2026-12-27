//! Réglages de ce PC, gardés dans un petit fichier lisible.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{RwLock, RwLockReadGuard},
};

use crate::domain::{
    error::{Error, Result},
    settings::Settings,
};

pub struct Preferences {
    file: PathBuf,
    default_received: PathBuf,
    default_projects: PathBuf,
    current: RwLock<Settings>,
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

impl Preferences {
    /// Un fichier absent ou abîmé donne les réglages d'origine.
    pub fn open(file: PathBuf, default_received: PathBuf, default_projects: PathBuf) -> Self {
        let read = fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str::<Settings>(&text).ok());
        let current = read.filter(|s| s.check().is_ok()).unwrap_or_default();
        Self { file, default_received, default_projects, current: RwLock::new(current) }
    }

    fn read(&self) -> RwLockReadGuard<'_, Settings> {
        self.current.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Settings {
        self.read().clone()
    }

    pub fn exists(&self) -> bool {
        self.file.exists()
    }

    pub fn received_dir(&self) -> PathBuf {
        self.read().received_dir.clone().unwrap_or_else(|| self.default_received.clone())
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.read().projects_dir.clone().unwrap_or_else(|| self.default_projects.clone())
    }

    pub fn save(&self, settings: Settings) -> Result<()> {
        settings.check()?;
        for dir in [&settings.received_dir, &settings.projects_dir].into_iter().flatten() {
            check_writable(dir)?;
        }
        // Remplacé d'un coup : une coupure ne laisse jamais un fichier à moitié écrit.
        let draft = self.file.with_extension("nouveau");
        fs::write(&draft, serde_json::to_vec_pretty(&settings)?).map_err(failed)?;
        fs::rename(&draft, &self.file).map_err(failed)?;
        *self.current.write().unwrap_or_else(|e| e.into_inner()) = settings;
        Ok(())
    }
}

fn check_writable(dir: &Path) -> Result<()> {
    let probe = dir.join(".regie-essai");
    fs::create_dir_all(dir)
        .and_then(|()| fs::write(&probe, b""))
        .and_then(|()| fs::remove_file(&probe))
        .map_err(|_| Error::Invalid(format!("Impossible d'écrire dans {}", dir.display())))
}
