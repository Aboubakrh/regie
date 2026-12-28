//! Un modèle garde l'habillage d'une vidéo et le reprend pour une autre.
mod common;

use common::{Pc, make, pc};
use regie_lib::domain::entity::Kind;
use serde_json::{Value, json};

fn save(pc: &Pc, kind: Kind, value: Value) -> String {
    let fields = value.as_object().unwrap().clone();
    pc.workspace.save(kind, None, fields).unwrap()["id"].as_str().unwrap().to_owned()
}

fn of(pc: &Pc, kind: Kind, content: &str) -> Vec<Value> {
    let mut all = pc.workspace.list(kind).unwrap();
    all.retain(|v| v["contentId"] == content);
    all.sort_by(|a, b| a["position"].as_f64().partial_cmp(&b["position"].as_f64()).unwrap());
    all
}

/// Une vidéo finie : intro, deux plans, fin, un titre, un logo et une musique.
fn finished(pc: &Pc) -> (String, Vec<String>) {
    let look =
        json!({"title": "Première", "captionStyle": "plate", "endingMs": 800, "hashtags": "#dev", "aspect": "square"});
    let content = save(pc, Kind::Content, look);
    let image = |name: &str, color: &str| {
        let source = format!("color=c={color}:s=108x192");
        let file = make(pc.dir.path(), name, &["-f", "lavfi", "-i", &source, "-frames:v", "1"]);
        pc.studio.import(Some(&content), &file, name).unwrap()["id"].as_str().unwrap().to_owned()
    };
    let (intro, logo) = (image("intro.png", "red"), image("logo.png", "blue"));
    let song = make(pc.dir.path(), "musique.wav", &["-f", "lavfi", "-i", "sine=frequency=300:duration=3"]);
    let song = pc.studio.import(Some(&content), &song, "musique.wav").unwrap()["id"].as_str().unwrap().to_owned();
    for cue in pc.workspace.list(Kind::Cue).unwrap() {
        pc.workspace.remove(Kind::Cue, cue["id"].as_str().unwrap()).unwrap();
    }
    let plan = |position: f64, asset: Option<&str>, length: u64| {
        let plan = json!({"title": "Plan", "contentId": content, "position": position, "assetId": asset, "durationMs": length, "narration": "Ancien texte", "transition": "fade"});
        save(pc, Kind::Scene, plan)
    };
    let scenes = vec![
        plan(1.0, Some(&intro), 2_000),
        plan(2.0, None, 4_000),
        plan(3.0, None, 4_000),
        plan(4.0, Some(&intro), 3_000),
    ];
    save(
        pc,
        Kind::Layer,
        json!({"title": "logo.png", "contentId": content, "assetId": logo, "startMs": 0, "durationMs": 13_000}),
    );
    save(
        pc,
        Kind::Layer,
        json!({"title": "Abonne-toi", "contentId": content, "card": {"text": "Abonne-toi"}, "startMs": 10_500, "durationMs": 2_000}),
    );
    save(
        pc,
        Kind::Cue,
        json!({"title": "musique", "contentId": content, "assetId": song, "track": "music", "durationMs": 13_000, "repeat": true}),
    );
    (content, scenes)
}

#[test]
fn la_video_suivante_est_deja_habillee() {
    let pc = pc("Linux");
    let (first, scenes) = finished(&pc);
    let template = pc.studio.save_template(&first, " Mon format ", &[scenes[0].clone(), scenes[3].clone()]).unwrap();
    assert_eq!(template["title"], "Mon format");
    assert_eq!(template["scenes"][1]["scene"]["narration"], "");
    // Le modèle vit sans sa vidéo d'origine.
    pc.workspace.remove(Kind::Content, &first).unwrap();

    let script =
        "Une première phrase assez longue pour faire un plan entier.\nUne deuxième phrase, elle aussi assez longue.";
    let next = save(&pc, Kind::Content, json!({"title": "Suivante", "script": script}));
    let applied = pc.studio.apply_template(&next, template["id"].as_str().unwrap(), true).unwrap();
    assert_eq!(applied.missing, 0);
    let plans = of(&pc, Kind::Scene, &next);
    assert_eq!(plans.len(), 4);
    assert!(plans[0]["assetId"].is_string() && plans[3]["assetId"].is_string() && plans[1]["assetId"].is_null());
    assert_eq!((&plans[1]["transition"], &plans[1]["state"]), (&json!("fade"), &json!("todo")));
    assert!(plans[1]["narration"].as_str().unwrap().contains("première"));
    let total: u64 = plans.iter().map(|p| p["durationMs"].as_u64().unwrap()).sum();
    let layers = of(&pc, Kind::Layer, &next);
    let named = |title: &str| layers.iter().find(|l| l["title"] == title).unwrap();
    assert_eq!(named("logo.png")["durationMs"], total);
    assert_eq!(named("Abonne-toi")["startMs"], total - 2_500);
    assert_eq!(of(&pc, Kind::Cue, &next)[0]["durationMs"], total);
    let content = pc.workspace.list(Kind::Content).unwrap().into_iter().find(|c| c["id"] == next.as_str()).unwrap();
    assert_eq!(
        (&content["captionStyle"], &content["endingMs"], &content["aspect"]),
        (&json!("plate"), &json!(800), &json!("square"))
    );
    // Les fichiers ont été copiés dans la nouvelle vidéo.
    assert_eq!(of(&pc, Kind::Asset, &next).len(), 3);
}

#[test]
fn un_montage_deja_fait_recoit_son_debut_et_sa_fin() {
    let pc = pc("Linux");
    let (first, scenes) = finished(&pc);
    let template = pc.studio.save_template(&first, "Format", &[scenes[0].clone(), scenes[3].clone()]).unwrap();
    let next = save(&pc, Kind::Content, json!({"title": "Suivante", "hashtags": "#à moi"}));
    let own = save(
        &pc,
        Kind::Scene,
        json!({"title": "Plan", "contentId": next, "position": 1, "durationMs": 6_000, "backdrop": "#1B1C1E"}),
    );
    let text = save(
        &pc,
        Kind::Layer,
        json!({"title": "Texte", "contentId": next, "card": {"text": "Moi"}, "startMs": 1_000, "durationMs": 1_000}),
    );
    let applied = pc.studio.apply_template(&next, template["id"].as_str().unwrap(), false).unwrap();
    let plans = of(&pc, Kind::Scene, &next);
    assert_eq!(plans.len(), 3);
    assert_eq!(plans[1]["id"], own.as_str());
    let layers = of(&pc, Kind::Layer, &next);
    let mine = layers.iter().find(|l| l["id"] == text.as_str()).unwrap();
    assert_eq!(mine["startMs"], 3_000);
    assert!(layers.iter().all(|l| l["id"] == text.as_str() || l["lane"].as_u64() > mine["lane"].as_u64()));
    let content = pc.workspace.list(Kind::Content).unwrap().into_iter().find(|c| c["id"] == next.as_str()).unwrap();
    assert_eq!(content["hashtags"], "#à moi");
    assert_eq!(applied.changed.len(), 2);
}
