//! Cadrage, calques, couleurs, effets, vitesse et table de mixage. Nécessite ffmpeg.
mod common;

use std::{path::Path, process::Command};

use common::{Pc, make, pc, wait_for};
use regie_lib::domain::{entity::Kind, export::Export, grade::Grade, settings::Settings};
use serde_json::{Value, json};

fn save(pc: &Pc, kind: Kind, id: Option<&str>, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, id.map(str::to_owned), fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn export(pc: &Pc, content: &str) -> std::path::PathBuf {
    let before = pc.messages.lock().unwrap().len();
    pc.studio.export(content, Export::new(&Settings::default(), true)).unwrap();
    wait_for("export", || pc.messages.lock().unwrap().len() > before);
    let message = pc.messages.lock().unwrap().last().unwrap().clone();
    assert!(message.starts_with("Export terminé"), "{message}");
    pc.studio.last_export(content).unwrap()
}

fn output(args: &[&str], film: &Path, more: &[&str]) -> Vec<u8> {
    Command::new("ffmpeg").args(["-v", "error"]).args(args).arg("-i").arg(film).args(more).output().unwrap().stdout
}

/// Couleur moyenne autour d'un point, en part de l'image.
fn color(film: &Path, at: f64, x: f64, y: f64) -> [i16; 3] {
    let crop = format!("crop=iw/20:ih/20:iw*{x}-iw/40:ih*{y}-ih/40,scale=1:1:flags=area,format=rgb24");
    let out = output(&["-ss", &at.to_string()], film, &["-frames:v", "1", "-vf", &crop, "-f", "rawvideo", "-"]);
    [out[0].into(), out[1].into(), out[2].into()]
}

fn frames(film: &Path) -> usize {
    output(&[], film, &["-vf", "scale=2:2,format=gray", "-f", "rawvideo", "-"]).len() / 4
}

#[track_caller]
fn near(c: [i16; 3], want: [i16; 3]) {
    assert!((0..3).all(|i| (c[i] - want[i]).abs() <= 40), "{c:?} au lieu de {want:?}");
}
const RED: [i16; 3] = [255, 0, 0];
const GREEN: [i16; 3] = [0, 128, 0];
const BLUE: [i16; 3] = [0, 0, 255];
const DARK: [i16; 3] = [27, 28, 30];

fn add(pc: &Pc, content: &str, name: &str, args: &[&str]) -> String {
    let file = make(pc.dir.path(), name, args);
    pc.studio.import(Some(content), &file, name).unwrap()["id"].as_str().unwrap().to_owned()
}

/// Un écran large : rouge à gauche, vert au milieu, bleu à droite, le tout dans une vidéo verticale.
fn wide(pc: &Pc) -> (String, String) {
    let content = save(pc, Kind::Content, None, json!({"title": "Écran"}));
    let bands = "color=red:s=640x1080:r=30:d=3[a];color=green:s=640x1080:r=30:d=3[b];color=blue:s=640x1080:r=30:d=3[c];[a][b][c]hstack=3,format=yuv420p";
    let asset = add(pc, &content, "ecran.mp4", &["-filter_complex", bands]);
    let scene = json!({"title": "Plan", "contentId": content, "position": 1, "durationMs": 2_000, "assetId": asset});
    let scene = save(pc, Kind::Scene, None, scene);
    (content, scene)
}

#[test]
fn le_cadrage_suit_l_ecran() {
    let pc = pc("Linux");
    let (content, scene) = wide(&pc);
    near(color(&export(&pc, &content), 1.0, 0.5, 0.5), GREEN);

    save(&pc, Kind::Scene, Some(&scene), json!({"framing": [{"atMs": 0, "x": 0.0, "y": 0.5, "zoom": 1.0}]}));
    near(color(&export(&pc, &content), 1.0, 0.5, 0.5), RED);

    let moving =
        json!([{"atMs": 200, "x": 0.0, "y": 0.5, "zoom": 1.0}, {"atMs": 1_800, "x": 1.0, "y": 0.5, "zoom": 2.0}]);
    for (fit, top) in [("cover", GREEN), ("contain", DARK), ("blur", GREEN)] {
        save(&pc, Kind::Scene, Some(&scene), json!({"fit": fit, "framing": moving}));
        let film = export(&pc, &content);
        assert_eq!(frames(&film), 60);
        if fit == "cover" {
            near(color(&film, 0.05, 0.5, 0.5), RED);
            near(color(&film, 1.0, 0.5, 0.5), GREEN);
        }
        near(color(&film, 1.95, 0.5, 0.5), BLUE);
        if fit == "contain" {
            near(color(&film, 0.05, 0.5, 0.1), top);
        }
    }

    // Image entière et fixe : le fond est vide, ou flou.
    save(&pc, Kind::Scene, Some(&scene), json!({"fit": "contain", "framing": []}));
    let film = export(&pc, &content);
    near(color(&film, 1.0, 0.1, 0.5), RED);
    near(color(&film, 1.0, 0.5, 0.1), DARK);
    save(&pc, Kind::Scene, Some(&scene), json!({"fit": "blur"}));
    let film = export(&pc, &content);
    near(color(&film, 1.0, 0.9, 0.5), BLUE);
    near(color(&film, 1.0, 0.5, 0.1), [0, 108, 0]);

    // Moitié haute seulement.
    let half = json!({"fit": "cover", "area": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 0.5}});
    save(&pc, Kind::Scene, Some(&scene), half);
    let film = export(&pc, &content);
    near(color(&film, 1.0, 0.5, 0.25), GREEN);
    near(color(&film, 1.0, 0.5, 0.75), DARK);
}

