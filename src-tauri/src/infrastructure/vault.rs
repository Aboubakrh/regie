//! Fichiers rangés par empreinte : deux copies identiques n'occupent qu'une
//! place, et un fichier reçu de l'autre PC est vérifié avant usage.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    application::ports::{MediaVault, Preview, Stored},
    domain::error::{Error, Result},
};

const TRASH_LIFETIME: Duration = Duration::from_secs(30 * 24 * 3600);
const TREATED_KEPT: usize = 4;
const BUFFER: usize = 1024 * 1024;

pub struct FileVault {
    root: PathBuf,
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

/// Les empreintes viennent aussi du réseau : seul ce format devient un chemin.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash_into(source: &mut impl Read, mut target: Option<&mut File>) -> Result<Stored> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; BUFFER];
    let mut size = 0;
    loop {
        let n = source.read(&mut buffer).map_err(failed)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        if let Some(file) = target.as_mut() {
            file.write_all(&buffer[..n]).map_err(failed)?;
        }
        size += n as u64;
    }
    let hash = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Stored { hash, size })
}

impl FileVault {
    pub fn open(root: PathBuf) -> Result<Self> {
        for dir in ["fichiers", "partiels", "apercus", "corbeille", "temporaire"] {
            fs::create_dir_all(root.join(dir)).map_err(failed)?;
        }
        // Restes d'un arrêt brutal.
        for entry in fs::read_dir(root.join("temporaire")).map_err(failed)?.flatten() {
            let _ = fs::remove_file(entry.path());
        }
        Ok(Self { root })
    }

    fn file(&self, hash: &str) -> PathBuf {
        self.root.join("fichiers").join(hash)
    }

    fn partial(&self, hash: &str) -> PathBuf {
        self.root.join("partiels").join(hash)
    }

    fn trashed(&self, hash: &str) -> PathBuf {
        self.root.join("corbeille").join(hash)
    }
}

/// Range un fichier vérifié sous son empreinte. Windows refuse de remplacer un
/// fichier qu'un autre programme lit : s'il est déjà là, son contenu est le même.
fn settle(from: &Path, to: &Path) -> Result<()> {
    let Err(refused) = fs::rename(from, to) else { return Ok(()) };
    let size = |path: &Path| fs::metadata(path).map(|m| m.len()).ok();
    let same = size(to).is_some() && size(to) == size(from);
    let _ = fs::remove_file(from);
    if same { Ok(()) } else { Err(failed(refused)) }
}

impl MediaVault for FileVault {
    fn store(&self, source: &Path) -> Result<Stored> {
        let temporary = self.temporary(&Uuid::now_v7().to_string());
        let mut copy = File::create(&temporary).map_err(failed)?;
        let stored = File::open(source).map_err(failed).and_then(|mut f| hash_into(&mut f, Some(&mut copy)));
        drop(copy);
        match stored {
            Ok(stored) => {
                settle(&temporary, &self.file(&stored.hash))?;
                Ok(stored)
            }
            Err(e) => {
                let _ = fs::remove_file(&temporary);
                Err(e)
            }
        }
    }

    fn path(&self, hash: &str) -> Option<PathBuf> {
        if !is_hash(hash) {
            return None;
        }
        let path = self.file(hash);
        if !path.exists() && self.trashed(hash).exists() {
            let _ = fs::rename(self.trashed(hash), &path);
        }
        path.exists().then_some(path)
    }

