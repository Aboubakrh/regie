//! Production vidéo avec de vrais fichiers. Nécessite ffmpeg.
mod common;

use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    process::Command,
};

use common::{Pc, make, paired, pc, wait_for};
use regie_lib::{application::ports::MediaExchange, domain::entity::Kind};
use serde_json::{Value, json};

fn save(pc: &Pc, kind: Kind, id: Option<&str>, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, id.map(Into::into), fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn list(pc: &Pc, kind: Kind) -> Vec<Value> {
    pc.workspace.list(kind).unwrap()
}

fn video(pc: &Pc, name: &str, color: &str, seconds: &str) -> std::path::PathBuf {
    let source = format!("color=c={color}:s=320x240:r=30:d={seconds}");
    let tone = format!("sine=frequency=440:duration={seconds}");
    make(
        pc.dir.path(),
        name,
        &["-f", "lavfi", "-i", &source, "-f", "lavfi", "-i", &tone, "-pix_fmt", "yuv420p", "-shortest"],
    )
}

fn voice(pc: &Pc, name: &str, seconds: &str) -> std::path::PathBuf {
    make(pc.dir.path(), name, &["-f", "lavfi", "-i", &format!("sine=frequency=200:duration={seconds}")])
}

/// Couleur moyenne d'une image de la vidéo.
fn color_at(path: &std::path::Path, second: &str) -> [u8; 3] {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", second, "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", "scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap()
        .stdout;
    [out[0], out[1], out[2]]
}

#[test]
fn du_script_a_la_video_assemblee() {
    let pc = pc("Linux");
    let content = save(
        &pc,
        Kind::Content,
        None,
        json!({
            "title": "Docker : la suite",
            "script": "Ton code est bon et il marche chez toi.\nRegarde.\nVoici la vraie solution en trois étapes simples.",
        }),
    );
    // Un fichier arrivé avant le découpage doit trouver son plan ensuite.
    pc.studio.import(Some(&content), &video(&pc, "plan-02.mp4", "lime", "1"), "plan-02.mp4").unwrap();
    assert_eq!(pc.studio.split_script(&content).unwrap(), 3);
    assert!(pc.studio.split_script(&content).is_err(), "ne remplace jamais des plans existants");

    pc.studio.import(Some(&content), &video(&pc, "plan-01.mp4", "red", "1"), "plan-01.mp4").unwrap();
    pc.studio.import(Some(&content), &voice(&pc, "voix.wav", "6"), "voix.wav").unwrap();
    let scenes = list(&pc, Kind::Scene);
    assert!(scenes[0]["assetId"].is_string() && scenes[1]["assetId"].is_string());
    assert!(scenes[2]["assetId"].is_null());
    assert_eq!(list(&pc, Kind::Cue)[0]["durationMs"], 6_000);

    pc.studio.fit_to_voice(&content).unwrap();
    let total: u64 = list(&pc, Kind::Scene).iter().map(|s| s["durationMs"].as_u64().unwrap()).sum();
    assert_eq!(total, 6_000);

    assert!(pc.studio.render(&content, false).unwrap_err().to_string().contains("n’a pas d’image"));
    pc.studio.render(&content, true).unwrap();
    assert!(pc.studio.render(&content, true).is_err(), "un seul assemblage à la fois");
    wait_for("assemblage", || !pc.messages.lock().unwrap().is_empty());
    let output = pc.dir.path().join("projets/Docker la suite/Montages/Docker la suite v1 brouillon.mp4");
    assert!(output.exists(), "{:?}", pc.messages.lock().unwrap());

    let render = list(&pc, Kind::Asset).into_iter().find(|a| a["origin"] == "render").unwrap();
    assert!((5_950..6_100).contains(&render["durationMs"].as_u64().unwrap()), "{render}");
    assert_eq!((&render["width"], &render["height"]), (&json!(540), &json!(960)));
    assert_eq!(render["hasAudio"], true);
    let [r, g, _] = color_at(&output, "0.5");
    assert!(r > 200 && g < 60, "le plan 1 est rouge");
    // Plus long que sa source : la dernière image reste affichée.
    let second = list(&pc, Kind::Scene)[0]["durationMs"].as_u64().unwrap() as f64 / 1_000.0 + 0.3;
    let [r, g, _] = color_at(&output, &second.to_string());
    assert!(g > 200 && r < 60, "le plan 2 est vert");
}

#[test]
fn le_dossier_surveille_attend_la_fin_de_l_ecriture_et_remplace_les_versions() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Index SQL"}));
    save(&pc, Kind::Scene, None, json!({"title": "Plan", "contentId": content, "position": 1}));
    let folder = pc.studio.folder(&content).unwrap();
    let bytes = fs::read(video(&pc, "source.mp4", "blue", "2")).unwrap();

    // La moitié du fichier, comme un rendu en cours.
    fs::write(folder.join("plan-1.mp4"), &bytes[..bytes.len() / 2]).unwrap();
    wait_for("rendu visible", || !pc.studio.jobs.all().is_empty());
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(list(&pc, Kind::Asset).is_empty(), "un fichier incomplet n'entre pas");

    fs::write(folder.join("plan-1.mp4"), &bytes).unwrap();
    wait_for("import", || list(&pc, Kind::Scene)[0]["assetId"].is_string());
    let first = list(&pc, Kind::Asset)[0].clone();

    fs::copy(video(&pc, "source2.mp4", "red", "3"), folder.join("plan-1.mp4")).unwrap();
    wait_for("nouvelle version", || list(&pc, Kind::Asset)[0]["version"] == 2);
    let assets = list(&pc, Kind::Asset);
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0]["id"], first["id"], "le plan garde le même fichier, mis à jour");
    assert_ne!(assets[0]["hash"], first["hash"]);
}

