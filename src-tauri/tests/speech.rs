//! Dictée et sous-titres. Nécessite ffmpeg avec libass.
mod common;

use std::{
    path::Path,
    process::Command,
    sync::{Arc, atomic::AtomicBool},
};

use common::{Pc, make, pc, wait_for};
use regie_lib::{
    application::{
        ports::{ModelSource, OnProgress, Transcriber},
        speech::Speech,
    },
    domain::{entity::Kind, error::Result, export::Export, transcript::Word, voice::Span},
    infrastructure::whisper::Whisper,
};
use serde_json::{Value, json};

/// Entend toujours la même phrase, un mot toutes les demi-secondes.
struct Parrot(&'static str);

impl Transcriber for Parrot {
    fn transcribe(
        &self,
        _: &Path,
        samples: &[f32],
        _: &[Span],
        languages: &[String],
        _: &str,
        _: &Arc<AtomicBool>,
        progress: OnProgress,
    ) -> Result<Vec<Word>> {
        assert!(!samples.is_empty() && !languages.is_empty());
        progress(1.0);
        let word = |(i, w): (usize, &str)| Word {
            text: format!(" {w}"),
            start_ms: i as u64 * 500,
            end_ms: i as u64 * 500 + 450,
        };
        Ok(self.0.split(' ').enumerate().map(word).collect())
    }
}

struct NoSource;

impl ModelSource for NoSource {
    fn size(&self) -> u64 {
        0
    }
    fn fetch(&self, _: &Path, _: &AtomicBool, _: OnProgress) -> Result<()> {
        unreachable!("les tests ne téléchargent rien")
    }
}

fn save(pc: &Pc, kind: Kind, id: Option<&str>, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, id.map(Into::into), fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn first(pc: &Pc, kind: Kind) -> Value {
    pc.workspace.list(kind).unwrap()[0].clone()
}

fn speech(pc: &Pc, transcriber: impl Transcriber + 'static, model: &Path) -> Arc<Speech> {
    Speech::new(
        pc.studio.clone(),
        pc.preferences.clone(),
        Arc::new(transcriber),
        Arc::new(NoSource),
        model.into(),
        |_| {},
    )
}

/// Part de pixels clairs dans la bande des sous-titres.
fn plate(video: &Path, second: &str) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", second, "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-vf", "crop=iw:ih*0.12:0:ih*0.62,format=gray", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    out.iter().filter(|p| **p > 200).count() as f64 / out.len() as f64
}

#[test]
fn dicte_a_la_suite_du_script_sans_rien_effacer() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Docker", "script": "Accroche."}));
    let file = make(pc.dir.path(), "Dictée 1.wav", &["-f", "lavfi", "-i", "sine=frequency=200:duration=3"]);
    let asset = pc.studio.import(Some(&content), &file, "Dictée 1.wav").unwrap();
    let asset = asset["id"].as_str().unwrap();

    let absent = speech(&pc, Parrot("Rien."), &pc.dir.path().join("absent"));
    assert!(absent.dictate(&content, asset, None).err().unwrap().to_string().contains("modèle"));

    let speech = speech(&pc, Parrot("Voici la suite."), &file);
    let written = speech.dictate(&content, asset, None).unwrap();
    assert_eq!((written.text.as_str(), written.former.as_str()), ("Voici la suite.", "Accroche."));
    assert_eq!(first(&pc, Kind::Content)["script"], "Accroche.\n\nVoici la suite.");
}

