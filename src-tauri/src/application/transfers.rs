//! Envoi direct de fichiers et de dossiers vers un PC associé, sans passer par
//! la bibliothèque des vidéos. Un transfert survit à une coupure et à un arrêt.
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

use chrono::Utc;
use serde::Serialize;
use uuid::Uuid;

use super::{ports::Store, preferences::Preferences};
use crate::domain::{
    error::{Error, Result},
    peer::Device,
    transfer::{
        Direction, Entry, MAX_ENTRIES, Offer, Reply, Root, Transfer, TransferState, free_name, local_paths,
    },
};

/// Dossiers de réception en cours, à côté des fichiers terminés : le rangement
/// final est un simple changement de nom, même pour un très gros fichier.
const PARTIAL_PREFIX: &str = ".regie-recu-";
const REFRESH: Duration = Duration::from_millis(400);
/// Marge sous la taille maximale d'un message du canal.
const MAX_OFFER_BYTES: usize = 48 * 1024 * 1024;

pub enum Notice {
    Changed,
    Message(String),
}

/// Transfert réservé par une connexion.
struct Live {
    cancel: Arc<AtomicBool>,
    /// Octets présents sur l'autre PC. `None` tant qu'il n'a pas répondu.
    done: Option<u64>,
    speed: f64,
    mark: (Instant, u64),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferView {
    #[serde(flatten)]
    transfer: Transfer,
    active: bool,
    done: u64,
    bytes_per_second: f64,
}

pub struct Transfers {
    store: Arc<dyn Store>,
    preferences: Arc<Preferences>,
    live: Mutex<HashMap<String, Live>>,
    changed: Condvar,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
}

pub enum Admission {
    Accepted(Reception),
    Answer(Reply),
}

fn failed(e: io::Error) -> Error {
    Error::File(match e.kind() {
        io::ErrorKind::StorageFull => "plus assez de place sur le disque".into(),
        io::ErrorKind::PermissionDenied => "accès refusé".into(),
        io::ErrorKind::NotFound => "fichier introuvable".into(),
        _ => e.to_string(),
    })
}

fn about(path: &Path, e: Error) -> Error {
    let reason = e.to_string();
    let reason = reason.strip_prefix("Fichier : ").unwrap_or(&reason);
    Error::File(format!("{} : {reason}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy()))
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    let since = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |d| d.as_millis() as i64)
}

/// Parcourt un fichier ou un dossier. Les liens symboliques sont ignorés : ils
/// pourraient boucler ou sortir du dossier choisi.
fn scan(path: &Path, name: String, entries: &mut Vec<Entry>) -> Result<()> {
    if entries.len() >= MAX_ENTRIES {
        return Err(Error::Invalid(format!("Plus de {MAX_ENTRIES} fichiers : regroupe-les d'abord dans une archive")));
    }
    let meta = fs::metadata(path).map_err(|e| about(path, failed(e)))?;
    let modified = modified_ms(&meta);
    if meta.is_file() {
        entries.push(Entry { path: name, size: meta.len(), modified_ms: modified, folder: false });
        return Ok(());
    }
    if !meta.is_dir() {
        return Ok(());
    }
    entries.push(Entry { path: name.clone(), size: 0, modified_ms: modified, folder: true });
    for child in fs::read_dir(path).map_err(|e| about(path, failed(e)))? {
        let child = child.map_err(failed)?;
        let kind = child.file_type().map_err(failed)?;
        let child_name = child.file_name();
        let child_name =
            child_name.to_str().ok_or_else(|| about(&child.path(), Error::File("nom illisible".into())))?;
        if !kind.is_symlink() && !child_name.starts_with(PARTIAL_PREFIX) {
            scan(&child.path(), format!("{name}/{child_name}"), entries)?;
        }
    }
    Ok(())
}

fn manifest_of(roots: &[Root]) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for root in roots {
        scan(&root.path, root.name.clone(), &mut entries)?;
    }
    if entries.is_empty() {
        return Err(Error::Invalid("Rien à envoyer".into()));
    }
    if entries.iter().map(|e| e.path.len() + 100).sum::<usize>() > MAX_OFFER_BYTES {
        return Err(Error::Invalid("Trop de fichiers : regroupe-les d'abord dans une archive".into()));
    }
    Ok(entries)
}

impl Transfers {
    pub fn new(
        store: Arc<dyn Store>,
        preferences: Arc<Preferences>,
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self { store, preferences, live: Mutex::default(), changed: Condvar::new(), notify: Box::new(notify) })
    }

