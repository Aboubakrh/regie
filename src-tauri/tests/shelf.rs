//! Sonothèque, bibliothèque commune et recherche en ligne, avec un faux site Internet. Nécessite ffmpeg.
mod common;

use std::{
    sync::{Arc, Mutex},
    thread,
};

use common::{Pc, make, pc};
use regie_lib::{
    application::online::Finder,
    domain::{
        entity::Kind,
        online::{Medium, Query},
        settings::Settings,
    },
    infrastructure::web::Web,
};
use serde_json::{Value, json};
use tiny_http::{Header, Response, Server};

fn content(pc: &Pc, title: &str) -> String {
    let fields = json!({"title": title}).as_object().unwrap().clone();
    pc.workspace.save(Kind::Content, None, fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn assets(pc: &Pc, content: Option<&str>) -> Vec<Value> {
    let mut all = pc.workspace.list(Kind::Asset).unwrap();
    all.retain(|a| a["contentId"].as_str() == content);
    all
}

#[test]
fn un_bruitage_et_un_fichier_vont_et_viennent() {
    let pc = pc("Linux");
    let video = content(&pc, "Vidéo");
    let pop = pc.studio.use_effect(Some(&video), "pop").unwrap();
    assert_eq!((pop["title"].as_str(), pop["hasAudio"].as_bool()), (Some("Pop.wav"), Some(true)));
    assert!(pop["durationMs"].as_u64().unwrap() > 100 && pop["tags"].as_array().unwrap().len() > 1);
    // Le reprendre ne crée pas de doublon.
    assert_eq!(pc.studio.use_effect(Some(&video), "pop").unwrap()["id"], pop["id"]);
    assert!(pc.studio.use_effect(Some(&video), "../regie").is_err());
    // La page écoute le même son par le lecteur interne, et rien d'inconnu ne sort.
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let get = |path: &str| agent.get(format!("{}/{path}", pc.server.base_url)).call().unwrap();
    let heard = get("bruit/pop").into_body().read_to_vec().unwrap();
    assert!(heard.starts_with(b"RIFF") && heard.len() > 10_000);
    for unknown in ["bruit/inconnu", "ligne/ov-1", "vignette/ov-1"] {
        assert_eq!(get(unknown).status().as_u16(), 404, "{unknown}");
    }
    let sent = agent.post(format!("{}/import/bibliotheque?nom=son.wav", pc.server.base_url)).send(&heard).unwrap();
    assert_eq!(sent.status().as_u16(), 200);
    let common = assets(&pc, None);
    assert_eq!((common.len(), common[0]["title"].as_str()), (1, Some("son.wav")));
    pc.workspace.remove(Kind::Asset, common[0]["id"].as_str().unwrap()).unwrap();
    // Rien ne se place tout seul.
    assert!(pc.workspace.list(Kind::Cue).unwrap().is_empty());

    let kept = pc.studio.copy_asset(pop["id"].as_str().unwrap(), None).unwrap();
    assert!(kept["contentId"].is_null() && kept["id"] != pop["id"] && kept["hash"] == pop["hash"]);
    let other = content(&pc, "Autre");
    let copy = pc.studio.copy_asset(kept["id"].as_str().unwrap(), Some(&other)).unwrap();
    pc.workspace.remove(Kind::Asset, kept["id"].as_str().unwrap()).unwrap();
    assert!(assets(&pc, None).is_empty());
    assert_eq!(assets(&pc, Some(&other))[0]["id"], copy["id"]);
    assert!(pc.vault.path(copy["hash"].as_str().unwrap()).is_some());

    // Deux images différentes du même nom restent deux images.
    for color in ["red", "blue"] {
        let file = make(
            pc.dir.path(),
            "logo.png",
            &["-f", "lavfi", "-i", &format!("color={color}:s=32x32"), "-frames:v", "1"],
        );
        let made = pc.studio.import(Some(if color == "red" { &video } else { &other }), &file, "logo.png").unwrap();
        pc.studio.copy_asset(made["id"].as_str().unwrap(), None).unwrap();
    }
    let mut names: Vec<_> = assets(&pc, None).iter().map(|a| a["title"].as_str().unwrap().to_owned()).collect();
    names.sort();
    assert_eq!(names, ["logo 2.png", "logo.png"]);
    let text = pc.dir.path().join("notes.txt");
    std::fs::write(&text, "x").unwrap();
    assert!(pc.studio.import_shared(&text, "notes.txt").is_err());
}

#[test]
fn la_recherche_en_ligne_garde_ses_reponses_et_range_ce_qu_on_prend() {
    let pc = pc("Linux");
    let video = content(&pc, "Vidéo");
    let sound = std::fs::read(make(pc.dir.path(), "son.mp3", &["-f", "lavfi", "-i", "sine=f=400:d=1"])).unwrap();
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    let (log, root) = (asked.clone(), base.clone());
    thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let mut body = String::new();
            let _ = request.as_reader().read_to_string(&mut body);
            let bearer = request.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.to_string());
            log.lock().unwrap().push(format!(
                "{} {} {body} {}",
                request.method(),
                request.url(),
                bearer.unwrap_or_default()
            ));
            let url = request.url().to_owned();
            let one = |id: &str, license: &str, file: &str| {
                json!({"id": id, "title": "Voix 3 / porte.WAV", "creator": "Awa", "license": license, "license_version": "4.0",
                    "foreign_landing_url": "https://exemple.org/1", "url": format!("{root}/{file}"), "filetype": "mp3",
                    "duration": 1000, "tags": [{"name": "Porte"}, {"name": "porte"}]})
            };
            let answer = if url.starts_with("/audio/") && url.contains("page=2") {
                let _ = request.respond(Response::from_string("{}").with_status_code(429));
                continue;
            } else if url.starts_with("/audio/") {
                let found = [
                    one("aaa-1", "by", "son.mp3"),
                    one("bbb-2", "cc0", "absent.mp3"),
                    one("../mauvais", "cc0", "son.mp3"),
                ];
                json!({"page_count": 3, "results": found})
            } else if url.starts_with("/auth_tokens/register") {
                json!({"client_id": "identifiant", "client_secret": "secret"})
            } else if url.starts_with("/auth_tokens/token") {
                json!({"access_token": "jeton", "expires_in": 3600})
            } else if url.starts_with("/videos/") {
                let film = |w: u32, h: u32, n: &str| json!({"url": format!("{root}/{n}.mp4"), "width": w, "height": h, "thumbnail": format!("{root}/{n}.jpg")});
                json!({"totalHits": 1, "hits": [{"id": 7, "tags": "code, écran", "user": "Ali", "duration": 5, "pageURL": "https://exemple.org/7",
                    "videos": {"large": film(3840, 2160, "large"), "medium": film(1920, 1080, "medium"), "tiny": film(640, 360, "tiny")}}]})
            } else if url == "/son.mp3" {
                let _ = request.respond(Response::from_data(sound.clone()));
                continue;
            } else {
                let _ = request.respond(Response::from_string("").with_status_code(404));
                continue;
            };
            let count = Header::from_bytes("X-RateLimit-Available-anon_search", "7").unwrap();
            let _ = request.respond(Response::from_string(answer.to_string()).with_header(count));
        }
    });
    let dir = pc.dir.path().join("recherches");
    let web = || Arc::new(Web::at(&base, &base, false));
    let finder = Finder::new(pc.studio.clone(), pc.preferences.clone(), web(), dir.clone()).unwrap();
    let ask = |medium, page| Query { medium, text: " Porte ".into(), page, credited: true };

    let page = finder.search(&ask(Medium::Sound, 1)).unwrap();
    assert_eq!((page.found.len(), page.more, page.left), (2, true, Some(7)));
    assert_eq!(page.found[0].credit, "« Voix 3 / porte » par Awa, CC BY 4.0, https://exemple.org/1");
    assert_eq!((page.found[1].credit.as_str(), page.found[0].tags.len()), ("", 1));
    let first = asked.lock().unwrap()[0].clone();
    assert!(
        first.contains("q=door") && first.contains("source=freesound") && first.contains("license=cc0%2Cpdm%2Cby"),
        "{first}"
    );
    // La même recherche ne repart pas sur Internet, même après un redémarrage.
    let again = Finder::new(pc.studio.clone(), pc.preferences.clone(), web(), dir).unwrap();
    assert_eq!(again.search(&ask(Medium::Sound, 1)).unwrap().found, page.found);
    assert_eq!(asked.lock().unwrap().len(), 1);

    assert!(again.preview("ov-aaa-1").unwrap().exists());
    assert!(again.preview("ov-bbb-2").unwrap_err().to_string().contains("plus en ligne"));
    assert!(again.preview("jamais-vu").is_err());
    let taken = again.take(Some(&video), "ov-aaa-1").unwrap();
    assert_eq!(
        (taken["title"].as_str(), taken["contentId"].as_str()),
        (Some("Voix 3 porte.mp3"), Some(video.as_str()))
    );
    assert!(taken["credit"].as_str().unwrap().contains("Awa"));
    assert!(pc.workspace.list(Kind::Cue).unwrap().is_empty(), "un son trouvé ne se place pas seul");

    let refused = again.search(&ask(Medium::Sound, 2)).unwrap_err().to_string();
    assert!(refused.contains("10 recherches"), "{refused}");
    assert!(again.search(&ask(Medium::Video, 1)).unwrap_err().to_string().contains("clé Pixabay"));
    assert!(again.register("incomplet").is_err());
    again.register(" moi@exemple.org ").unwrap();
    assert_eq!(pc.preferences.get().openverse_id, "identifiant");
    let music = again.search(&ask(Medium::Music, 1)).unwrap();
    assert_eq!(music.found.len(), 2);
    assert!(asked.lock().unwrap().last().unwrap().contains("Bearer jeton"));

    pc.preferences.save(Settings { pixabay_key: "123-abc".into(), ..pc.preferences.get() }).unwrap();
    let film = &again.search(&ask(Medium::Video, 1)).unwrap().found[0];
    assert!(film.url.ends_with("medium.mp4") && film.preview.ends_with("tiny.mp4") && film.id == "pv-7");
    assert!(pc.preferences.save(Settings { pixabay_key: "a b&c".into(), ..pc.preferences.get() }).is_err());
}