#[test]
fn les_calques_se_posent_par_dessus() {
    let pc = pc("Linux");
    let (content, _) = wide(&pc);
    let white = add(&pc, &content, "blanc.png", &["-f", "lavfi", "-i", "color=white:s=400x400", "-frames:v", "1"]);
    let layer = json!({
        "title": "Logo", "contentId": content, "assetId": white, "startMs": 500, "durationMs": 1_000,
        "x": 0.5, "y": 0.25, "w": 0.5, "h": 0.28125, "entrance": "none", "exit": "none",
    });
    let layer = save(&pc, Kind::Layer, None, layer);
    let set = |value: Value| save(&pc, Kind::Layer, Some(&layer), value);
    let film = export(&pc, &content);
    assert_eq!(frames(&film), 60);
    near(color(&film, 0.3, 0.5, 0.25), GREEN);
    near(color(&film, 1.0, 0.5, 0.25), [255; 3]);
    near(color(&film, 1.0, 0.28, 0.14), [255; 3]);
    near(color(&film, 1.7, 0.5, 0.25), GREEN);

    set(json!({"shape": "circle", "opacity": 50}));
    let film = export(&pc, &content);
    near(color(&film, 1.0, 0.5, 0.25), [128, 191, 128]);
    near(color(&film, 1.0, 0.28, 0.14), GREEN);

    // Chaque mélange suit la même formule que l'atelier, sur un gris moyen.
    let gray = add(&pc, &content, "gris.png", &["-f", "lavfi", "-i", "color=0xC0C0C0:s=400x400", "-frames:v", "1"]);
    set(json!({"shape": "rect", "opacity": 100, "assetId": gray}));
    for (mode, want) in [
        ("screen", [192, 224, 192]),
        ("multiply", [0, 96, 0]),
        ("overlay", [0, 192, 0]),
        ("softlight", [0, 161, 0]),
        ("lighten", [192, 192, 192]),
        ("darken", [0, 128, 0]),
        ("difference", [192, 64, 192]),
    ] {
        set(json!({"mode": mode}));
        let film = export(&pc, &content);
        let seen = color(&film, 1.0, 0.5, 0.25);
        assert!((0..3).all(|i| (seen[i] - want[i]).abs() <= 12), "{mode} : {seen:?} au lieu de {want:?}");
        near(color(&film, 1.0, 0.5, 0.8), GREEN);
        near(color(&film, 1.7, 0.5, 0.25), GREEN);
        assert_eq!(frames(&film), 60, "{mode}");
    }

    // Une vidéo sur fond vert, avec son propre son, qui arrive par la gauche.
    let green = "color=0x00D030:s=400x400:r=30:d=2,drawbox=x=100:y=100:w=200:h=200:c=red:t=fill,format=yuv420p";
    let face = ["-f", "lavfi", "-i", green, "-f", "lavfi", "-i", "sine=500:d=2", "-shortest"];
    let face = add(&pc, &content, "visage.mp4", &face);
    set(
        json!({"mode": "normal", "assetId": face, "key": "green", "volume": 1.0, "entrance": "left", "motionMs": 400, "rotation": 20.0}),
    );
    let film = export(&pc, &content);
    near(color(&film, 1.2, 0.5, 0.25), RED);
    near(color(&film, 1.2, 0.3, 0.17), GREEN);
    near(color(&film, 0.52, 0.5, 0.25), GREEN);
    assert_eq!(frames(&film), 60);
}

