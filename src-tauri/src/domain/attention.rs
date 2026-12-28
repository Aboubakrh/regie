//! Où regarder dans une vidéo : là où l'écran change, ou là où se trouve le visage.
//! Le résultat est une suite de points de cadrage, que l'on peut ensuite retoucher à la main.
use super::picture::Framing;

/// Images par seconde et largeur regardées.
pub const ACTION_FPS: u32 = 6;
pub const FACE_FPS: u32 = 2;
pub const ACTION_WIDTH: u32 = 320;
pub const FACE_WIDTH: u32 = 640;

/// Rectangle en fractions de l'image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Zone {
    fn with(self, o: Zone) -> Zone {
        Zone { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    fn size(self) -> (f64, f64) {
        (self.x1 - self.x0, self.y1 - self.y0)
    }
    fn center(self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
}

/// Ce qui a changé entre deux images.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Nothing,
    Here(Zone),
    /// Une autre fenêtre, un défilement, une vidéo : rien de précis à montrer.
    Everywhere,
}

/// Côté d'une case, en pixels de l'image réduite.
const CELL: usize = 8;
/// Écart de gris en dessous duquel ce n'est que du bruit de compression.
const NOISE: u8 = 14;
/// Au-delà de cette part de l'image, le changement est général.
const WIDESPREAD: f64 = 0.35;
/// Une zone plus grande que cela ne gagne rien à être agrandie.
const WIDEST: f64 = 0.6;

pub fn change(before: &[u8], after: &[u8], (w, h): (usize, usize)) -> Change {
    let (columns, rows) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut cells = vec![0u32; columns * rows];
    for (i, (a, b)) in before.iter().zip(after).enumerate() {
        if a.abs_diff(*b) > NOISE {
            cells[i / w / CELL * columns + i % w / CELL] += 1;
        }
    }
    let active: Vec<(usize, usize)> =
        cells.iter().enumerate().filter(|(_, n)| **n > 1).map(|(i, _)| (i % columns, i / columns)).collect();
    if active.is_empty() {
        return Change::Nothing;
    }
    if active.len() as f64 > WIDESPREAD * cells.len() as f64 {
        return Change::Everywhere;
    }
    // Une horloge dans un coin ne doit pas élargir la zone : on garde la plus grande part groupée.
    let middle = |mut all: Vec<usize>| {
        all.sort_unstable();
        all[all.len() / 2]
    };
    let (mx, my) = (middle(active.iter().map(|c| c.0).collect()), middle(active.iter().map(|c| c.1).collect()));
    let (reach_x, reach_y) = ((columns as f64 * WIDEST / 2.0) as usize, (rows as f64 * WIDEST / 2.0) as usize);
    let near: Vec<_> = active.iter().filter(|(x, y)| x.abs_diff(mx) <= reach_x && y.abs_diff(my) <= reach_y).collect();
    if near.len() * 10 < active.len() * 7 {
        return Change::Everywhere;
    }
    let zone = |&&(x, y): &&(usize, usize)| Zone {
        x0: (x * CELL) as f64 / w as f64,
        y0: (y * CELL) as f64 / h as f64,
        x1: ((x + 1) * CELL).min(w) as f64 / w as f64,
        y1: ((y + 1) * CELL).min(h) as f64 / h as f64,
    };
    Change::Here(near.iter().map(zone).reduce(Zone::with).expect("au moins une case"))
}

/// Un moment où tout se passe au même endroit.
#[derive(Debug, Clone, Copy)]
struct Scene {
    zone: Zone,
    start: u64,
    last: u64,
    /// L'image a changé en entier juste après.
    broken: bool,
}

/// Le regard se pose au moins ce temps-là : plus court, l'image donnerait le tournis.
const SHORTEST: u64 = 1_200;
/// Sans rien de neuf pendant ce temps, l'image revient en entier.
const STILL: u64 = 3_500;
const REST: u64 = 1_800;
/// Le mouvement commence un peu avant l'action, et dure ce temps.
const AHEAD: u64 = 350;
const TRAVEL: u64 = 650;
/// Place laissée autour de l'action.
const ROOM: f64 = 0.14;

/// Points de cadrage qui suivent l'action. `shown` : part du fichier visible au zoom 1, en largeur et en hauteur.
pub fn follow_action(changes: &[(u64, Change)], shown: (f64, f64), end: u64) -> Vec<Framing> {
    let mut scenes: Vec<Scene> = Vec::new();
    for &(at, change) in changes {
        match change {
            Change::Nothing => {}
            Change::Everywhere => {
                if let Some(last) = scenes.last_mut() {
                    last.broken = true;
                }
            }
            Change::Here(zone) => {
                let joined = scenes.last().filter(|s| !s.broken && at - s.last <= STILL).map(|s| s.zone.with(zone));
                match (joined.filter(|z| z.size().0 <= WIDEST && z.size().1 <= WIDEST), scenes.last_mut()) {
                    (Some(zone), Some(last)) => (last.zone, last.last) = (zone, at),
                    _ => scenes.push(Scene { zone, start: at, last: at, broken: false }),
                }
            }
        }
    }
    // La souris qui traverse l'écran laisse des moments très courts : on n'en garde que l'arrivée.
    let starts: Vec<u64> = scenes.iter().skip(1).map(|s| s.start).chain([end]).collect();
    let mut kept = scenes.iter().zip(&starts).filter(|(s, next)| *next - s.start >= SHORTEST).map(|(s, _)| *s);
    let mut points: Vec<Framing> = Vec::new();
    let mut view = Framing::default();
    let mut go = |at: u64, view: &mut Framing, next: Framing| {
        let near = (view.x - next.x).abs() < 0.03
            && (view.y - next.y).abs() < 0.03
            && (view.zoom / next.zoom - 1.0).abs() < 0.08;
        if near {
            return;
        }
        let from = at.saturating_sub(AHEAD).max(points.last().map_or(0, |p| p.at_ms + 1));
        points.push(Framing { at_ms: from, ..*view });
        points.push(Framing { at_ms: from + TRAVEL, ..next });
        *view = next;
    };
    let mut current = kept.next();
    while let Some(scene) = current {
        let next = kept.next();
        let ((x, y), (w, h)) = (scene.zone.center(), scene.zone.size());
        // Jamais moins d'un cinquième du fichier : au-delà, les lettres deviennent floues.
        let closest = (shown.0.min(shown.1) / 0.2).clamp(1.0, 2.2);
        let zoom = (shown.0 / (w + ROOM)).min(shown.1 / (h + ROOM)).clamp(1.0, closest);
        let zoom = if zoom < 1.15 { 1.0 } else { (zoom * 20.0).round() / 20.0 };
        go(scene.start, &mut view, Framing { at_ms: 0, x: tidy(x), y: tidy(y), zoom });
        let until = next.map_or(end, |n| n.start);
        if (scene.broken || until.saturating_sub(scene.last) > STILL) && until > scene.last + REST {
            let wide = Framing { zoom: 1.0, ..view };
            go(if scene.broken { scene.last + AHEAD } else { scene.last + REST }, &mut view, wide);
        }
        current = next;
    }
    points.retain(|p| p.at_ms < end);
    points
}

fn tidy(v: f64) -> f64 {
    (v * 1_000.0).round() / 1_000.0
}

/// Points de cadrage qui gardent le visage au centre. `faces` : son milieu à chaque instant, s'il est vu.
/// `side` : part du fichier visible, en largeur et en hauteur. `None` si le visage est trop rarement là.
pub fn follow_face(faces: &[(u64, Option<(f64, f64)>)], side: (f64, f64), zoom: f64) -> Option<Vec<Framing>> {
    let seen: Vec<(u64, f64, f64)> = faces.iter().filter_map(|(at, f)| f.map(|(x, y)| (*at, x, y))).collect();
    if seen.is_empty() || seen.len() * 4 < faces.len() {
        return None;
    }
    let middle = |all: &[(u64, f64, f64)]| {
        let of = |pick: fn(&(u64, f64, f64)) -> f64| {
            let mut v: Vec<f64> = all.iter().map(pick).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        (of(|s| s.1), of(|s| s.2))
    };
    // Un cadreur ne bouge pas pour un hochement de tête : il attend que le visage quitte le milieu.
    let calm = (side.0 * 0.16, side.1 * 0.16);
    let framing = |at_ms, (x, y): (f64, f64)| Framing { at_ms, x: tidy(x), y: tidy(y + side.1 * 0.08), zoom };
    let mut at = middle(&seen[..seen.len().min(5)]);
    let mut points = vec![framing(0, at)];
    for i in 0..seen.len() {
        let around = &seen[i.saturating_sub(1)..(i + 3).min(seen.len())];
        let now = middle(around);
        if (now.0 - at.0).abs() <= calm.0 && (now.1 - at.1).abs() <= calm.1 {
            continue;
        }
        let from = seen[i].0.saturating_sub(AHEAD).max(points.last().map_or(0, |p| p.at_ms + 1));
        points.push(framing(from, at));
        points.push(framing(from + TRAVEL + 150, now));
        at = now;
    }
    if points.len() == 1 {
        return Some(points);
    }
    points.dedup_by(|b, a| a.x == b.x && a.y == b.y && b.at_ms == a.at_ms);
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (320, 180);

    /// Écran gris avec un carré clair.
    fn screen(square: Option<(usize, usize, usize)>) -> Vec<u8> {
        let mut image = vec![90; SIZE.0 * SIZE.1];
        if let Some((x, y, side)) = square {
            for row in y..y + side {
                image[row * SIZE.0 + x..row * SIZE.0 + x + side].fill(220);
            }
        }
        image
    }

    #[test]
    fn trouve_ce_qui_change() {
        let empty = screen(None);
        assert_eq!(change(&empty, &empty, SIZE), Change::Nothing);
        assert_eq!(change(&empty, &vec![200; SIZE.0 * SIZE.1], SIZE), Change::Everywhere);
        let Change::Here(zone) = change(&empty, &screen(Some((240, 120, 24))), SIZE) else { panic!() };
        let (x, y) = zone.center();
        assert!((x - 0.7875).abs() < 0.02 && (y - 0.733).abs() < 0.03, "{zone:?}");
    }

    fn here(x: f64, y: f64) -> Change {
        Change::Here(Zone { x0: x - 0.02, y0: y - 0.02, x1: x + 0.02, y1: y + 0.02 })
    }

    #[test]
    fn zoome_sur_l_action_puis_revient() {
        // Rien, puis des frappes en haut à gauche de 3 à 6 s, puis plus rien jusqu'à 15 s.
        let changes: Vec<_> = (0..90)
            .map(|i| (i * 1_000 / 6, if (18..36).contains(&i) { here(0.25, 0.3) } else { Change::Nothing }))
            .collect();
        let points = follow_action(&changes, (1.0, 1.0), 15_000);
        assert_eq!(points.len(), 4, "{points:?}");
        assert_eq!((points[0].zoom, points[0].at_ms), (1.0, 2_650));
        assert!(points[1].zoom > 2.0 && (points[1].x - 0.25).abs() < 0.01);
        assert_eq!(points[3].zoom, 1.0);
        assert!(points[2].at_ms > 7_000 && points[2].at_ms < 8_000);
    }

    #[test]
    fn ignore_la_souris_qui_passe() {
        // Elle traverse l'écran en une seconde, puis clique à droite.
        let mut changes: Vec<_> = (0..6).map(|i| (i * 166, here(0.1 + 0.15 * i as f64, 0.5))).collect();
        changes.extend((6..20).map(|i| (i * 166, here(0.9, 0.5))));
        let points = follow_action(&changes, (0.32, 1.0), 6_000);
        let looks: Vec<f64> = points.iter().map(|p| p.x).collect();
        assert!(looks[1..].iter().all(|x| *x > 0.7), "{points:?}");
        assert!(points.windows(2).all(|p| p[0].at_ms < p[1].at_ms));
    }

    #[test]
    fn suit_un_visage_sans_trembler() {
        let still: Vec<_> = (0..40).map(|i| (i * 500, Some((0.6 + 0.01 * f64::from((i % 3) as u8), 0.4)))).collect();
        assert_eq!(follow_face(&still, (0.32, 1.0), 1.0).unwrap().len(), 1);
        let moves: Vec<_> = (0..40).map(|i| (i * 500, Some((if i < 20 { 0.3 } else { 0.7 }, 0.4)))).collect();
        let points = follow_face(&moves, (0.32, 1.0), 1.0).unwrap();
        assert_eq!(points.len(), 3, "{points:?}");
        assert!(points[2].x == 0.7 && points[1].at_ms > 9_000 && points[2].at_ms < 11_000);
        assert!(follow_face(&[(0, None), (500, None)], (1.0, 1.0), 1.0).is_none());
    }
}
