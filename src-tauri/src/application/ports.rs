use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use serde::{Deserialize, Serialize};

use crate::domain::{
    attention::Change,
    clock::Clock,
    console::Loudness,
    entity::{Aspect, Category, Kind},
    error::Result,
    montage::{Montage, Template},
    online::{Page, Query},
    peer::{Device, Peer},
    record::Record,
    settings::Settings,
    transcript::Word,
    transfer::{Entry, Transfer},
    transition::Blend,
    voice::{Span, Treatment},
};

/// Modifications à transmettre et position atteinte dans le journal.
pub struct Changes {
    pub records: Vec<Record>,
    pub head: i64,
}

pub trait RecordStore: Send + Sync {
    fn list(&self, kind: Kind) -> Result<Vec<Record>>;
    fn get(&self, kind: Kind, id: &str) -> Result<Option<Record>>;
    fn latest_clock(&self) -> Result<Option<Clock>>;
    /// Fusionne en une transaction et renvoie le nombre d'éléments modifiés.
    fn merge(&self, records: Vec<Record>) -> Result<usize>;
    fn changes_since(&self, cursor: i64) -> Result<Changes>;
}

pub trait PeerStore: Send + Sync {
    fn device(&self) -> Result<Device>;
    fn rename_device(&self, name: &str) -> Result<()>;
    fn peers(&self) -> Result<Vec<Peer>>;
    fn save_peer(&self, peer: &Peer) -> Result<()>;
    fn mark_synced(&self, id: &str, cursor: i64, address: Option<&str>) -> Result<()>;
    fn set_peer_shares(&self, id: &str, shares: bool) -> Result<()>;
    fn remove_peer(&self, id: &str) -> Result<()>;
}

/// Empreinte d'un fichier déjà traité dans un dossier surveillé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileStamp {
    pub size: u64,
    pub modified_ms: i64,
}

/// État propre à ce PC, jamais synchronisé.
pub trait LocalStore: Send + Sync {
    fn folders(&self) -> Result<Vec<(String, PathBuf)>>;
    fn set_folder(&self, content_id: &str, path: &Path) -> Result<()>;
    fn stamp(&self, path: &Path) -> Result<Option<FileStamp>>;
    fn set_stamp(&self, path: &Path, stamp: FileStamp) -> Result<()>;
}

/// Transferts entre PC, chacun gardant sa propre liste.
pub trait TransferStore: Send + Sync {
    fn transfers(&self) -> Result<Vec<Transfer>>;
    fn transfer(&self, id: &str) -> Result<Option<Transfer>>;
    fn manifest(&self, id: &str) -> Result<Vec<Entry>>;
    /// `None` garde la liste de fichiers déjà enregistrée.
    fn save_transfer(&self, transfer: &Transfer, manifest: Option<&[Entry]>) -> Result<()>;
    fn remove_transfer(&self, id: &str) -> Result<()>;
}

pub trait Store: RecordStore + PeerStore + LocalStore + TransferStore {}
impl<T: RecordStore + PeerStore + LocalStore + TransferStore> Store for T {}

/// Coffre de fichiers rangés par empreinte SHA-256.
pub trait MediaVault: Send + Sync {
    fn store(&self, source: &Path) -> Result<Stored>;
    fn path(&self, hash: &str) -> Option<PathBuf>;
    fn hashes(&self) -> Result<Vec<String>>;
    fn used_bytes(&self) -> u64;
    /// Met à la corbeille ce qui n'est plus utilisé, puis la vide après un délai.
    fn sweep(&self, in_use: &[String]) -> Result<()>;
    /// Fichier temporaire à l'intérieur du coffre.
    fn temporary(&self, name: &str) -> PathBuf;

    /// Taille déjà reçue d'un fichier incomplet.
    fn partial_size(&self, hash: &str) -> u64;
    fn open_partial(&self, hash: &str) -> Result<File>;
    /// Vérifie l'empreinte avant d'accepter le fichier reçu.
    fn accept_partial(&self, hash: &str) -> Result<()>;

