//! Une instance complète de Régie, sans fenêtre, dans un dossier temporaire.
#![allow(dead_code)]
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use regie_lib::{
    application::{
        jobs::Jobs,
        online::Finder,
        ports::{MediaVault, Store},
        preferences::Preferences,
        studio::{Notice, Studio},
        transfers::Transfers,
        workspace::Workspace,
    },
    infrastructure::{
        ffmpeg::Ffmpeg,
        inbox::Inbox,
        media_server::{Files, MediaServer},
        sqlite::SqliteStore,
        sync_engine::SyncEngine,
        vault::FileVault,
        web::Web,
    },
};
use tempfile::TempDir;

pub struct Pc {
    pub workspace: Arc<Workspace>,
    pub engine: Arc<SyncEngine>,
    pub studio: Arc<Studio>,
    pub transfers: Arc<Transfers>,
    pub preferences: Arc<Preferences>,
    pub vault: Arc<dyn MediaVault>,
    pub server: MediaServer,
    pub files: Files,
    pub address: String,
    pub messages: Arc<Mutex<Vec<String>>>,
    pub dir: TempDir,
}

pub fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let store: Arc<dyn Store> = Arc::new(SqliteStore::open(&dir.path().join("regie.db"), name).unwrap());
    let workspace = Arc::new(Workspace::new(store.clone()));
    let vault: Arc<dyn MediaVault> = Arc::new(FileVault::open(dir.path().join("medias")).unwrap());
    let preferences = Arc::new(Preferences::open(
        dir.path().join("reglages.json"),
        dir.path().join("recus"),
        dir.path().join("projets"),
    ));
    let messages: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = messages.clone();
    let studio = Studio::start(
        workspace.clone(),
        store.clone(),
        vault.clone(),
        Arc::new(Ffmpeg::detect()),
        Arc::new(Jobs::new(|| {})),
        preferences.clone(),
        move |notice| {
            if let Notice::Message(text) = notice {
                sink.lock().unwrap().push(text);
            }
        },
    )
    .unwrap();
    Inbox::start(store.clone(), studio.clone());
    // Aucun essai ne sort sur Internet : ces adresses ne mènent nulle part.
    let catalog = Arc::new(Web::at("http://127.0.0.1:9", "http://127.0.0.1:9", false));
    let finder =
        Arc::new(Finder::new(studio.clone(), preferences.clone(), catalog, dir.path().join("recherches")).unwrap());
    let files = Files { vault: vault.clone(), studio: studio.clone(), finder };
    let server = MediaServer::start(files.clone()).unwrap();
    let transfers = Transfers::new(store.clone(), preferences.clone(), |_| {});
    let engine = SyncEngine::start(store, studio.clone(), transfers.clone(), |_| {}).unwrap();
    let status = serde_json::to_value(engine.status().unwrap()).unwrap();
    let port = status["address"].as_str().unwrap().rsplit(':').next().unwrap().to_owned();
    Pc {
        workspace,
        engine,
        studio,
        transfers,
        preferences,
        vault,
        server,
        files,
        address: format!("127.0.0.1:{port}"),
        messages,
        dir,
    }
}

pub fn paired() -> (Pc, Pc) {
    let (a, b) = (pc("Linux"), pc("Windows"));
    link(&a, &b, true);
    (a, b)
}

/// `b` affiche le code, `a` le saisit et choisit de partager ou non.
pub fn link(a: &Pc, b: &Pc, shares: bool) {
    let code = b.engine.open_pairing(true);
    a.engine.pair(&b.address, &code, shares).unwrap();
}

pub fn id_of(pc: &Pc) -> String {
    serde_json::to_value(pc.engine.status().unwrap()).unwrap()["device"]["id"].as_str().unwrap().to_owned()
}

/// Large : un PC qui chauffe peut assembler dix fois plus lentement.
pub fn wait_for(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(90), "trop long : {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Fabrique un petit fichier avec ffmpeg.
pub fn make(dir: &Path, name: &str, args: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .arg(&path)
        .status()
        .expect("ces tests ont besoin de ffmpeg");
    assert!(status.success());
    path
}
