//! Voix, musique et micro avec de vrais fichiers. Nécessite ffmpeg.
mod common;

use std::{
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use common::{Pc, make, pc, wait_for};
use regie_lib::{
    application::{
        ports::{Input, MIC_RATE, Microphone, OnSamples},
        recording::{Level, Recordings},
    },
    domain::{
        entity::Kind,
        error::Result,
        music::{Genre, Recipe},
        voice::Treatment,
    },
};
use serde_json::{Value, json};

fn save(pc: &Pc, kind: Kind, id: Option<&str>, value: Value) -> Value {
    pc.workspace.save(kind, id.map(Into::into), value.as_object().unwrap().clone()).unwrap()
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap().to_owned()
}

fn list(pc: &Pc, kind: Kind) -> Vec<Value> {
    pc.workspace.list(kind).unwrap()
}

/// Niveau moyen, en décibels, autour d'une fréquence et entre deux instants.
fn level(path: &Path, from: f64, to: f64, freq: u32) -> f64 {
    let filter = format!("atrim={from}:{to},bandpass=f={freq}:w=60,volumedetect");
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(path)
        .args(["-vn", "-af", &filter, "-f", "null", "-"])
        .output();
    let log = String::from_utf8_lossy(&out.unwrap().stderr).into_owned();
    let mean = log.split("mean_volume: ").nth(1).unwrap_or_else(|| panic!("{log}"));
    mean.split_whitespace().next().unwrap().parse().unwrap()
}

/// Deux phrases d'une seconde, séparées par deux secondes de silence.
fn phrases(pc: &Pc) -> std::path::PathBuf {
    let sound = "aevalsrc='0.4*sin(2*PI*300*t)*(lt(t,1)+gt(t,3)*lt(t,4))':d=5:s=48000";
    make(pc.dir.path(), "voix.wav", &["-f", "lavfi", "-i", sound])
}

#[test]
fn la_musique_baisse_sous_la_voix_se_repete_et_finit_en_fondu() {
    let pc = pc("Linux");
    let content = text(&save(&pc, Kind::Content, None, json!({"title": "Mixage"})), "id");
    save(&pc, Kind::Scene, None, json!({"title": "Plan", "contentId": content, "position": 1, "durationMs": 9_000}));
    pc.studio.import(Some(&content), &phrases(&pc), "voix.wav").unwrap();
    let tune = make(pc.dir.path(), "musique.wav", &["-f", "lavfi", "-i", "sine=frequency=1500:duration=4"]);
    let music = pc.studio.import(Some(&content), &tune, "musique.wav").unwrap();
    save(
        &pc,
        Kind::Cue,
        None,
        json!({
            "title": "musique", "contentId": content, "assetId": music["id"], "track": "music",
            "durationMs": 9_000, "volume": 0.8, "duck": 0.75, "repeat": true, "fadeOutMs": 2_000,
        }),
    );
    assert_eq!(pc.studio.voice_spans(&content).unwrap(), vec![(0, 1_000), (3_000, 4_000)]);

    pc.studio.render(&content, true).unwrap();
    wait_for("assemblage", || !pc.messages.lock().unwrap().is_empty());
    let film = pc.dir.path().join("projets/Mixage/Montages/Mixage v1 brouillon.mp4");
    assert!(film.exists(), "{:?}", pc.messages.lock().unwrap());
    let alone = level(&film, 1.9, 2.6, 1_500);
    let under = level(&film, 3.2, 3.8, 1_500);
    assert!((10.0..14.0).contains(&(alone - under)), "seule {alone} dB, sous la voix {under} dB");
    // La musique dure 4 s : à 6 s, c'est sa répétition que l'on entend.
    assert!((level(&film, 5.5, 6.8, 1_500) - alone).abs() < 1.0);
    assert!(level(&film, 8.7, 8.95, 1_500) < alone - 12.0);
    let left: Vec<_> = std::fs::read_dir(pc.dir.path().join("medias/temporaire")).unwrap().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn le_traitement_nettoie_la_voix_sans_la_decaler() {
    let pc = pc("Linux");
    let content = text(&save(&pc, Kind::Content, None, json!({"title": "Voix"})), "id");
    let sound = "aevalsrc='0.1*sin(2*PI*300*t)*(gt(t,1)*lt(t,2)+gt(t,3)*lt(t,4))+0.004*(random(0)-0.5)':d=5:s=48000";
    let file = make(pc.dir.path(), "source.wav", &["-f", "lavfi", "-i", sound]);
    let asset = pc.studio.import(Some(&content), &file, "voix.wav").unwrap();
    let hash = text(&asset, "hash");
    let source = pc.vault.path(&hash).unwrap();
    let full = Treatment {
        noise: 60,
        warmth: 40,
        clarity: 40,
        compression: 50,
        sibilance: 30,
        room: 0,
        pitch: 2,
        leveled: true,
        loud: false,
    };
    let treated = pc.studio.treated(&hash, &full).unwrap();
    assert_ne!(treated, source);
    assert_eq!(pc.studio.treated(&hash, &Treatment::default()).unwrap(), source, "sans réglage, l'original");
    assert!(pc.studio.treated(&hash, &Treatment { noise: 101, ..full }).is_err());

    // Montée de deux demi-tons : 300 Hz devient 337 Hz.
    assert!(level(&treated, 1.2, 1.8, 337) > level(&source, 1.2, 1.8, 300) + 3.0, "plus fort");
    // Les deux phrases restent à leur place, à 40 ms près.
    for (quiet, loud) in [((0.9, 0.96), (1.04, 1.1)), ((2.06, 2.12), (1.9, 1.96)), ((2.9, 2.96), (3.04, 3.1))] {
        let (quiet, loud) = (level(&treated, quiet.0, quiet.1, 337), level(&treated, loud.0, loud.1, 337));
        assert!(loud > quiet + 10.0, "{loud} dB contre {quiet} dB");
    }
    for noise in 1..10 {
        pc.studio.treated(&hash, &Treatment { noise, ..Treatment::default() }).unwrap();
    }
    let made = std::fs::read_dir(pc.dir.path().join("medias/apercus")).unwrap().flatten();
    assert_eq!(made.filter(|e| e.path().extension().is_some_and(|x| x == "wav")).count(), 4);
}

#[test]
fn les_silences_partent_et_l_original_reste() {
    let pc = pc("Linux");
    let content = text(&save(&pc, Kind::Content, None, json!({"title": "Silences"})), "id");
    let voice = pc.studio.import(Some(&content), &phrases(&pc), "voix.wav").unwrap();
    let cue = text(&list(&pc, Kind::Cue)[0], "id");
    let saved = pc.studio.cut_silences(&cue).unwrap();
    assert!((2_500..2_800).contains(&saved), "{saved}");
    let after = &list(&pc, Kind::Cue)[0];
    assert!((2_200..2_500).contains(&after["durationMs"].as_u64().unwrap()), "{after}");
    assert_eq!(after["title"], "voix sans silences.wav");
    assert!(list(&pc, Kind::Asset).iter().any(|a| a["id"] == voice["id"]));
    assert!(pc.studio.cut_silences(&cue).is_err(), "rien de plus à retirer");
}

#[test]
fn compose_une_musique_de_la_bonne_duree() {
    let pc = pc("Linux");
    let content = text(&save(&pc, Kind::Content, None, json!({"title": "Musique"})), "id");
    let recipe = Recipe { genre: Genre::Techno, bpm: 130, seconds: 8, energy: 2, seed: 5 };
    let first = pc.studio.compose(&content, &recipe).unwrap();
    assert_eq!((&first["title"], &first["durationMs"]), (&json!("Musique techno 1.wav"), &json!(8_000)));
    assert_eq!(pc.studio.compose(&content, &recipe).unwrap()["id"], first["id"], "la même musique n'est pas doublée");
    assert!(pc.studio.compose(&content, &Recipe { bpm: 900, ..recipe }).is_err());
}

/// Un micro qui dit toujours la même note.
struct FakeMicrophone;

impl Microphone for FakeMicrophone {
    fn inputs(&self) -> Result<Vec<Input>> {
        Ok(vec![])
    }

    fn listen(&self, _: &str, stop: &Arc<AtomicBool>, heard: OnSamples) -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            heard(&vec![16_384; MIC_RATE as usize / 100])?;
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}

#[test]
fn enregistre_la_voix_et_garde_la_prise_si_la_fenetre_se_ferme() {
    let pc = pc("Linux");
    let content = text(&save(&pc, Kind::Content, None, json!({"title": "Prise"})), "id");
    let levels: Arc<Mutex<Vec<Level>>> = Arc::default();
    let sink = levels.clone();
    let recordings = Recordings::new(Arc::new(FakeMicrophone), pc.vault.clone(), pc.studio.clone(), move |l| {
        sink.lock().unwrap().push(l);
    });
    let recorded = || levels.lock().unwrap().last().map_or(0, |l| l.recorded_ms);
    assert!(recordings.record().is_err(), "le micro doit être ouvert");
    recordings.open(&content, "micro", "Voix").unwrap();
    wait_for("niveau", || levels.lock().unwrap().iter().any(|l| (l.level - 0.5).abs() < 0.01));
    assert_eq!(recorded(), 0, "rien n'est enregistré avant la prise");
    assert!(recordings.finish().unwrap().is_none());

    recordings.record().unwrap();
    wait_for("première moitié", || recorded() >= 500);
    recordings.pause();
    std::thread::sleep(Duration::from_millis(60));
    let paused = recorded();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(recorded(), paused);
    recordings.record().unwrap();
    wait_for("seconde moitié", || recorded() >= 1_000);
    let take = recordings.finish().unwrap().unwrap();
    assert_eq!(take["title"], "Voix 1.wav");
    let length = take["durationMs"].as_u64().unwrap();
    assert!((1_000..1_300).contains(&length), "{length}");
    // La première prise devient la voix de la vidéo.
    assert_eq!(list(&pc, Kind::Cue)[0]["assetId"], take["id"]);

    recordings.record().unwrap();
    wait_for("prise ratée", || (450..900).contains(&recorded()));
    recordings.discard();
    assert_eq!(list(&pc, Kind::Asset).len(), 1);

    levels.lock().unwrap().clear();
    recordings.record().unwrap();
    wait_for("prise en cours", || recorded() >= 600);
    recordings.close().unwrap();
    assert_eq!(list(&pc, Kind::Asset).len(), 2, "la prise en cours est gardée");
}
