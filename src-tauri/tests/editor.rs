//! Transitions, pistes, effets de sous-titres et export. Nécessite ffmpeg.
mod common;

use std::{path::Path, process::Command};

use common::{Pc, make, pc, wait_for};
use regie_lib::domain::{
    entity::Kind,
    export::{Codec, Export},
    settings::Settings,
};
use serde_json::{Value, json};

fn save(pc: &Pc, kind: Kind, id: Option<&str>, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, id.map(str::to_owned), fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn draft() -> Export {
    Export::new(&Settings::default(), true)
}

fn export(pc: &Pc, content: &str, export: Export) -> std::path::PathBuf {
    let before = pc.messages.lock().unwrap().len();
    pc.studio.export(content, export).unwrap();
    wait_for("export", || pc.messages.lock().unwrap().len() > before);
    let message = pc.messages.lock().unwrap().last().unwrap().clone();
    assert!(message.starts_with("Export terminé"), "{message}");
    pc.studio.last_export(content).unwrap()
}

/// Couleur moyenne d'une zone, à cet instant : largeur et hauteur en part de l'image.
fn color(film: &Path, at: f64, x: f64, y: f64) -> [u8; 3] {
    let crop = format!("crop=iw/10:ih/10:iw*{x}-iw/20:ih*{y}-ih/20,scale=1:1:flags=area,format=rgb24");
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &at.to_string(), "-i"])
        .arg(film)
        .args(["-frames:v", "1", "-vf", &crop, "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    out.stdout[..3].try_into().unwrap()
}

fn frames(film: &Path) -> u64 {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v",
            "-count_packets",
            "-show_entries",
            "stream=nb_read_packets",
            "-of",
            "csv=p=0",
        ])
        .arg(film)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

const fn is(c: [u8; 3], want: [i16; 3]) -> bool {
    let mut i = 0;
    while i < 3 {
        if (c[i] as i16 - want[i]).abs() > 45 {
            return false;
        }
        i += 1;
    }
    true
}
const RED: [i16; 3] = [255, 0, 0];
const BLUE: [i16; 3] = [0, 0, 255];
const BLACK: [i16; 3] = [0, 0, 0];

/// Un plan rouge puis un plan bleu, d'une seconde chacun.
fn two_plans(pc: &Pc) -> (String, String, String) {
    let content = save(pc, Kind::Content, None, json!({"title": "Fondus"}));
    let plan = |n: u32, color: &str| {
        let source = format!("color=c={color}:s=108x192:r=30:d=3");
        let file = make(pc.dir.path(), &format!("{color}.mp4"), &["-f", "lavfi", "-i", &source, "-pix_fmt", "yuv420p"]);
        let asset = pc.studio.import(Some(&content), &file, &format!("{color}.mp4")).unwrap();
        save(
            pc,
            Kind::Scene,
            None,
            json!({"title": "Plan", "contentId": content, "position": n, "durationMs": 1_000, "assetId": asset["id"]}),
        )
    };
    let (first, second) = (plan(1, "red"), plan(2, "blue"));
    (content, first, second)
}

#[test]
fn les_transitions_natives_gardent_la_duree() {
    let pc = pc("Linux");
    let (content, first, second) = two_plans(&pc);
    let try_one = |kind: &str| {
        save(&pc, Kind::Scene, Some(&second), json!({"transition": kind, "transitionMs": 600}));
        let film = export(&pc, &content, draft());
        assert_eq!(frames(&film), 60, "{kind}");
        assert!(is(color(&film, 0.5, 0.5, 0.5), RED) && is(color(&film, 1.8, 0.5, 0.5), BLUE), "{kind}");
        film
    };
    let film = try_one("fade");
    assert!(is(color(&film, 1.3, 0.5, 0.5), [128, 0, 128]), "{:?}", color(&film, 1.3, 0.5, 0.5));
    let film = try_one("wipeleft");
    assert!(is(color(&film, 1.3, 0.2, 0.5), RED) && is(color(&film, 1.3, 0.8, 0.5), BLUE));
    let film = try_one("circleopen");
    assert!(is(color(&film, 1.3, 0.05, 0.05), RED) && is(color(&film, 1.4, 0.5, 0.5), BLUE));
    for kind in ["black", "white", "slideup", "slideright", "wipedown", "circleclose", "smoothleft", "zoom"] {
        try_one(kind);
    }
    // Ouverture depuis le noir, et fondu au noir final.
    save(&pc, Kind::Scene, Some(&first), json!({"transition": "fade", "transitionMs": 500}));
    save(&pc, Kind::Content, Some(&content), json!({"endingMs": 500}));
    let film = export(&pc, &content, draft());
    assert!(is(color(&film, 0.0, 0.5, 0.5), BLACK) && is(color(&film, 1.96, 0.5, 0.5), BLACK));
    assert_eq!(frames(&film), 60);
}