    fn preview(&self, hash: &str, preview: Preview) -> PathBuf;
    /// Voix traitée, nommée d'après ses réglages.
    fn treated(&self, hash: &str, key: &str) -> PathBuf;
    /// Images d'un modèle de transition, pour le jouer dans l'atelier.
    fn strip(&self, hash: &str, key: &str) -> PathBuf;
    /// Petite image d'une vidéo à cet instant, pour la ligne de temps.
    fn moment(&self, hash: &str, at_ms: u64) -> PathBuf;
    /// Ne garde que les derniers essais de réglage d'un fichier.
    fn trim_treated(&self, hash: &str);
}

pub struct Stored {
    pub hash: String,
    pub size: u64,
}

/// Fichiers dérivés, recréés au besoin.
#[derive(Clone, Copy)]
pub enum Preview {
    Poster,
    /// Vidéo légère, fluide à lire et à parcourir.
    Proxy,
    Waveform,
}

#[derive(Debug, Default, Clone)]
pub struct MediaInfo {
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
}

pub type OnProgress<'a> = &'a (dyn Fn(f64) + Sync);

pub trait MediaTools: Send + Sync {
    fn available(&self) -> bool;
    fn probe(&self, path: &Path, category: Category) -> Result<MediaInfo>;
    fn poster(&self, source: &Path, at_ms: u64, target: &Path) -> Result<()>;
    /// Toute petite image d'une version légère.
    fn moment(&self, proxy: &Path, at_ms: u64, target: &Path) -> Result<()>;
    fn proxy(&self, source: &Path, duration_ms: u64, target: &Path, progress: OnProgress) -> Result<()>;
    /// Niveaux sonores de 0 à 255, `WAVE_RATE` par seconde.
    fn waveform(&self, source: &Path, target: &Path) -> Result<()>;
    /// Son en mono, de -1 à 1.
    fn samples(&self, source: &Path, rate: usize) -> Result<Vec<f32>>;
    fn treat(&self, source: &Path, treatment: &Treatment, target: &Path) -> Result<()>;
    /// Ne garde que ces passages, mis bout à bout.
    fn keep(&self, source: &Path, spans: &[Span], target: &Path) -> Result<()>;
    /// Devine comment poser un modèle de transition.
    fn inspect(&self, source: &Path, still: bool) -> Result<Blend>;
    /// Dessine les vingt-quatre étapes d'un modèle dans une seule image : six par ligne.
    fn strip(&self, template: &Template, aspect: Aspect, target: &Path) -> Result<()>;
    /// Où l'image change, au fil d'un passage. Les instants comptent depuis `from_ms`.
    fn changes(
        &self,
        source: &Path,
        size: (u32, u32),
        from_ms: u64,
        length_ms: u64,
        progress: OnProgress,
    ) -> Result<Vec<(u64, Change)>>;
    /// Milieu du visage au fil d'un passage, quand il est visible.
    fn faces(
        &self,
        source: &Path,
        size: (u32, u32),
        from_ms: u64,
        length_ms: u64,
        progress: OnProgress,
    ) -> Result<Vec<(u64, Option<(f64, f64)>)>>;
    /// Images d'un GIF rangées en grille, `FRAME_COLUMNS` par ligne.
    fn frames(&self, source: &Path, duration_ms: u64, target: &Path) -> Result<()>;
    /// Volume perçu du mélange complet. `near` : endroit des fichiers temporaires.
    fn loudness(&self, montage: &Montage, near: &Path) -> Result<Loudness>;
    /// `live` reçoit l'image en cours d'assemblage.
    fn render(
        &self,
        montage: &Montage,
        target: &Path,
        live: &Path,
        cancel: &AtomicBool,
        progress: OnProgress,
    ) -> Result<()>;
}

pub const WAVE_RATE: usize = 25;
pub const MIC_RATE: u32 = 48_000;

#[derive(Debug, Clone, Serialize)]
pub struct Input {
    pub id: String,
    pub name: String,
}

pub type OnSamples<'a> = &'a mut dyn FnMut(&[i16]) -> Result<()>;

