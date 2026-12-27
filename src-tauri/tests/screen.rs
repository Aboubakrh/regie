//! Enregistrement d'écran avec un faux écran, puis sur un écran virtuel.
//! REGIE_TEST_SCREEN choisit l'écran X11 virtuel ; sans lui, ce test ne filme rien.
mod common;

use std::{
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use common::{Pc, make, pc, wait_for};
use regie_lib::{
    application::{
        capture::{Captures, Request, Step},
        ports::{Screen, ScreenChoice},
    },
    domain::{
        entity::Kind,
        error::{Error, Result},
    },
    infrastructure::screen::{Monitor, SystemScreen},
};
use serde_json::{Value, json};

/// Rend toujours le même fichier. La source « refus » imite un partage refusé.
struct FakeScreen(std::path::PathBuf);

impl Screen for FakeScreen {
    fn choice(&self) -> ScreenChoice {
        ScreenChoice { asked_by_system: true, sources: vec![] }
    }
    fn record(
        &self,
        source: &str,
        _: Option<&str>,
        target: &Path,
        stop: &AtomicBool,
        ready: &dyn Fn(),
        started: &dyn Fn(),
    ) -> Result<()> {
        if source == "refus" {
            return Err(Error::Cancelled);
        }
        ready();
        started();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
        }
        std::fs::copy(&self.0, target).unwrap();
        Ok(())
    }
}

fn save(pc: &Pc, kind: Kind, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, None, fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn ask(content: &str, scene: Option<&str>, source: &str, sound: Option<&str>) -> Request {
    Request {
        content_id: content.into(),
        scene_id: scene.map(Into::into),
        source: source.into(),
        sound: sound.map(Into::into),
        hide: true,
    }
}

#[test]
fn l_ecran_enregistre_rejoint_le_montage() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, json!({"title": "Code"}));
    let first = save(&pc, Kind::Scene, json!({"title": "Plan", "contentId": content, "position": 1, "durationMs": 9_000}));
    let file = make(pc.dir.path(), "f.mp4", &["-f", "lavfi", "-i", "testsrc=s=640x360:d=1", "-pix_fmt", "yuv420p"]);
    let hidden: Arc<Mutex<Vec<bool>>> = Arc::default();
    let sink = hidden.clone();
    let hide = move |h| sink.lock().unwrap().push(h);
    let captures = Captures::new(Arc::new(FakeScreen(file)), pc.vault.clone(), pc.studio.clone(), hide, |_| {});
    let run = |scene: Option<&str>, end: &dyn Fn()| {
        captures.start(ask(&content, scene, "", None)).unwrap();
        wait_for("enregistrement", || captures.state().step == Step::Recording);
        assert!(captures.start(ask(&content, None, "", None)).is_err());
        end();
        wait_for("rangement", || captures.state().step == Step::Idle);
        captures.state()
    };
    let done = run(Some(&first), &|| captures.finish());
    assert_eq!((done.scene_id.as_deref(), done.title.as_deref()), (Some(first.as_str()), Some("Écran 1.mp4")));
    assert_eq!(*hidden.lock().unwrap(), [true, false]);
    // Sans plan choisi, un nouveau se place à la fin.
    assert_eq!(run(None, &|| captures.finish()).title.as_deref(), Some("Écran 2.mp4"));
    assert!(run(None, &|| captures.discard()).asset_id.is_none());
    captures.start(ask(&content, None, "refus", None)).unwrap();
    wait_for("refus", || captures.state().step == Step::Idle);
    assert!(captures.state().error.is_none());

    let scenes = pc.workspace.list(Kind::Scene).unwrap();
    assert_eq!(scenes.len(), 2);
    assert!(scenes.iter().all(|s| s["fit"] == "blur" && s["durationMs"].as_u64().unwrap() < 1_200), "{scenes:?}");
    assert!(scenes.iter().any(|s| s["position"] == 2.0));
}

/// Un vrai enregistrement, en temps réel, sur l'écran donné par l'environnement.
#[test]
#[ignore = "demande un écran virtuel : REGIE_TEST_SCREEN"]
fn un_vrai_ecran_donne_une_video_exacte() {
    let Ok(source) = std::env::var("REGIE_TEST_SCREEN") else { return };
    let sound = std::env::var("REGIE_TEST_SOUND").ok();
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ecran.mp4");
    let screen = SystemScreen::new(|| vec![Monitor { name: "Essai".into(), x: 0, y: 0, width: 640, height: 360 }]);
    let stop = AtomicBool::new(false);
    let since = Mutex::new(None);
    thread::scope(|scope| {
        scope.spawn(|| {
            wait_for("image", || since.lock().unwrap().is_some());
            thread::sleep(Duration::from_secs(4));
            stop.store(true, Ordering::Relaxed);
        });
        let started = || *since.lock().unwrap() = Some(std::time::Instant::now());
        let done = screen.record(&source, sound.as_deref(), &target, &stop, &|| {}, &started);
        // Libère le minuteur si rien n'a démarré.
        since.lock().unwrap().get_or_insert_with(std::time::Instant::now);
        done.unwrap();
    });
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,width,height,nb_frames,duration,start_time", "-of", "csv=p=0"])
        .arg(&target)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    println!("{text}");
    assert_eq!(text.lines().count(), 1 + usize::from(sound.is_some()), "{text}");
    for line in text.lines() {
        let seconds: Vec<f64> = line.split(',').filter_map(|f| f.parse().ok()).collect();
        assert!(seconds.iter().any(|s| (3.5..7.0).contains(s)), "{text}");
    }
    if let Some(copy) = std::env::var_os("REGIE_TEST_KEEP") {
        std::fs::copy(target, copy).unwrap();
    }
}