#[test]
fn les_textes_et_les_dessins_se_posent_et_s_animent() {
    let pc = pc("Linux");
    let (content, _) = wide(&pc);
    let block = json!({"figure": "block", "color": "#FF0000"});
    let layer = json!({
        "title": "Bloc", "contentId": content, "card": block, "startMs": 500, "durationMs": 1_000,
        "x": 0.5, "y": 0.25, "w": 0.6, "h": 0.2, "entrance": "write", "exit": "none", "motionMs": 500,
    });
    let layer = save(&pc, Kind::Layer, None, layer);
    let set = |value: Value| save(&pc, Kind::Layer, Some(&layer), value);
    // Le bloc se trace de gauche à droite.
    let film = export(&pc, &content);
    assert_eq!(frames(&film), 60);
    near(color(&film, 0.3, 0.5, 0.25), GREEN);
    near(color(&film, 0.76, 0.35, 0.25), RED);
    near(color(&film, 0.76, 0.65, 0.25), GREEN);
    near(color(&film, 1.3, 0.65, 0.25), RED);
    near(color(&film, 1.7, 0.5, 0.25), GREEN);

    // Un texte blanc sur une plaque bleue, tourné, qui grandit d'un point.
    let text =
        json!({"figure": "text", "text": "Un index\nrapide", "size": 0.06, "backing": "plate", "back": "#0000FF"});
    set(json!({"card": text, "entrance": "grow", "rotation": 90.0}));
    let film = export(&pc, &content);
    near(color(&film, 0.52, 0.5, 0.36), GREEN);
    near(color(&film, 1.3, 0.5, 0.36), BLUE);
    // Tournée d'un quart de tour, la plaque n'est plus large de 60 %.
    near(color(&film, 1.3, 0.25, 0.25), if 0.2 * 1920.0 / 1080.0 / 2.0 > 0.25 { BLUE } else { GREEN });

    // Tous les mouvements gardent la durée exacte.
    let ways = ["none", "fade", "left", "right", "up", "down", "pop", "grow", "zoom", "write", "words"];
    let idles = ["none", "zoom", "float", "pulse", "swing"];
    for (i, way) in ways.iter().enumerate() {
        set(
            json!({"entrance": way, "exit": ways[ways.len() - 1 - i], "idle": idles[i % idles.len()], "mode": if i % 3 == 0 { "multiply" } else { "normal" }}),
        );
        let film = export(&pc, &content);
        assert_eq!(frames(&film), 60, "{way}");
        near(color(&film, 1.7, 0.5, 0.25), GREEN);
    }

    // Une image ne s'écrit pas : elle arrive en fondu.
    let gray = add(&pc, &content, "gris.png", &["-f", "lavfi", "-i", "color=white:s=400x400", "-frames:v", "1"]);
    set(json!({"card": null, "assetId": gray, "entrance": "write", "exit": "none", "idle": "none", "rotation": 0.0}));
    let film = export(&pc, &content);
    near(color(&film, 0.76, 0.5, 0.25), [128, 191, 128]);
    near(color(&film, 1.3, 0.5, 0.25), [255; 3]);
}