#[test]
fn les_fichiers_passent_d_un_pc_a_l_autre_et_reprennent_apres_une_coupure() {
    let (a, b) = paired();
    let content = save(&a, Kind::Content, None, json!({"title": "Gros fichiers"}));
    let big: Vec<u8> = (0..3_000_000u32).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    let path = a.dir.path().join("projet.zip");
    fs::write(&path, &big).unwrap();
    let asset = a.studio.import(Some(&content), &path, "projet.zip").unwrap();
    let hash = asset["hash"].as_str().unwrap();
    a.engine.sync_all();
    wait_for("fiche reçue", || list(&b, Kind::Asset).len() == 1);

    // Début déjà reçu avant une coupure.
    if b.vault.path(hash).is_none() && b.vault.partial_size(hash) == 0 {
        b.studio.open_partial(hash).unwrap().write_all(&big[..5_000_000]).unwrap();
    }
    wait_for("fichier reçu", || {
        a.engine.exchange_files();
        b.vault.path(hash).is_some()
    });
    assert_eq!(fs::read(b.vault.path(hash).unwrap()).unwrap(), big);
    assert!(b.studio.jobs.all().is_empty());

    // Dans l'autre sens, avec la même connexion ouverte par A.
    let back = b.studio.import(Some(&content), &voice(&b, "voix.wav", "1"), "voix.wav").unwrap();
    a.engine.sync_all();
    wait_for("retour", || {
        a.engine.exchange_files();
        a.vault.path(back["hash"].as_str().unwrap()).is_some()
    });
}

#[test]
fn le_lecteur_lit_une_plage_et_accepte_un_fichier_glisse() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Lecture"}));
    let bytes = fs::read(video(&pc, "clip.mp4", "red", "1")).unwrap();
    let base = pc.server.base_url.strip_prefix("http://").unwrap();
    let (host, token) = base.split_once('/').unwrap();
    let ask = |head: String, body: &[u8]| {
        let mut stream = TcpStream::connect(host).unwrap();
        stream.write_all(format!("{head}\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).unwrap();
        let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&out[..split]).into_owned(), out[split + 4..].to_vec())
    };

    let post =
        format!("POST /{token}/import/{content}?nom=sc%C3%A8ne%201.mp4 HTTP/1.1\r\nContent-Length: {}", bytes.len());
    let (head, body) = ask(post, &bytes);
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    let asset: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(asset["title"], "scène 1.mp4");

    let hash = asset["hash"].as_str().unwrap();
    let (head, body) = ask(format!("GET /{token}/fichier/{hash} HTTP/1.1\r\nRange: bytes=10-19"), &[]);
    assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Length: 10"), "{head}");
    assert_eq!(body, &bytes[10..20]);
    let (head, _) = ask(format!("GET /mauvais/fichier/{hash} HTTP/1.1"), &[]);
    assert!(head.starts_with("HTTP/1.1 403"));
    let (head, _) = ask(format!("GET /{token}/fichier/..%2Fregie.db HTTP/1.1"), &[]);
    assert!(head.starts_with("HTTP/1.1 404"));

    wait_for("aperçus", || serde_json::to_value(pc.studio.library().unwrap()).unwrap()["proxies"][0] == hash);
    assert!(!pc.studio.waveform(hash).is_empty());
}

#[test]
fn l_assemblage_suit_les_reglages() {
    let pc = pc("Linux");
    let mut settings = pc.preferences.get();
    settings.fps = 60;
    settings.words_per_minute = 100;
    pc.preferences.save(settings).unwrap();
    let content = save(&pc, Kind::Content, None, json!({"title": "Réglages", "script": "un deux trois quatre cinq."}));
    pc.studio.split_script(&content).unwrap();
    assert_eq!(list(&pc, Kind::Scene)[0]["durationMs"], 3_000);
    pc.studio.import(Some(&content), &video(&pc, "plan-1.mp4", "red", "3"), "plan-1.mp4").unwrap();
    pc.studio.render(&content, false).unwrap();
    wait_for("assemblage", || list(&pc, Kind::Asset).iter().any(|a| a["origin"] == "render"));
    let film = pc.studio.folder(&content).unwrap().join("Montages/Réglages v1.mp4");
    let probe = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=r_frame_rate", "-of", "csv=p=0"])
        .arg(film)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "60/1");
}

#[test]
fn la_ligne_de_temps_montre_le_debut_et_la_fin_de_chaque_bloc() {
    let pc = pc("Linux");
    let content = save(&pc, Kind::Content, None, json!({"title": "Blocs"}));
    let source = "color=red:s=320x568:d=1[a];color=blue:s=320x568:d=1[b];[a][b]concat";
    let file = make(pc.dir.path(), "bloc.mp4", &["-f", "lavfi", "-i", source, "-pix_fmt", "yuv420p"]);
    let asset = pc.studio.import(Some(&content), &file, "bloc.mp4").unwrap();
    let hash = asset["hash"].as_str().unwrap();
    wait_for("la version légère", || pc.vault.preview(hash, regie_lib::application::ports::Preview::Proxy).exists());
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let ask = |at: &str| agent.get(format!("{}/instant/{hash}.{at}", pc.server.base_url)).call().unwrap();
    for (at, main) in [("0", 0), ("1700", 2)] {
        let image = pc.dir.path().join(format!("{at}.jpg"));
        std::fs::write(&image, ask(at).into_body().read_to_vec().unwrap()).unwrap();
        assert!(color_at(&image, "0")[main] > 180, "à {at} ms : {:?}", color_at(&image, "0"));
    }
    for wrong in ["60000", "abc"] {
        assert_eq!(ask(wrong).status().as_u16(), 404, "{wrong}");
    }
}
