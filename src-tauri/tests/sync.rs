//! Deux instances réelles : deux bases SQLite, de vraies connexions TCP.
mod common;

use common::{Pc, id_of, link, pc, paired};
use regie_lib::domain::entity::Kind;
use serde_json::{Map, Value, json};

fn fields(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn save(pc: &Pc, id: Option<&str>, value: Value) -> String {
    let saved = pc.workspace.save(Kind::Content, id.map(Into::into), fields(value)).unwrap();
    saved["id"].as_str().unwrap().to_owned()
}

fn contents(pc: &Pc) -> Vec<Value> {
    pc.workspace.list(Kind::Content).unwrap()
}

#[test]
fn les_modifications_circulent_dans_les_deux_sens() {
    let (a, b) = paired();
    save(&a, None, json!({"title": "Depuis Linux"}));
    save(&b, None, json!({"title": "Depuis Windows"}));
    a.engine.sync_all();
    assert_eq!(contents(&a).len(), 2);
    assert_eq!(contents(&a), contents(&b));
}

#[test]
fn les_modifications_hors_ligne_de_champs_differents_sont_conservees() {
    let (a, b) = paired();
    let id = save(&a, None, json!({"title": "Gauss"}));
    a.engine.sync_all();
    save(&a, Some(&id), json!({"script": "Bonjour"}));
    save(&b, Some(&id), json!({"status": "ready"}));
    a.engine.sync_all();
    for pc in [&a, &b] {
        assert_eq!(contents(pc)[0]["script"], "Bonjour");
        assert_eq!(contents(pc)[0]["status"], "ready");
    }
}

#[test]
fn suppression_et_annulation_se_propagent() {
    let (a, b) = paired();
    let id = save(&a, None, json!({"title": "À retirer"}));
    a.engine.sync_all();
    b.workspace.remove(Kind::Content, &id).unwrap();
    a.engine.sync_all();
    assert!(contents(&a).is_empty());
    a.workspace.restore(Kind::Content, &id).unwrap();
    a.engine.sync_all();
    assert_eq!(contents(&b).len(), 1);
}

#[test]
fn un_gros_script_passe_en_plusieurs_morceaux() {
    let (a, b) = paired();
    let script = "é".repeat(200_000);
    save(&a, None, json!({"title": "Long", "script": script}));
    a.engine.sync_all();
    assert_eq!(contents(&b)[0]["script"], script);
}

#[test]
fn un_mauvais_code_est_refuse_puis_bloque() {
    let (a, b) = (pc("Linux"), pc("Intrus"));
    let code = a.engine.open_pairing(true);
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..5 {
        assert!(b.engine.pair(&a.address, wrong, true).is_err());
    }
    assert!(b.engine.pair(&a.address, &code, true).is_err(), "le code doit être épuisé");
}

#[test]
fn un_pc_oublie_ne_recoit_plus_rien() {
    let (a, b) = paired();
    let id = serde_json::to_value(a.engine.status().unwrap()).unwrap()["device"]["id"].as_str().unwrap().to_owned();
    b.engine.forget(&id).unwrap();
    save(&b, None, json!({"title": "Privé"}));
    a.engine.sync_all();
    assert!(contents(&a).is_empty());
}

#[test]
fn une_routine_lancee_sur_deux_pc_ne_cree_pas_de_doublon() {
    let (a, b) = paired();
    let today = chrono::Utc::now().date_naive();
    let weekday = chrono::Datelike::weekday(&today).number_from_monday();
    let routine = fields(json!({"title": "Idée", "weekday": weekday, "count": 3}));
    a.workspace.save(Kind::Routine, None, routine).unwrap();
    a.engine.sync_all();
    a.workspace.run_routines(today).unwrap();
    let id = contents(&a)[0]["id"].as_str().unwrap().to_owned();
    save(&a, Some(&id), json!({"title": "Retouchée"}));
    b.workspace.run_routines(today).unwrap();
    a.engine.sync_all();
    assert_eq!(contents(&a).len(), 3);
    assert_eq!(contents(&a), contents(&b));
    assert!(contents(&b).iter().any(|c| c["title"] == "Retouchée"));
}

#[test]
fn les_champs_invalides_sont_refuses() {
    let a = pc("Linux");
    for bad in [json!({"title": " "}), json!({"title": "x", "status": "perdu"}), json!({"title": "x", "inconnu": 1})] {
        assert!(a.workspace.save(Kind::Content, None, fields(bad)).is_err());
    }
}

#[test]
fn trois_pc_partagent_les_memes_contenus() {
    let (a, b, c) = (pc("Bureau"), pc("Portable"), pc("Salon"));
    link(&a, &b, true);
    link(&b, &c, true);
    save(&a, None, json!({"title": "Depuis le bureau"}));
    save(&c, None, json!({"title": "Depuis le salon"}));
    // A et C ne se connaissent pas : B fait le relais.
    a.engine.sync_all();
    b.engine.sync_all();
    a.engine.sync_all();
    assert_eq!(contents(&a).len(), 2);
    assert_eq!(contents(&a), contents(&b));
    assert_eq!(contents(&a), contents(&c));
}

#[test]
fn un_pc_reserve_aux_transferts_ne_voit_aucun_contenu() {
    let (a, b) = (pc("Linux"), pc("Ami"));
    save(&a, None, json!({"title": "Privé"}));
    save(&b, None, json!({"title": "À l'ami"}));
    link(&a, &b, false);
    a.engine.sync_all();
    b.engine.sync_all();
    assert_eq!((contents(&a).len(), contents(&b).len()), (1, 1));

    // Le partage rétabli rattrape tout, dans les deux sens.
    a.engine.set_shares(&id_of(&b), true).unwrap();
    a.engine.sync_all();
    assert_eq!(contents(&a).len(), 2);
    assert_eq!(contents(&a), contents(&b));
}

/// Dépend du réseau de la machine : `cargo test -- --ignored`.
#[test]
#[ignore = "utilise le vrai réseau local"]
fn deux_pc_se_trouvent_et_s_associent_sans_adresse() {
    let (a, b) = (pc("Linux"), pc("Windows"));
    let id = serde_json::to_value(b.engine.status().unwrap()).unwrap()["device"]["id"].as_str().unwrap().to_owned();
    let found = (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let status = serde_json::to_value(a.engine.status().unwrap()).unwrap();
        status["nearby"].as_array().unwrap().iter().any(|d| d["id"] == id.as_str())
    });
    assert!(found, "PC non détecté en 10 s");
    a.engine.pair(&id, &b.engine.open_pairing(true), true).unwrap();
    save(&a, None, json!({"title": "Trouvé tout seul"}));
    a.engine.sync_all();
    assert_eq!(contents(&b).len(), 1);
}