pub trait Microphone: Send + Sync {
    /// Le micro par défaut vient en premier.
    fn inputs(&self) -> Result<Vec<Input>>;
    /// Transmet le son en mono jusqu'à ce que `stop` passe à vrai.
    fn listen(&self, input: &str, stop: &Arc<AtomicBool>, heard: OnSamples) -> Result<()>;
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenChoice {
    /// Le bureau affiche sa propre fenêtre pour choisir quoi filmer.
    pub asked_by_system: bool,
    pub sources: Vec<Input>,
}

pub trait Screen: Send + Sync {
    fn choice(&self) -> ScreenChoice;
    /// Filme jusqu'à ce que `stop` passe à vrai. `ready` est appelé juste avant la
    /// première image, `started` juste après. `sound` est un micro, enregistré avec l'image.
    fn record(
        &self,
        source: &str,
        sound: Option<&str>,
        target: &Path,
        stop: &AtomicBool,
        ready: &dyn Fn(),
        started: &dyn Fn(),
    ) -> Result<()>;
}

/// Ce que Régie sait du téléphone.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum PhoneLink {
    Searching,
    Absent,
    /// Le téléphone attend que l'on accepte ce PC.
    Unauthorized,
    /// Linux refuse l'accès USB.
    Forbidden,
    NoTool,
    /// Déjà relié par Wi-Fi, mais introuvable sur le réseau.
    Away {
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    Ready {
        /// Adresse de la liaison en cours : elle change entre le câble et le Wi-Fi.
        serial: String,
        /// Le téléphone lui-même, quelle que soit la liaison.
        id: String,
        name: String,
        /// La liaison en cours passe par le Wi-Fi.
        wireless: bool,
        /// Le câble peut être retiré : le Wi-Fi prend la suite.
        cable_free: bool,
    },
}

/// Vidéo enregistrée par l'appareil photo du téléphone.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    pub size: u64,
}

pub trait Phone: Send + Sync {
    fn link(&self) -> PhoneLink;
    fn open_camera(&self, serial: &str) -> Result<()>;
    /// Lance ou arrête l'enregistrement, comme le bouton du téléphone.
    fn shutter(&self, serial: &str) -> Result<()>;
    fn tap(&self, serial: &str, x: f64, y: f64, landscape: bool) -> Result<()>;
    fn clips(&self, serial: &str) -> Result<Vec<Clip>>;
    fn copy(&self, serial: &str, clip: &Clip, target: &Path, cancel: &AtomicBool, progress: OnProgress) -> Result<()>;
    /// Transmet l'écran du téléphone en images JPEG, jusqu'à la fin de la diffusion.
    fn watch(&self, serial: &str, ended: &AtomicBool, seen: &mut dyn FnMut(Vec<u8>)) -> Result<()>;
    /// Passe la liaison par le Wi-Fi, pour libérer le port USB.
    fn free_cable(&self, serial: &str) -> Result<()>;
    /// Ferme la liaison par Wi-Fi et l'oublie.
    fn forget(&self) -> Result<()>;
    fn release(&self);
}

pub trait Transcriber: Send + Sync {
    /// Écoute chaque passage. Sans langue imposée, choisit parmi `languages`, ou parmi toutes.
    #[allow(clippy::too_many_arguments)]
    fn transcribe(
        &self,
        model: &Path,
        samples: &[f32],
        passages: &[Span],
        languages: &[String],
        hint: &str,
        cancel: &Arc<AtomicBool>,
        progress: OnProgress,
    ) -> Result<Vec<Word>>;
}

pub trait ModelSource: Send + Sync {
    fn size(&self) -> u64;
    fn fetch(&self, target: &Path, cancel: &AtomicBool, progress: OnProgress) -> Result<()>;
}

/// Fichier attendu, et octets déjà reçus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Need {
    pub hash: String,
    pub offset: u64,
}

/// Ce que la synchronisation demande au studio pour échanger des fichiers.
pub trait MediaExchange: Send + Sync {
    /// Réserve les fichiers manquants, pour ne pas les recevoir deux fois.
    fn claim_missing(&self) -> Vec<Need>;
    fn release(&self, needs: &[Need]);
    fn open(&self, hash: &str) -> Option<File>;
    fn open_partial(&self, hash: &str) -> Result<File>;
    fn received(&self, hash: &str, progress: f64);
    fn complete(&self, hash: &str) -> Result<()>;
}

/// Bibliothèques gratuites sur Internet.
pub trait OnlineCatalog: Send + Sync {
    fn search(&self, query: &Query, access: &Settings) -> Result<Page>;
    /// Écrit le fichier dans `target`, sans dépasser `limit` octets.
    fn download(&self, url: &str, limit: u64, target: &Path) -> Result<()>;
    /// Demande un accès gratuit : identifiant, puis secret.
    fn register(&self, email: &str) -> Result<(String, String)>;
}
