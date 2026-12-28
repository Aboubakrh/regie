//! Le même montage dans un autre format. `src/domain/formats.ts` suit la même règle : l'aperçu montre ce qui sera exporté.
use super::{
    entity::{Aspect, Layer, Scene},
    picture::Area,
};

/// Largeur et hauteur, le petit côté valant 1.
pub fn sides(aspect: Aspect) -> (f64, f64) {
    match aspect {
        Aspect::Portrait => (1.0, 16.0 / 9.0),
        Aspect::Square => (1.0, 1.0),
        Aspect::Landscape => (16.0 / 9.0, 1.0),
    }
}

/// Un élément qui occupe toute la largeur ou toute la hauteur.
const FULL: f64 = 0.98;

/// Une moitié d'écran en haut devient une moitié à gauche quand l'image se couche, et inversement.
fn turns(w: f64, h: f64, to: Aspect) -> bool {
    let part = |v: f64| (0.35..=0.7).contains(&v);
    match to {
        Aspect::Landscape => w >= FULL && part(h),
        Aspect::Portrait => h >= FULL && part(w),
        Aspect::Square => false,
    }
}

/// Nouvelle place d'un élément, son centre en `x` et `y`, et ce que devient la taille de ses lettres.
pub fn refit((x, y, w, h): (f64, f64, f64, f64), from: Aspect, to: Aspect) -> ((f64, f64, f64, f64), f64) {
    if from == to {
        return ((x, y, w, h), 1.0);
    }
    let ((fw, fh), (tw, th)) = (sides(from), sides(to));
    let shrink = (tw / fw).min(th / fh).min(1.0);
    if w >= FULL && h >= FULL {
        return ((x, y, w, h), shrink);
    }
    if turns(w, h, to) {
        return ((y, x, h, w), shrink);
    }
    // Une image moins haute : tout rapetisse un peu, pour que deux textes voisins ne se touchent pas.
    let base = if th < fh { 0.7 } else { 1.0 };
    let (pw, ph) = (w * fw, h * fh);
    let scale = f64::min(base, (w.max(0.92) * tw / pw).min(h.max(0.92) * th / ph));
    let (nw, nh) = (pw * scale / tw, ph * scale / th);
    // Ce qui était entier à l'écran le reste.
    let keep = |at: f64, before: f64, after: f64| {
        let inside = at - before / 2.0 >= -0.01 && at + before / 2.0 <= 1.01;
        if inside && after <= 1.0 { at.clamp(after / 2.0, 1.0 - after / 2.0) } else { at }
    };
    ((keep(x, w, nw), keep(y, h, nh), nw, nh), scale)
}

pub fn refit_layer(layer: &mut Layer, from: Aspect, to: Aspect) {
    let before = (layer.w, layer.h);
    let ((x, y, w, h), scale) = refit((layer.x, layer.y, layer.w, layer.h), from, to);
    for m in &mut layer.moves {
        let place = refit((m.x, m.y, before.0 * m.size, before.1 * m.size), from, to).0;
        (m.x, m.y) = (place.0, place.1);
    }
    (layer.x, layer.y, layer.w, layer.h) = (x, y, w, h);
    if let Some(card) = &mut layer.card {
        card.size *= scale;
        card.thickness *= scale;
    }
}

pub fn refit_scene(scene: &mut Scene, from: Aspect, to: Aspect) {
    let Area { x, y, w, h } = scene.area;
    if from != to && turns(w, h, to) {
        scene.area = Area { x: y, y: x, w: h, h: w };
    }
}