#[test]
fn les_modeles_importes_se_posent_sur_la_coupe() {
    let pc = pc("Linux");
    let (content, _, second) = two_plans(&pc);
    let dir = pc.dir.path();
    let film = |name: &str, model: &[&str]| {
        let file = make(dir, name, model);
        let asset = pc.studio.import_transition(&file).unwrap();
        save(
            &pc,
            Kind::Scene,
            Some(&second),
            json!({"transition": "custom", "transitionMs": 800, "transitionAsset": asset["id"]}),
        );
        let strip = pc
            .studio
            .transition_strip(asset["id"].as_str().unwrap(), serde_json::from_value(json!("portrait")).unwrap())
            .unwrap();
        let (hash, key) = strip.split_once('.').unwrap();
        assert!(pc.vault.strip(hash, key).exists());
        let film = export(&pc, &content, draft());
        assert_eq!(frames(&film), 60, "{name}");
        assert!(is(color(&film, 0.5, 0.5, 0.5), RED) && is(color(&film, 1.9, 0.5, 0.5), BLUE), "{name}");
        (asset["blend"].as_str().unwrap().to_owned(), film)
    };
    // Dégradé fixe, noir à gauche : le bleu entre par la gauche.
    let (blend, made) = film(
        "degrade.png",
        &["-f", "lavfi", "-i", "color=c=black:s=100x100:d=0.04,format=gray,geq=lum='X*255/99'", "-frames:v", "1"],
    );
    assert_eq!(blend, "mask");
    assert!(is(color(&made, 1.4, 0.1, 0.5), BLUE) && is(color(&made, 1.4, 0.9, 0.5), RED));
    // Masque animé de deux secondes, ramené à la durée de la transition.
    let (blend, made) = film(
        "rideau.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=100x100:r=25:d=2,format=gray,geq=lum='255*lt(Y,H*(T+0.04)/1.9)'",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    assert_eq!(blend, "mask");
    assert!(is(color(&made, 1.4, 0.5, 0.1), BLUE) && is(color(&made, 1.4, 0.5, 0.9), RED));
    // Fond vert : un carré blanc passe devant la coupe.
    let square = "color=c=0x00D030:s=108x192:r=25:d=1,drawbox=x=27:y=48:w=54:h=96:color=white:t=fill";
    let (blend, made) = film("vert.mp4", &["-f", "lavfi", "-i", square, "-pix_fmt", "yuv420p"]);
    assert_eq!(blend, "green");
    let middle = color(&made, 1.2, 0.5, 0.5);
    assert!(is(middle, [255, 255, 255]) && is(color(&made, 1.2, 0.05, 0.05), RED), "{middle:?}");
    // Transparence : WebM.
    let square = "color=c=white@0.0:s=108x192:r=25:d=1,format=rgba,geq=r=255:g=255:b=255:a='255*between(X,27,81)*between(Y,48,144)'";
    let (blend, made) =
        film("transparent.webm", &["-f", "lavfi", "-i", square, "-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"]);
    assert_eq!(blend, "alpha");
    assert!(is(color(&made, 1.2, 0.5, 0.5), [255, 255, 255]) && is(color(&made, 1.2, 0.05, 0.05), RED));
    // Fond noir : la lumière s'ajoute.
    let light = "color=c=black:s=108x192:r=25:d=1,drawbox=x=27:y=48:w=54:h=96:color=0x00B400:t=fill:enable='between(t,0.2,0.8)',drawbox=x=0:y=0:w=20:h=20:color=0x603000:t=fill";
    let (blend, made) = film("lumiere.mp4", &["-f", "lavfi", "-i", light, "-pix_fmt", "yuv420p"]);
    assert_eq!(blend, "black");
    assert!(is(color(&made, 1.3, 0.5, 0.5), [255, 180, 0]), "{:?}", color(&made, 1.3, 0.5, 0.5));

    std::fs::write(dir.join("effet.mogrt"), "x").unwrap();
    assert!(pc.studio.import_transition(&dir.join("effet.mogrt")).is_err());
}

#[test]
fn exporte_dans_le_format_demande() {
    let pc = pc("Linux");
    let (content, ..) = two_plans(&pc);
    let sound = make(pc.dir.path(), "voix.wav", &["-f", "lavfi", "-i", "sine=frequency=300:duration=2"]);
    let voice = pc.studio.import(Some(&content), &sound, "voix.wav").unwrap();
    let line = json!([{"startMs": 200, "endMs": 1_800, "text": "Chez toi, tout marche"}]);
    save(&pc, Kind::Asset, voice["id"].as_str(), json!({"captions": line}));
    let folder = pc.dir.path().join("sortie");
    std::fs::create_dir(&folder).unwrap();
    let asked = |change: &dyn Fn(&mut Export)| {
        let mut asked = Export {
            folder: Some(folder.clone()),
            name: "Ma vidéo".into(),
            ..Export::new(&Settings::default(), false)
        };
        change(&mut asked);
        export(&pc, &content, asked)
    };
    let probe = |film: &Path, what: &str| {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", what, "-of", "csv=p=0"])
            .arg(film)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    for effect in ["none", "fade", "pop", "rise", "words", "highlight", "solo"] {
        for style in ["plate", "soft"] {
            save(
                &pc,
                Kind::Content,
                Some(&content),
                json!({"captionStyle": style, "captionEffect": effect, "captionSize": 130, "captionAccent": "#8FB4FF"}),
            );
            pc.studio.montage(&content, draft()).unwrap();
        }
    }
    let film = asked(&|e| (e.side, e.fps, e.codec, e.subtitles) = (720, 25, Codec::H265, true));
    assert_eq!(film.file_name().unwrap(), "Ma vidéo.mp4");
    let video = probe(&film, "stream=codec_name,width,height,r_frame_rate");
    assert!(video.contains("hevc,720,1280,25/1"), "{video}");
    let srt = std::fs::read_to_string(folder.join("Ma vidéo.srt")).unwrap();
    assert!(srt.starts_with("1\n00:00:00,200 --> 00:00:01,800\nChez toi, tout marche\n"), "{srt}");

    let sound = asked(&|e| e.audio_only = true);
    assert_eq!(sound.file_name().unwrap(), "Ma vidéo.mp3");
    assert_eq!(probe(&sound, "stream=codec_name"), "mp3");
    // Un nom déjà pris n'est jamais écrasé.
    assert_eq!(asked(&|e| e.audio_only = true).file_name().unwrap(), "Ma vidéo v1.mp3");

    let copy = pc.dir.path().join("copie.wav");
    pc.studio.save_copy(voice["id"].as_str().unwrap(), &copy).unwrap();
    assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(sound_path(&pc)).unwrap());
    assert!(pc.studio.export(&content, Export { side: 4_000, ..draft() }).is_err());
}

fn sound_path(pc: &Pc) -> std::path::PathBuf {
    pc.dir.path().join("voix.wav")
}

#[test]
fn chaque_piste_a_son_volume() {
    let pc = pc("Linux");
    let (content, first, _) = two_plans(&pc);
    let tone = |name: &str, frequency: u32| {
        let source = format!("sine=frequency={frequency}:duration=2");
        let file = make(pc.dir.path(), name, &["-f", "lavfi", "-i", &source]);
        pc.studio.import(Some(&content), &file, name).unwrap()["id"].as_str().unwrap().to_owned()
    };
    for (lane, name) in [(0, "a.wav"), (1, "b.wav")] {
        let asset = tone(name, 400 + lane * 400);
        save(
            &pc,
            Kind::Cue,
            None,
            json!({"title": name, "contentId": content, "assetId": asset, "track": "sfx", "lane": lane, "durationMs": 2_000, "volume": 1.5}),
        );
    }
    save(&pc, Kind::Scene, Some(&first), json!({"volume": 1.8}));
    let volumes = || pc.studio.montage(&content, draft()).unwrap().sounds.iter().map(|s| s.volume).collect::<Vec<_>>();
    let lanes = || {
        let mut all: Vec<_> =
            pc.studio.montage(&content, draft()).unwrap().buses[1..].iter().map(|b| b.volume).collect();
        all.sort_by(f64::total_cmp);
        all
    };
    assert_eq!(volumes(), [1.5, 1.5]);
    save(
        &pc,
        Kind::Content,
        Some(&content),
        json!({"lanes": [{"track": "sfx", "index": 1, "volume": 0.5, "muted": false}]}),
    );
    assert_eq!(lanes(), [0.5, 1.0]);
    save(
        &pc,
        Kind::Content,
        Some(&content),
        json!({"lanes": [{"track": "sfx", "index": 1, "volume": 0.5, "muted": true}]}),
    );
    assert_eq!(volumes(), [1.5]);
}

#[test]
fn un_repere_se_souvient_du_bloc_qui_le_porte() {
    let pc = pc("Linux");
    // Un repère d'une version précédente n'a pas de bloc.
    let former = json!({"id": "a", "title": "Intro", "startMs": 1200, "durationMs": 0});
    let pinned = json!({"id": "b", "title": "Rire", "startMs": 400, "durationMs": 900, "on": "plan-1"});
    let content = save(&pc, Kind::Content, None, json!({"title": "Repères", "markers": [former, pinned]}));
    let all = pc.workspace.list(Kind::Content).unwrap();
    let markers = &all.iter().find(|c| c["id"] == content.as_str()).unwrap()["markers"];
    assert_eq!((&markers[0]["on"], &markers[1]), (&json!(""), &pinned));
}