#[test]
fn un_gif_recommence_tout_seul() {
    let pc = pc("Linux");
    let (content, scene) = wide(&pc);
    let two = "color=red:s=64x64:r=10:d=0.3[a];color=blue:s=64x64:r=10:d=0.3[b];[a][b]concat=n=2,format=rgb8";
    let gif = add(&pc, &content, "anime.GIF", &["-filter_complex", two]);
    let known = pc.workspace.list(Kind::Asset).unwrap().into_iter().find(|a| a["id"] == gif.as_str()).unwrap();
    assert_eq!((known["category"].as_str(), known["durationMs"].as_u64()), (Some("image"), Some(600)));
    let layer = json!({
        "title": "GIF", "contentId": content, "assetId": gif, "startMs": 0, "durationMs": 2_000, "repeat": true,
        "x": 0.5, "y": 0.25, "w": 0.5, "h": 0.28125, "entrance": "none", "exit": "none",
    });
    save(&pc, Kind::Layer, None, layer);
    save(&pc, Kind::Scene, Some(&scene), json!({"assetId": gif}));
    let film = export(&pc, &content);
    assert_eq!(frames(&film), 60);
    for (at, want) in [(0.15, RED), (0.45, BLUE), (0.75, RED), (1.05, BLUE), (1.95, RED)] {
        near(color(&film, at, 0.5, 0.25), want);
        near(color(&film, at, 0.5, 0.8), want);
    }
    // Toutes ses images tiennent dans une grille, pour l'aperçu.
    let name = pc.studio.animation_frames(&gif).unwrap();
    assert!(name.ends_with(".images"));
}

#[test]
fn chaque_effet_et_chaque_couleur_s_exportent() {
    let pc = pc("Linux");
    let (content, scene) = wide(&pc);
    let set = |value: Value| save(&pc, Kind::Scene, Some(&scene), value);
    set(json!({"durationMs": 400}));
    let all = [
        "blur", "glow", "sharpen", "vignette", "grain", "film", "vhs", "glitch", "rgb", "pixel", "scan", "mirror",
        "flip", "shake", "pulse", "flash", "bars",
    ];
    for kind in all {
        set(json!({"effects": [{"kind": kind, "amount": 80}]}));
        assert_eq!(frames(&export(&pc, &content)), 12, "{kind}");
    }
    let every: Vec<_> = all.iter().map(|k| json!({"kind": k, "amount": 60})).collect();
    set(json!({"effects": every, "grade": {"exposure": 20, "filter": "cinema"}}));
    assert_eq!(frames(&export(&pc, &content)), 12);

    set(json!({"effects": [{"kind": "bars", "amount": 100}], "grade": {"filter": "negative"}}));
    let film = export(&pc, &content);
    near(color(&film, 0.2, 0.5, 0.5), [255, 127, 255]);
    near(color(&film, 0.2, 0.5, 0.05), [0, 0, 0]);

    // Une table importée qui échange le rouge et le vert.
    let mut cube = "LUT_3D_SIZE 2\n".to_owned();
    for i in 0..8 {
        cube += &format!("{} {} {}\n", i >> 1 & 1, i & 1, i >> 2 & 1);
    }
    let path = pc.dir.path().join("echange.cube");
    std::fs::write(&path, cube).unwrap();
    let lut = pc.studio.import_table(&path).unwrap()["id"].clone();
    set(json!({"effects": [], "grade": {"lut": lut}}));
    near(color(&export(&pc, &content), 0.2, 0.5, 0.5), [128, 0, 0]);
    std::fs::write(&path, "rien").unwrap();
    assert!(pc.studio.import_table(&path).is_err());
    assert!(pc.studio.table(&Grade { exposure: 400, ..Grade::default() }).is_err());
}

