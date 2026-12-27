//! Tournage avec un faux téléphone. Nécessite ffmpeg.
mod common;

use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use common::{Pc, make, pc, wait_for};
use regie_lib::{
    application::{
        filming::{Filming, FilmingState},
        ports::{Clip, OnProgress, Phone, PhoneLink},
    },
    domain::{entity::Kind, error::Result},
};
use serde_json::{Value, json};

#[derive(Default)]
struct FakePhone {
    /// Nom et contenu des vidéos.
    clips: Mutex<Vec<(String, Vec<u8>)>>,
    released: AtomicBool,
    camera: AtomicBool,
    wireless: AtomicBool,
}

impl Phone for FakePhone {
    fn link(&self) -> PhoneLink {
        let wireless = self.wireless.load(Ordering::Relaxed);
        let serial = if wireless { "192.168.1.20:5555" } else { "essai" };
        PhoneLink::Ready { serial: serial.into(), id: "essai".into(), name: "Essai".into(), wireless, cable_free: wireless }
    }
    fn open_camera(&self, _: &str) -> Result<()> {
        self.camera.store(true, Ordering::Relaxed);
        Ok(())
    }
    fn shutter(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn tap(&self, _: &str, _: f64, _: f64, _: bool) -> Result<()> {
        Ok(())
    }
    fn clips(&self, _: &str) -> Result<Vec<Clip>> {
        Ok(self.clips.lock().unwrap().iter().map(|(name, b)| Clip { name: name.clone(), size: b.len() as u64 }).collect())
    }
    fn copy(&self, _: &str, clip: &Clip, target: &Path, _: &AtomicBool, progress: OnProgress) -> Result<()> {
        let clips = self.clips.lock().unwrap();
        fs::write(target, &clips.iter().find(|(name, _)| *name == clip.name).unwrap().1).unwrap();
        progress(1.0);
        Ok(())
    }
    fn watch(&self, _: &str, _: &AtomicBool, seen: &mut dyn FnMut(Vec<u8>)) -> Result<()> {
        seen(vec![1, 2, 3]);
        Ok(())
    }
    fn free_cable(&self, serial: &str) -> Result<()> {
        assert_eq!(serial, "essai");
        self.wireless.store(true, Ordering::Relaxed);
        Ok(())
    }
    fn forget(&self) -> Result<()> {
        Ok(())
    }
    fn release(&self) {
        self.released.store(true, Ordering::Relaxed);
    }
}

fn save(pc: &Pc, kind: Kind, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, None, fields).unwrap()["id"].as_str().unwrap().to_owned()
}

#[test]
fn chaque_video_filmee_rejoint_le_plan_vise() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, json!({"title": "Tournage"}));
    let plan = |n: u32| save(&pc, Kind::Scene, json!({"title": "Plan", "contentId": content, "position": n, "durationMs": 9_000}));
    let (first, second) = (plan(1), plan(2));
    let film = |name: &str, color: &str| {
        let source = format!("color=c={color}:s=108x192:r=30:d=1");
        fs::read(make(pc.dir.path(), name, &["-f", "lavfi", "-i", &source, "-pix_fmt", "yuv420p"])).unwrap()
    };
    let (red, blue) = (film("rouge.mp4", "red"), film("bleu.mp4", "blue"));

    let phone = Arc::new(FakePhone::default());
    // Une vidéo personnelle, déjà là avant la séance.
    phone.clips.lock().unwrap().push(("vacances.mp4".into(), red.clone()));
    let states: Arc<Mutex<Vec<FilmingState>>> = Arc::default();
    let sink = states.clone();
    let filming = Filming::new(phone.clone(), pc.vault.clone(), pc.studio.clone(), Duration::from_millis(40), move |s| {
        sink.lock().unwrap().push(s);
    });
    let taken = || states.lock().unwrap().last().and_then(|s| s.taken.clone()).map(|t| (t.scene_id, t.title));
    filming.open(&content, &first);
    wait_for("caméra", || phone.camera.load(Ordering::Relaxed));
    wait_for("image", || filming.picture().is_some());

    // Une vidéo encore en cours d'écriture grandit : elle n'est prise qu'à la fin.
    phone.clips.lock().unwrap().push(("a.mp4".into(), red[..red.len() / 2].to_vec()));
    phone.clips.lock().unwrap()[1].1 = red.clone();
    wait_for("première prise", || taken() == Some((first.clone(), "Plan 01 prise 1.mp4".into())));
    filming.aim(&second).unwrap();
    // Le câble laisse la place au Wi-Fi : la séance continue, sans oublier ce qu'elle connaît.
    filming.free_cable().unwrap();
    phone.clips.lock().unwrap().push(("b.mp4".into(), blue));
    wait_for("deuxième prise", || taken() == Some((second.clone(), "Plan 02 prise 1.mp4".into())));

    let scenes = pc.workspace.list(Kind::Scene).unwrap();
    assert!(scenes.iter().all(|s| s["assetId"].is_string() && s["state"] == "done"));
    assert!(scenes.iter().all(|s| s["durationMs"].as_u64().unwrap() < 1_200), "{scenes:?}");
    assert_eq!(pc.workspace.list(Kind::Asset).unwrap().len(), 2, "la vidéo personnelle reste sur le téléphone");

    filming.close();
    wait_for("fermeture", || phone.released.load(Ordering::Relaxed));
    assert!(filming.shutter().is_err());
}