    fn hashes(&self) -> Result<Vec<String>> {
        let entries = fs::read_dir(self.root.join("fichiers")).map_err(failed)?;
        Ok(entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
    }

    fn used_bytes(&self) -> u64 {
        fs::read_dir(self.root.join("fichiers"))
            .map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
            .unwrap_or(0)
    }

    fn sweep(&self, in_use: &[String]) -> Result<()> {
        for hash in self.hashes()?.into_iter().filter(|h| !in_use.contains(h)) {
            let trashed = self.trashed(&hash);
            if fs::rename(self.file(&hash), &trashed).is_ok()
                && let Ok(file) = OpenOptions::new().append(true).open(&trashed)
            {
                let _ = file.set_modified(SystemTime::now());
            }
        }
        for entry in fs::read_dir(self.root.join("corbeille")).map_err(failed)?.flatten() {
            let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
            if age.is_some_and(|a| a > TRASH_LIFETIME) {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(())
    }

    fn temporary(&self, name: &str) -> PathBuf {
        self.root.join("temporaire").join(name)
    }

    fn partial_size(&self, hash: &str) -> u64 {
        if is_hash(hash) { fs::metadata(self.partial(hash)).map(|m| m.len()).unwrap_or(0) } else { 0 }
    }

    fn open_partial(&self, hash: &str) -> Result<File> {
        if !is_hash(hash) {
            return Err(Error::Rejected);
        }
        OpenOptions::new().create(true).append(true).open(self.partial(hash)).map_err(failed)
    }

    fn accept_partial(&self, hash: &str) -> Result<()> {
        if !is_hash(hash) {
            return Err(Error::Rejected);
        }
        let partial = self.partial(hash);
        let actual = hash_into(&mut File::open(&partial).map_err(failed)?, None)?.hash;
        if actual != hash {
            let _ = fs::remove_file(&partial);
            return Err(Error::File("fichier reçu abîmé, il sera redemandé".into()));
        }
        settle(&partial, &self.file(hash))
    }

    fn preview(&self, hash: &str, preview: Preview) -> PathBuf {
        let ext = match preview {
            Preview::Poster => "jpg",
            Preview::Proxy => "mp4",
            Preview::Waveform => "wave",
        };
        let name = if is_hash(hash) { hash } else { "invalide" };
        self.root.join("apercus").join(format!("{name}.{ext}"))
    }

    fn treated(&self, hash: &str, key: &str) -> PathBuf {
        let safe = is_hash(hash) && !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        let name = if safe { format!("{hash}.{key}") } else { "invalide".into() };
        self.root.join("apercus").join(format!("{name}.wav"))
    }

    fn strip(&self, hash: &str, key: &str) -> PathBuf {
        let safe = is_hash(hash) && !key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
        let name = if safe { format!("{hash}.{key}") } else { "invalide".into() };
        self.root.join("apercus").join(format!("{name}.png"))
    }

    fn moment(&self, hash: &str, at_ms: u64) -> PathBuf {
        let name = if is_hash(hash) { format!("{hash}.{at_ms}") } else { "invalide".into() };
        self.root.join("apercus").join(format!("{name}.jpg"))
    }

    fn trim_treated(&self, hash: &str) {
        let Ok(entries) = fs::read_dir(self.root.join("apercus")) else {
            return;
        };
        let mut made: Vec<_> = entries
            .flatten()
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(hash) && n.ends_with(".wav")))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        made.sort_unstable_by(|a, b| b.cmp(a));
        for (_, path) in made.into_iter().skip(TREATED_KEPT) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empêche de remplacer le fichier, comme un lecteur vidéo ouvert sous Windows.
    #[cfg(windows)]
    fn hold(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        OpenOptions::new().read(true).share_mode(1).open(path).unwrap()
    }

    #[cfg(unix)]
    fn hold(path: &Path) -> File {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o555)).unwrap();
        File::open(path).unwrap()
    }

    #[test]
    fn un_fichier_deja_range_et_en_cours_de_lecture_ne_bloque_pas() {
        let dir = tempfile::tempdir().unwrap();
        let vault = FileVault::open(dir.path().join("medias")).unwrap();
        let source = dir.path().join("son.mp3");
        fs::write(&source, "le même son").unwrap();
        let first = vault.store(&source).unwrap();
        let reader = hold(&vault.path(&first.hash).unwrap());
        assert_eq!(vault.store(&source).map(|s| s.hash).unwrap(), first.hash);
        fs::write(&source, "un autre son").unwrap();
        if cfg!(unix) {
            assert!(vault.store(&source).is_err());
        }
        assert_eq!(fs::read_dir(dir.path().join("medias/temporaire")).unwrap().count(), 0);
        drop(reader);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.path().join("medias/fichiers"), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}