#[test]
fn un_plan_accelere_garde_sa_duree_et_ses_sous_titres() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Vitesse", "captionStyle": "plate"}));
    let two = "color=red:s=108x192:r=30:d=2[a];color=blue:s=108x192:r=30:d=2[b];[a][b]concat=n=2,format=yuv420p";
    let args =
        ["-f", "lavfi", "-i", "aevalsrc=if(gte(t\\,2)\\,0.5*sin(2000*t)\\,0):d=4", "-filter_complex", two, "-shortest"];
    let asset = add(&pc, &content, "code.mp4", &args);
    let captions = json!({"captions": [{"startMs": 2_000, "endMs": 3_000, "text": "Bleu"}]});
    save(&pc, Kind::Asset, Some(&asset), captions);
    let scene = json!({
        "title": "Plan", "contentId": content, "position": 1, "durationMs": 1_000, "assetId": asset, "speed": 4.0, "volume": 1.0,
    });
    let scene = save(&pc, Kind::Scene, None, scene);
    let film = export(&pc, &content);
    assert_eq!(frames(&film), 30);
    near(color(&film, 0.4, 0.5, 0.2), RED);
    near(color(&film, 0.6, 0.5, 0.2), BLUE);
    let montage = pc.studio.montage(&content, Export::new(&Settings::default(), true)).unwrap();
    assert_eq!((montage.captions[0].start_ms, montage.captions[0].end_ms), (500, 750));
    let sound = output(&[], &film, &["-ac", "1", "-ar", "1000", "-f", "s16le", "-"]);
    let loud = |from: usize, to: usize| {
        sound[from * 2..to * 2].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap()
    };
    assert!(loud(0, 400) < 500 && loud(600, 900) > 3_000, "{} {}", loud(0, 400), loud(600, 900));
    // Au ralenti extrême, le son reste lisible par ffmpeg.
    save(&pc, Kind::Scene, Some(&scene), json!({"speed": 0.25}));
    near(color(&export(&pc, &content), 0.9, 0.5, 0.2), RED);
}

/// Niveau moyen de chaque côté, de 0 à 1.
fn sides(film: &Path) -> (f64, f64) {
    let sound = output(&["-ss", "0.3"], film, &["-t", "1", "-ac", "2", "-ar", "48000", "-f", "f32le", "-"]);
    let values: Vec<f64> = sound.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()).into()).collect();
    let level = |side: usize| {
        let all: Vec<f64> = values.iter().skip(side).step_by(2).map(|v| v * v).collect();
        (all.iter().sum::<f64>() / all.len() as f64).sqrt()
    };
    (level(0), level(1))
}

#[test]
fn la_table_de_mixage_agit_sur_chaque_piste() {
    let pc = pc("Linux");
    let (content, _) = wide(&pc);
    let tone = add(&pc, &content, "grave.wav", &["-f", "lavfi", "-i", "sine=100:d=2,volume=4", "-ac", "2"]);
    let cue = json!({"title": "Grave", "contentId": content, "assetId": tone, "track": "music", "durationMs": 2_000});
    save(&pc, Kind::Cue, None, cue);
    let mixed = |lane: Value, more: Value| {
        let mut change = json!({"lanes": [lane], "masterVolume": 1.0, "loudness": null});
        change.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        save(&pc, Kind::Content, Some(&content), change);
        sides(&export(&pc, &content))
    };
    let music = |more: Value| {
        let mut lane = json!({"track": "music", "index": 0});
        lane.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        lane
    };
    let plain = mixed(music(json!({})), json!({}));
    assert!((plain.0 - plain.1).abs() < 0.01 && (plain.0 - 0.25).abs() < 0.01, "{plain:?}");
    let left = mixed(music(json!({"pan": -100})), json!({}));
    assert!(left.1 < 0.005 && left.0 > plain.0, "{left:?}");
    let cut = mixed(music(json!({"lowCut": 400})), json!({}));
    assert!(cut.0 < plain.0 * 0.12, "{cut:?}");
    let bands = json!([{"freq": 100.0, "gain": -12.0}, {"freq": 400.0, "gain": 0.0}, {"freq": 2500.0, "gain": 0.0}, {"freq": 9000.0, "gain": 0.0}]);
    let shelf = mixed(music(json!({"eq": bands})), json!({}));
    // À la fréquence du réglage, une bande de côté fait la moitié de son gain.
    assert!((shelf.0 / plain.0 - 0.5).abs() < 0.06, "{}", shelf.0 / plain.0);
    let half = mixed(music(json!({"compression": 100})), json!({"masterVolume": 0.5}));
    assert!(half.0 > 0.02 && half.0 < plain.0, "{half:?}");

    mixed(music(json!({"volume": 0.2})), json!({"loudness": -20.0}));
    let film = pc.studio.last_export(&content).unwrap();
    let mut listen = Command::new("ffmpeg");
    listen.args(["-hide_banner", "-nostats", "-i"]).arg(film).args(["-af", "ebur128", "-f", "null", "-"]);
    let text = String::from_utf8_lossy(&listen.output().unwrap().stderr).into_owned();
    let text = text.split("Summary:").last().unwrap();
    let lufs: f64 = text.split("I:").last().unwrap().split_whitespace().next().unwrap().parse().unwrap();
    assert!((lufs + 20.0).abs() < 1.0, "{lufs}");
    assert!(pc.studio.loudness(&content).unwrap().lufs < -21.0);
}

