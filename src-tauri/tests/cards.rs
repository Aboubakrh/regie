//! L'atelier et l'export dessinent les textes et les figures à l'identique.
//! Après un changement de `src/domain/card.ts`, lance `npm run cartes`.
use regie_lib::domain::{card::Card, entity::Aspect, format::refit, picture::Entrance};
use serde_json::Value;

/// Les deux langages arrondissent parfois un centième autrement.
fn same(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> Vec<String> {
        s.split_inclusive(|c: char| !c.is_ascii_digit() && c != '.').map(str::to_owned).collect()
    };
    let (a, b) = (parts(a), parts(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| {
            let number = |s: &str| s.trim_end_matches(|c: char| !c.is_ascii_digit()).parse::<f64>().ok();
            a == b || matches!((number(a), number(b)), (Some(x), Some(y)) if (x - y).abs() < 0.011)
        })
}

#[test]
fn l_export_dessine_comme_l_atelier() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("cartes.json")).unwrap();
    assert!(cases.len() > 100);
    for case in cases {
        let card: Card = serde_json::from_value(case["card"].clone()).unwrap();
        let entrance: Entrance = serde_json::from_value(case["entrance"].clone()).unwrap();
        let number = |key: &str| case[key].as_f64().unwrap();
        let svg = card.svg((number("w"), number("h")), 1080.0, "F", entrance, (number("shown"), number("at")));
        let wanted = case["svg"].as_str().unwrap();
        assert!(same(&svg, wanted), "{:?}\nexport  {svg}\natelier {wanted}", card.figure);
    }
}

#[test]
fn l_export_place_comme_l_atelier_dans_tous_les_formats() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("formats.json")).unwrap();
    assert_eq!(cases.len(), 72);
    for case in cases {
        let aspect = |key: &str| serde_json::from_value::<Aspect>(case[key].clone()).unwrap();
        let old = |i: usize| case["box"][i].as_f64().unwrap();
        let ((x, y, w, h), scale) = refit((old(0), old(1), old(2), old(3)), aspect("from"), aspect("to"));
        for (key, value) in [("x", x), ("y", y), ("w", w), ("h", h), ("scale", scale)] {
            assert!((case[key].as_f64().unwrap() - value).abs() < 1e-9, "{key} : {case}");
        }
    }
}