    fn live(&self) -> MutexGuard<'_, HashMap<String, Live>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn partial_dir(&self, id: &str) -> PathBuf {
        self.preferences.received_dir().join(format!("{PARTIAL_PREFIX}{id}"))
    }

    /// Prévient l'écran et les connexions qui attendent du travail.
    fn announce(&self) {
        self.changed.notify_all();
        (self.notify)(Notice::Changed);
    }

    // Demandes de l'utilisateur

    /// Dossier de réception, créé au besoin.
    pub fn inbox(&self) -> Result<PathBuf> {
        let inbox = self.preferences.received_dir();
        fs::create_dir_all(&inbox).map_err(failed)?;
        Ok(inbox)
    }

    /// Avant de changer de dossier : une réception interrompue recommencera
    /// dans le nouveau, une réception en cours doit d'abord finir.
    pub fn leave_inbox(&self) -> Result<()> {
        let live = self.live();
        for t in self.store.transfers()? {
            if t.direction == Direction::Received && t.state == TransferState::Waiting {
                if live.contains_key(&t.id) {
                    return Err(Error::Invalid("Un fichier arrive en ce moment : change de dossier après".into()));
                }
                self.discard_partial(&t.id);
            }
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<TransferView>> {
        let live = self.live();
        let mut all: Vec<_> = self
            .store
            .transfers()?
            .into_iter()
            .map(|transfer| {
                let current = live.get(&transfer.id).filter(|_| transfer.state == TransferState::Waiting);
                TransferView {
                    active: current.is_some_and(|l| l.done.is_some()),
                    done: current.and_then(|l| l.done).unwrap_or(0),
                    bytes_per_second: current.map_or(0.0, |l| l.speed),
                    transfer,
                }
            })
            .collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.transfer.created_at));
        Ok(all)
    }

    pub fn send(&self, peer_id: &str, paths: &[PathBuf]) -> Result<()> {
        let peer = self.store.peers()?.into_iter().find(|p| p.device.id == peer_id).ok_or(Error::NotFound)?;
        let mut roots: Vec<Root> = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .ok_or_else(|| Error::Invalid("Choisis un dossier plutôt qu'un disque entier".into()))?
                .to_str()
                .ok_or_else(|| about(path, Error::File("nom illisible".into())))?;
            let name = free_name(name, |n| roots.iter().any(|r| r.name == n));
            roots.push(Root { name, path: path.clone() });
        }
        let entries = manifest_of(&roots)?;
        let transfer = Transfer::new(Uuid::now_v7().to_string(), peer.device, Direction::Sent, roots, &entries);
        let _live = self.live();
        self.store.save_transfer(&transfer, Some(&entries))?;
        drop(_live);
        self.announce();
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let live = self.live();
        let mut transfer = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if transfer.state != TransferState::Waiting {
            return Ok(());
        }
        transfer.state = TransferState::Cancelled;
        transfer.finished_at = Some(Utc::now());
        self.store.save_transfer(&transfer, None)?;
        match live.get(id) {
            // La connexion en cours s'arrête au prochain morceau, puis nettoie.
            Some(current) => current.cancel.store(true, Ordering::Release),
            None => self.discard_partial(id),
        }
        drop(live);
        self.announce();
        Ok(())
    }

    /// Relance un envoi échoué, refusé ou annulé, avec les fichiers actuels.
    pub fn retry(&self, id: &str) -> Result<()> {
        let mut transfer = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if transfer.direction == Direction::Received {
            return Err(Error::Invalid("Relance l'envoi depuis l'autre PC".into()));
        }
        let entries = manifest_of(&transfer.roots)?;
        let live = self.live();
        if live.contains_key(id) {
            return Err(Error::Invalid("Ce transfert se termine, réessaie dans un instant".into()));
        }
        transfer.files = entries.iter().filter(|e| !e.folder).count();
        transfer.size = entries.iter().map(|e| e.size).sum();
        transfer.state = TransferState::Waiting;
        transfer.error = None;
        transfer.finished_at = None;
        transfer.forced = true;
        self.store.save_transfer(&transfer, Some(&entries))?;
        drop(live);
        self.announce();
        Ok(())
    }

    /// Retire de la liste ce qui est terminé. Les fichiers ne sont pas touchés.
    pub fn clear_finished(&self) -> Result<()> {
        let live = self.live();
        for t in self.store.transfers()? {
            if t.state != TransferState::Waiting && !live.contains_key(&t.id) {
                self.store.remove_transfer(&t.id)?;
            }
        }
        drop(live);
        self.announce();
        Ok(())
    }

    /// Un PC dissocié ne recevra plus rien : ses transferts s'arrêtent.
    pub fn forget_peer(&self, peer_id: &str) -> Result<()> {
        for t in self.store.transfers()? {
            if t.peer.id == peer_id && t.state == TransferState::Waiting {
                self.cancel(&t.id)?;
            }
        }
        Ok(())
    }

    /// Où montrer ce transfert dans l'explorateur de fichiers.
    pub fn location(&self, id: &str) -> Result<PathBuf> {
        let transfer = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        let root = transfer.roots.into_iter().next().ok_or(Error::NotFound)?;
        if root.path.exists() { Ok(root.path) } else { Err(Error::Invalid("Ce fichier a été déplacé ou supprimé".into())) }
    }

    fn discard_partial(&self, id: &str) {
        let _ = fs::remove_dir_all(self.partial_dir(id));
    }

    // Côté réseau

    fn reserve(self: &Arc<Self>, live: &mut HashMap<String, Live>, id: &str) -> Lease {
        let cancel = Arc::new(AtomicBool::new(false));
        live.insert(id.into(), Live { cancel: cancel.clone(), done: None, speed: 0.0, mark: (Instant::now(), 0) });
        Lease { transfers: self.clone(), id: id.into(), cancel }
    }

    /// Réserve le prochain envoi pour ce PC, en attendant au plus `patience`.
    pub fn claim_for(self: &Arc<Self>, peer_id: &str, patience: Duration) -> Result<Option<Dispatch>> {
        let limit = Instant::now() + patience;
        let mut live = self.live();
        loop {
            let next = self
                .store
                .transfers()?
                .into_iter()
                .filter(|t| t.direction == Direction::Sent && t.state == TransferState::Waiting && t.peer.id == peer_id)
                .filter(|t| !live.contains_key(&t.id))
                .min_by_key(|t| t.created_at);
            if let Some(transfer) = next {
                let entries = self.store.manifest(&transfer.id)?;
                let offer = Offer { id: transfer.id.clone(), entries, forced: transfer.forced };
                return Ok(Some(Dispatch { lease: self.reserve(&mut live, &transfer.id), offer, roots: transfer.roots }));
            }
            let left = limit.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            live = self.changed.wait_timeout(live, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Décide d'une annonce venue d'un PC associé.
    pub fn accept(self: &Arc<Self>, peer: &Device, offer: Offer) -> Result<Admission> {
        offer.check()?;
        let mut live = self.live();
        if live.contains_key(&offer.id) {
            return Ok(Admission::Answer(Reply::Busy));
        }
        let known = self.store.transfer(&offer.id)?;
        if let Some(t) = &known {
            if t.direction == Direction::Sent || t.peer.id != peer.id {
                return Ok(Admission::Answer(Reply::Refused("Transfert inconnu".into())));
            }
            match t.state {
                TransferState::Done => return Ok(Admission::Answer(Reply::AlreadyDone)),
                TransferState::Failed | TransferState::Cancelled if !offer.forced => {
                    let reason = t.error.clone().unwrap_or_else(|| "Refusé sur l'autre PC".into());
                    return Ok(Admission::Answer(Reply::Refused(reason)));
                }
                _ => {}
            }
        }
        // On ne reprend que si l'annonce n'a pas changé d'un octet.
        if known.is_none() || self.store.manifest(&offer.id)? != offer.entries {
            self.discard_partial(&offer.id);
        }
        let dir = self.partial_dir(&offer.id);
        fs::create_dir_all(&dir).map_err(failed)?;

        let paths = local_paths(&offer.entries, cfg!(windows));
        let mut seen = HashSet::new();
        let roots = paths
            .iter()
            .filter_map(|p| p.iter().next().map(|n| n.to_string_lossy().into_owned()))
            .filter(|n| seen.insert(n.clone()))
            .map(|name| Root { path: dir.join(&name), name })
            .collect();
        let steps: Vec<Step> = offer
            .entries
            .iter()
            .zip(paths)
            .map(|(entry, path)| {
                let path = dir.join(path);
                let present = fs::metadata(&path).ok().filter(|m| m.is_file()).map_or(0, |m| m.len());
                Step { entry: entry.clone(), path, offset: if present <= entry.size { present } else { 0 } }
            })
            .collect();
        let mut transfer = Transfer::new(offer.id.clone(), peer.clone(), Direction::Received, roots, &offer.entries);
        if let Some(t) = known {
            transfer.created_at = t.created_at;
        }
        self.store.save_transfer(&transfer, Some(&offer.entries))?;
        let lease = self.reserve(&mut live, &offer.id);
        drop(live);
        lease.started(steps.iter().map(|s| s.offset).sum());
        Ok(Admission::Accepted(Reception { lease, steps }))
    }

    /// Enregistre l'issue. Une annulation déjà demandée n'est pas écrasée par un
    /// échec, mais un transfert arrivé en entier reste un transfert réussi.
    fn settle(&self, id: &str, state: TransferState, error: Option<String>, roots: Option<Vec<Root>>) -> Result<()> {
        let live = self.live();
        let Some(mut t) = self.store.transfer(id)? else { return Ok(()) };
        if t.state != TransferState::Waiting && state != TransferState::Done {
            return Ok(());
        }
        t.state = state;
        t.error = error;
        t.finished_at = Some(Utc::now());
        t.forced = false;
        if let Some(roots) = roots {
            t.roots = roots;
        }
        self.store.save_transfer(&t, Some(&[]))?;
        drop(live);
        let message = match (state, t.direction) {
            (TransferState::Done, Direction::Received) => Some(format!("Reçu de {} : {}", t.peer.name, t.title)),
            (TransferState::Done, Direction::Sent) => Some(format!("Envoyé à {} : {}", t.peer.name, t.title)),
            (TransferState::Failed, _) => Some(format!("Transfert arrêté, {} : {}", t.title, t.error.unwrap_or_default())),
            _ => None,
        };
        if let Some(text) = message {
            (self.notify)(Notice::Message(text));
        }
        self.announce();
        Ok(())
    }
}

/// Réservation d'un transfert, rendue même si la connexion tombe.
pub struct Lease {
    transfers: Arc<Transfers>,
    id: String,
    cancel: Arc<AtomicBool>,
}

impl Lease {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    /// L'autre PC a accepté, et possède déjà `done` octets.
    pub fn started(&self, done: u64) {
        let mut live = self.transfers.live();
        if let Some(l) = live.get_mut(&self.id) {
            l.done = Some(done);
            l.mark = (Instant::now(), done);
        }
        // Un nouveau refus devra être respecté.
        if let Ok(Some(mut t)) = self.transfers.store.transfer(&self.id)
            && t.forced
        {
            t.forced = false;
            let _ = self.transfers.store.save_transfer(&t, None);
        }
        drop(live);
        (self.transfers.notify)(Notice::Changed);
    }

    pub fn advance(&self, bytes: u64) {
        let mut live = self.transfers.live();
        let Some(l) = live.get_mut(&self.id) else { return };
        let done = l.done.unwrap_or(0) + bytes;
        l.done = Some(done);
        let elapsed = l.mark.0.elapsed();
        if elapsed < REFRESH {
            return;
        }
        let speed = (done - l.mark.1) as f64 / elapsed.as_secs_f64();
        l.speed = if l.speed == 0.0 { speed } else { l.speed * 0.7 + speed * 0.3 };
        l.mark = (Instant::now(), done);
        drop(live);
        (self.transfers.notify)(Notice::Changed);
    }

    pub fn settle(&self, state: TransferState, error: Option<String>) -> Result<()> {
        self.transfers.settle(&self.id, state, error, None)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.transfers.live().remove(&self.id);
        self.transfers.announce();
    }
}

/// Envoi prêt à partir.
pub struct Dispatch {
    pub lease: Lease,
    pub offer: Offer,
    roots: Vec<Root>,
}

impl Dispatch {
    /// Ouvre un élément, à condition qu'il soit resté tel qu'annoncé.
    pub fn open(&self, entry: &Entry) -> Result<fs::File> {
        let (root, rest) = entry.path.split_once('/').unwrap_or((&entry.path, ""));
        let root = self.roots.iter().find(|r| r.name == root).ok_or(Error::NotFound)?;
        let path = rest.split('/').filter(|p| !p.is_empty()).fold(root.path.clone(), |path, part| path.join(part));
        let file = fs::File::open(&path).map_err(|e| about(&path, failed(e)))?;
        Self::check(&file, entry)?;
        Ok(file)
    }

    pub fn check(file: &fs::File, entry: &Entry) -> Result<()> {
        let meta = file.metadata().map_err(failed)?;
        if meta.len() == entry.size && modified_ms(&meta) == entry.modified_ms {
            Ok(())
        } else {
            Err(Error::File(format!("{} a changé pendant l'envoi", entry.path)))
        }
    }
}

pub struct Step {
    pub entry: Entry,
    pub path: PathBuf,
    pub offset: u64,
}

/// Réception en cours, dans un dossier caché jusqu'à la fin.
pub struct Reception {
    pub lease: Lease,
    pub steps: Vec<Step>,
}

impl Reception {
    /// Tout est arrivé : les éléments prennent leur place, sans rien écraser.
    pub fn finish(&self) -> Result<()> {
        let transfers = &self.lease.transfers;
        let transfer = transfers.store.transfer(&self.lease.id)?.ok_or(Error::NotFound)?;
        let inbox = transfers.preferences.received_dir();
        let mut roots = Vec::new();
        for root in transfer.roots {
            let name = free_name(&root.name, |n| inbox.join(n).symlink_metadata().is_ok());
            let path = inbox.join(&name);
            fs::rename(&root.path, &path).map_err(failed)?;
            roots.push(Root { name, path });
        }
        transfers.discard_partial(&self.lease.id);
        transfers.settle(&self.lease.id, TransferState::Done, None, Some(roots))
    }

    /// Arrêt définitif. Une simple coupure, elle, garde ce qui est déjà reçu.
    pub fn abandon(&self, state: TransferState, error: Option<String>) {
        self.lease.transfers.discard_partial(&self.lease.id);
        let _ = self.lease.settle(state, error);
    }
}