/// Une capture comme en font certains bureaux : une seule image clé au début,
/// et un index qui prétend qu'on peut commencer partout.
fn misleading(dir: &Path) -> std::path::PathBuf {
    let two = "color=red:s=320x180:r=15:d=4[a];color=blue:s=320x180:r=15:d=4[b];[a][b]concat=n=2,format=yuv420p";
    let vp8 = ["-c:v", "libvpx", "-deadline", "realtime", "-g", "9999", "-keyint_min", "9999", "-auto-alt-ref", "0"];
    let clusters = ["-cluster_time_limit", "1000"];
    let file = make(dir, "capture.webm", &[&["-filter_complex", two][..], &vp8, &clusters].concat());
    let mut data = std::fs::read(&file).unwrap();
    let find =
        |data: &[u8], id: [u8; 4]| -> Vec<usize> { (0..data.len() - 4).filter(|&i| data[i..i + 4] == id).collect() };
    let segment = find(&data, [0x18, 0x53, 0x80, 0x67])[0] + 4;
    let index = *find(&data, [0x1C, 0x53, 0xBB, 0x6B]).last().unwrap();
    let mut points = Vec::new();
    for at in find(&data, [0x1F, 0x43, 0xB6, 0x75]) {
        // Le temps du groupe suit l'en-tête : E7, sa taille, sa valeur.
        let time = (at + 5..at + 14).find(|&i| data[i] == 0xE7).unwrap();
        let value = data[time + 2..time + 2 + usize::from(data[time + 1] & 0x7F)]
            .iter()
            .fold(0u32, |v, b| v << 8 | u32::from(*b));
        points.extend([0xBB, 0x91, 0xB3, 0x84]);
        points.extend(value.to_be_bytes());
        points.extend([0xB7, 0x89, 0xF7, 0x81, 1, 0xF1, 0x84]);
        points.extend(u32::try_from(at - segment - 8).unwrap().to_be_bytes());
    }
    assert!(points.len() > 19 * 4);
    data.truncate(index);
    data.extend([0x1C, 0x53, 0xBB, 0x6B, 0x10, 0, 0, 0]);
    let size = u32::try_from(points.len()).unwrap() | 0x1000_0000;
    let end = data.len();
    data[end - 4..].copy_from_slice(&size.to_be_bytes());
    data.extend(points);
    let length = (data.len() - segment - 8) as u64 | 0x0100_0000_0000_0000;
    data[segment..segment + 8].copy_from_slice(&length.to_be_bytes());
    std::fs::write(&file, data).unwrap();
    file
}

#[test]
fn une_capture_a_l_index_faux_s_exporte() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Capture"}));
    let file = misleading(pc.dir.path());
    let direct =
        Command::new("ffmpeg").args(["-v", "error", "-ss", "5.2", "-i"]).arg(&file).args(["-f", "null", "-"]).status();
    assert!(!direct.unwrap().success(), "le fichier d'essai devrait poser problème");
    let asset = pc.studio.import(Some(&content), &file, "capture.webm").unwrap()["id"].as_str().unwrap().to_owned();
    for (position, start) in [(1, 5_200), (2, 1_000)] {
        let scene = json!({"title": "Plan", "contentId": content, "position": position, "durationMs": 1_000, "assetId": asset, "inMs": start});
        save(&pc, Kind::Scene, None, scene);
    }
    let film = export(&pc, &content);
    assert_eq!(frames(&film), 60);
    near(color(&film, 0.5, 0.5, 0.5), BLUE);
    near(color(&film, 1.5, 0.5, 0.5), RED);
}
