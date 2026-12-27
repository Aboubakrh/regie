//! Envoi de fichiers d'un PC à l'autre : ce qui est annoncé, accepté et rangé.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    error::{Error, Result},
    peer::Device,
};

/// Au-delà, l'annonce deviendrait trop lourde : mieux vaut une archive.
pub const MAX_ENTRIES: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Sent,
    Received,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferState {
    /// À transmettre, ou interrompu et prêt à reprendre.
    Waiting,
    Done,
    Failed,
    Cancelled,
}

/// Fichier ou dossier choisi par l'utilisateur, et sa place sur ce PC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Root {
    pub name: String,
    pub path: PathBuf,
}

/// Élément annoncé. `path` commence par le nom de la racine, séparé par « / ».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub modified_ms: i64,
    pub folder: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: String,
    pub peer: Device,
    pub direction: Direction,
    pub title: String,
    pub files: usize,
    pub size: u64,
    pub state: TransferState,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub roots: Vec<Root>,
    /// L'utilisateur insiste après un refus ou un échec.
    pub forced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    pub entries: Vec<Entry>,
    pub forced: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    /// Octets déjà reçus, élément par élément.
    Offsets(Vec<u64>),
    AlreadyDone,
    Busy,
    Refused(String),
}

impl Transfer {
    pub fn new(id: String, peer: Device, direction: Direction, roots: Vec<Root>, entries: &[Entry]) -> Self {
        let first = roots.first().map(|r| r.name.clone()).unwrap_or_default();
        let title = match roots.len() {
            0 | 1 => first,
            2 => format!("{first} et 1 autre"),
            n => format!("{first} et {} autres", n - 1),
        };
        Self {
            id,
            peer,
            direction,
            title,
            files: entries.iter().filter(|e| !e.folder).count(),
            size: entries.iter().map(|e| e.size).sum(),
            state: TransferState::Waiting,
            error: None,
            created_at: Utc::now(),
            finished_at: None,
            roots,
            forced: false,
        }
    }
}

impl Offer {
    /// Un PC associé reste une source extérieure : rien n'est cru sur parole.
    pub fn check(&self) -> Result<()> {
        let refuse = |why: &str| Err(Error::Invalid(why.into()));
        if Uuid::parse_str(&self.id).is_err() || self.entries.is_empty() || self.entries.len() > MAX_ENTRIES {
            return refuse("Annonce de transfert invalide");
        }
        if self.entries.iter().try_fold(0u64, |sum, e| sum.checked_add(e.size)).is_none() {
            return refuse("Taille annoncée invalide");
        }
        for e in &self.entries {
            if e.path.contains('\0') || e.path.split('/').any(|part| matches!(part, "" | "." | "..")) {
                return refuse("Chemin de fichier invalide");
            }
        }
        Ok(())
    }
}

/// Chemins relatifs à créer sur ce PC, un par élément. Windows refuse certains
/// noms permis ailleurs et confond majuscules et minuscules.
pub fn local_paths(entries: &[Entry], windows: bool) -> Vec<PathBuf> {
    let mut taken = HashSet::new();
    entries
        .iter()
        .map(|e| {
            let mut parts: Vec<String> =
                e.path.split('/').map(|p| if windows { windows_name(p) } else { p.to_owned() }).collect();
            let name = parts.pop().unwrap_or_default();
            let parent: PathBuf = parts.iter().collect();
            let key = |name: &str| {
                let path = parent.join(name).to_string_lossy().into_owned();
                if windows { path.to_lowercase() } else { path }
            };
            let name = if e.folder { name } else { free_name(&name, |n| taken.contains(&key(n))) };
            taken.insert(key(&name));
            parent.join(name)
        })
        .collect()
}

fn windows_name(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim_end_matches([' ', '.']);
    let stem = clean.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    if clean.is_empty() || device { format!("_{clean}") } else { clean.to_owned() }
}

/// « photo.jpg » devient « photo (2).jpg » si le nom est pris.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| format!("{stem} ({n}){extension}")).find(|n| !taken(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> Entry {
        Entry { path: path.into(), size: 1, modified_ms: 0, folder: false }
    }

    #[test]
    fn refuse_les_chemins_qui_sortent_du_dossier() {
        let offer = |path: &str| Offer { id: Uuid::now_v7().to_string(), entries: vec![entry(path)], forced: false };
        for bad in ["../secret", "/etc/passwd", "a/../../b", "", "a//b", "."] {
            assert!(offer(bad).check().is_err(), "{bad}");
        }
        assert!(offer("dossier/été.txt").check().is_ok());
        assert!(Offer { id: "../x".into(), ..offer("a") }.check().is_err());
    }

    #[test]
    fn adapte_les_noms_a_windows() {
        let entries = ["a:b.txt", "a?b.txt", "CON.txt", "Notes.md", "notes.md", "fin. ", "C:\\x"].map(entry);
        let names: Vec<_> = local_paths(&entries, true).iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a_b.txt", "a_b (2).txt", "_CON.txt", "Notes.md", "notes (2).md", "fin", "C__x"]);
        assert_eq!(local_paths(&entries, false)[0], PathBuf::from("a:b.txt"));
    }
}