#[test]
fn les_sous_titres_suivent_la_voix_jusque_dans_la_video() {
    let pc = pc("Linux");
    let script = "Un conteneur Docker règle tout. Voilà pourquoi il est utile.";
    let content = save(&pc, Kind::Content, None, json!({"title": "Docker", "script": script}));
    let image = make(pc.dir.path(), "fond.png", &["-f", "lavfi", "-i", "color=c=black:s=108x192", "-frames:v", "1"]);
    let image = pc.studio.import(Some(&content), &image, "fond.png").unwrap();
    save(
        &pc,
        Kind::Scene,
        None,
        json!({
            "title": "Plan", "contentId": content, "position": 1, "assetId": image["id"], "durationMs": 6_000,
        }),
    );
    let voice = make(pc.dir.path(), "voix.wav", &["-f", "lavfi", "-i", "sine=frequency=200:duration=6"]);
    let voice = pc.studio.import(Some(&content), &voice, "voix.wav").unwrap();
    let voice_id = voice["id"].as_str().unwrap();

    let speech = speech(
        &pc,
        Parrot("Un conteneur d'occurrence règle tout. Voilà pourquoi il est utile."),
        &pc.dir.path().join("voix.wav"),
    );
    assert_eq!(speech.caption(&content, voice_id, None).unwrap(), 2);
    let asset = pc.workspace.list(Kind::Asset).unwrap().into_iter().find(|a| a["id"] == voice["id"]).unwrap();
    assert_eq!(asset["captions"][0]["text"], "Un conteneur Docker règle tout.");
    assert_eq!(first(&pc, Kind::Content)["captionStyle"], "plate");

    // La voix commence une seconde plus tard, et son début est coupé jusqu'à la seconde phrase.
    let cue = pc.workspace.list(Kind::Cue).unwrap().into_iter().next().map(|c| c["id"].as_str().unwrap().to_owned());
    let placed = json!({
        "title": "voix", "contentId": content, "assetId": voice_id, "track": "voice",
        "startMs": 1_000, "inMs": 2_500, "durationMs": 3_000,
    });
    save(&pc, Kind::Cue, cue.as_deref(), placed.clone());
    // La même voix posée deux fois ne s'écrit pas deux fois.
    let twice = save(&pc, Kind::Cue, None, placed);
    let montage = pc.studio.montage(&content, Export::new(&Default::default(), true)).unwrap();
    assert_eq!(montage.captions.len(), 1, "{:?}", montage.captions);
    pc.workspace.remove(Kind::Cue, &twice).unwrap();
    pc.studio.render(&content, true).unwrap();
    wait_for("assemblage", || !pc.messages.lock().unwrap().is_empty());
    let video = pc.dir.path().join("projets/Docker/Montages/Docker v1 brouillon.mp4");
    assert!(video.exists(), "{:?}", pc.messages.lock().unwrap());
    let (before, during, after) = (plate(&video, "0.5"), plate(&video, "2"), plate(&video, "5"));
    assert!(before < 0.01 && during > 0.1 && after < 0.01, "{before} {during} {after}");
    let folder = video.parent().unwrap();
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1, "le dossier de travail est effacé");
}

#[test]
fn chaque_mot_garde_son_moment_et_les_sous_titres_suivent_la_coupe() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Docker", "script": "Bonjour les amis."}));
    let voice = make(pc.dir.path(), "voix.wav", &["-f", "lavfi", "-i", "sine=frequency=200:duration=6"]);
    let voice = pc.studio.import(Some(&content), &voice, "voix.wav").unwrap();
    let voice_id = voice["id"].as_str().unwrap();
    let speech = speech(&pc, Parrot("Bonjour euh les amis."), &pc.dir.path().join("voix.wav"));
    assert_eq!(speech.read(&content, voice_id, None).unwrap(), 4);
    speech.caption(&content, voice_id, None).unwrap();
    let asset = pc.workspace.list(Kind::Asset).unwrap().into_iter().find(|a| a["id"] == voice["id"]).unwrap();
    assert_eq!(asset["words"][1]["text"].as_str().unwrap().trim(), "euh");
    // La voix importée s'est posée toute seule.
    for cue in pc.workspace.list(Kind::Cue).unwrap() {
        pc.workspace.remove(Kind::Cue, cue["id"].as_str().unwrap()).unwrap();
    }
    // L'hésitation est retirée : deux morceaux de voix, deux morceaux de phrase.
    save(
        &pc,
        Kind::Scene,
        None,
        json!({"title": "Plan", "contentId": content, "backdrop": "#1B1C1E", "durationMs": 2_000}),
    );
    for (start, from, length) in [(0, 0, 480), (480, 1_000, 1_000)] {
        let piece = json!({
            "title": "voix", "contentId": content, "assetId": voice_id, "track": "voice",
            "startMs": start, "inMs": from, "durationMs": length,
        });
        save(&pc, Kind::Cue, None, piece);
    }
    let montage = pc.studio.montage(&content, Export::new(&Default::default(), true)).unwrap();
    let lines: Vec<_> = montage.captions.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(lines, ["Bonjour", "les amis."]);
}

/// Avec le vrai modèle : `REGIE_MODELE` et `REGIE_VOIX` donnent les fichiers.
#[test]
#[ignore = "demande le modèle de 574 Mo"]
fn transcrit_une_vraie_voix() {
    let (model, voice) = (std::env::var("REGIE_MODELE").unwrap(), std::env::var("REGIE_VOIX").unwrap());
    let pc = pc("Linux");
    if let Ok(list) = std::env::var("REGIE_LANGUES") {
        let mut settings = pc.preferences.get();
        settings.speech_languages = list.split(',').filter(|l| !l.is_empty()).map(Into::into).collect();
        pc.preferences.save(settings).unwrap();
    }
    let content = save(&pc, Kind::Content, None, json!({"title": "Essai"}));
    let asset = pc.studio.import(Some(&content), Path::new(&voice), "voix.wav").unwrap();
    let speech = speech(&pc, Whisper, Path::new(&model));
    let start = std::time::Instant::now();
    let written = speech.dictate(&content, asset["id"].as_str().unwrap(), None).unwrap();
    println!("{:.1} s\n{}", start.elapsed().as_secs_f32(), written.text);
    speech.caption(&content, asset["id"].as_str().unwrap(), None).unwrap();
    println!("{}", first(&pc, Kind::Asset)["captions"]);
    assert!(!written.text.is_empty());
}
