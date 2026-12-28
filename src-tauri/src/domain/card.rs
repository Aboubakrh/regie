//! Textes et dessins posés sur la vidéo, décrits en SVG.
//! `src/domain/card.ts` écrit le même SVG : l'atelier montre ce qui sera exporté.
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use super::{code::Code, picture::Entrance};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Figure {
    #[default]
    Text,
    /// Pictogramme, dessiné par `Card::path` dans un carré de 256.
    Icon,
    Arrow,
    Curve,
    Line,
    Box,
    Circle,
    Block,
    Check,
    Cross,
    /// Éditeur de code, réglé par `Card::code`.
    Code,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Font {
    #[default]
    Sans,
    Serif,
    Hand,
    Code,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backing {
    #[default]
    None,
    Plate,
    Outline,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    pub figure: Figure,
    /// Les retours à la ligne sont ceux de l'écran.
    pub text: String,
    pub font: Font,
    /// Hauteur des lettres, en part du petit côté de la vidéo.
    pub size: f64,
    pub color: String,
    pub backing: Backing,
    pub back: String,
    pub align: Align,
    pub path: String,
    /// Épaisseur du trait, en part du petit côté de la vidéo.
    pub thickness: f64,
    pub code: Option<Code>,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            figure: Figure::Text,
            text: String::new(),
            font: Font::Sans,
            size: 0.08,
            color: "#FFFFFF".into(),
            backing: Backing::None,
            back: "#1E1C1B".into(),
            align: Align::Center,
            path: String::new(),
            thickness: 0.012,
            code: None,
        }
    }
}

type Point = (f64, f64);

/// Hauteur d'une ligne et marges, en parts de la taille des lettres.
const LINE: f64 = 1.2;
const MARGIN: f64 = 0.4;
const BASELINE: f64 = 0.34;

/// Une couleur reçue d'un autre PC ne doit rien pouvoir ajouter au SVG.
pub fn color<'a>(hex: &'a str, other: &'a str) -> &'a str {
    let fine = hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if fine { hex } else { other }
}

pub(super) fn escape(text: &str) -> String {
    // Un caractère de commande rendrait le SVG illisible.
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    clean.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Card {
    /// `family` est le nom de la police. `shown` va de 0, rien, à 1, tout.
    /// `at` : millisecondes depuis le début du calque.
    pub fn svg(
        &self,
        (w, h): (f64, f64),
        unit: f64,
        family: &str,
        entrance: Entrance,
        (shown, at): (f64, f64),
    ) -> String {
        let shown = shown.clamp(0.0, 1.0);
        let mut body = String::new();
        let small = w.min(h);
        let letters = self.size.clamp(0.01, 1.0) * unit;
        if self.backing == Backing::Plate && matches!(self.figure, Figure::Text | Figure::Icon) {
            let radius = (0.12 * small).min(if self.figure == Figure::Text { 0.22 * letters } else { small });
            let _ = write!(
                body,
                r#"<rect width="{w:.2}" height="{h:.2}" rx="{radius:.2}" fill="{}"/>"#,
                color(&self.back, "#1E1C1B")
            );
        }
        match self.figure {
            Figure::Text => self.lines(&mut body, (w, h), letters, family, entrance == Entrance::Words, shown),
            Figure::Code => {
                if let Some(code) = &self.code {
                    body.push_str(&code.svg(&self.text, (w, h), letters, family, at));
                }
            }
            Figure::Icon => self.icon(&mut body, (w, h), shown),
            Figure::Block => {
                let _ = write!(
                    body,
                    r#"<rect width="{:.2}" height="{h:.2}" fill="{}"/>"#,
                    w * shown,
                    color(&self.color, "#FFFFFF")
                );
            }
            _ => self.strokes(&mut body, (w, h), unit, shown),
        }
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:.2} {h:.2}">{body}</svg>"#)
    }

    fn outline(&self, width: f64) -> String {
        if self.backing != Backing::Outline {
            return String::new();
        }
        let back = color(&self.back, "#1E1C1B");
        format!(r#" stroke="{back}" stroke-width="{width:.2}" stroke-linejoin="round" paint-order="stroke""#)
    }

    fn lines(&self, body: &mut String, (w, h): Point, size: f64, family: &str, by_word: bool, shown: f64) {
        let lines: Vec<&str> = self.text.lines().collect();
        let (x, anchor) = match self.align {
            Align::Left => (MARGIN * size, "start"),
            Align::Center => (w / 2.0, "middle"),
            Align::Right => (w - MARGIN * size, "end"),
        };
        // Un morceau est une lettre, ou un mot avec l'espace qui le suit.
        let pieces: Vec<Vec<String>> = lines.iter().map(|l| pieces(l, by_word)).collect();
        let total = pieces.iter().map(Vec::len).sum::<usize>() as f64;
        let mut passed = 0.0;
        for (i, line) in pieces.iter().enumerate() {
            let y = h / 2.0 + (i as f64 - (lines.len() as f64 - 1.0) / 2.0) * LINE * size + BASELINE * size;
            let _ = write!(
                body,
                r#"<text x="{x:.2}" y="{y:.2}" text-anchor="{anchor}" font-family="{family}" font-size="{size:.2}" fill="{}"{} xml:space="preserve">"#,
                color(&self.color, "#FFFFFF"),
                self.outline(0.16 * size)
            );
            // Ce qui n'est pas encore dit garde sa place : rien ne bouge.
            let mut spans: Vec<(f64, String)> = Vec::new();
            for piece in line {
                let seen = shown * total - passed;
                let seen = if by_word {
                    seen.clamp(0.0, 1.0)
                } else if seen >= 1.0 {
                    1.0
                } else {
                    0.0
                };
                passed += 1.0;
                match spans.last_mut() {
                    Some((opacity, text)) if *opacity == seen => text.push_str(piece),
                    _ => spans.push((seen, piece.clone())),
                }
            }
            for (seen, text) in spans {
                let _ = write!(
                    body,
                    r#"<tspan fill-opacity="{seen:.2}" stroke-opacity="{seen:.2}">{}</tspan>"#,
                    escape(&text)
                );
            }
            body.push_str("</text>");
        }
    }

    fn icon(&self, body: &mut String, (w, h): Point, shown: f64) {
        let margin = if self.backing == Backing::Plate { 0.16 } else { 0.03 };
        let side = w.min(h) * (1.0 - 2.0 * margin);
        let path: String =
            self.path.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | ',' | '-')).collect();
        let _ = write!(
            body,
            r#"<clipPath id="part"><rect width="{:.2}" height="256"/></clipPath><path clip-path="url(#part)" transform="translate({:.2} {:.2}) scale({:.4})" d="{path}" fill="{}"{}/>"#,
            256.0 * shown,
            (w - side) / 2.0,
            (h - side) / 2.0,
            side / 256.0,
            color(&self.color, "#FFFFFF"),
            self.outline(14.0)
        );
    }

    fn strokes(&self, body: &mut String, (w, h): Point, unit: f64, shown: f64) {
        let thick = self.thickness.clamp(0.001, 0.2) * unit;
        let edge = 0.3 * thick;
        let inset = thick / 2.0 + edge;
        let (iw, ih) = ((w - 2.0 * inset).max(1.0), (h - 2.0 * inset).max(1.0));
        let shapes: Vec<Vec<Point>> = figure(self.figure, (iw, ih))
            .into_iter()
            .map(|line| line.into_iter().map(|(x, y)| (inset + x, inset + y)).collect())
            .collect();
        let path = trace(&shapes, shown);
        if path.is_empty() {
            return;
        }
        let mut draw = |width: f64, hex: &str| {
            let _ = write!(
                body,
                r#"<path d="{path}" fill="none" stroke="{hex}" stroke-width="{width:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#
            );
        };
        if self.backing == Backing::Outline {
            draw(thick + 2.0 * edge, color(&self.back, "#1E1C1B"));
        }
        draw(thick, color(&self.color, "#FFFFFF"));
    }
}

fn pieces(line: &str, by_word: bool) -> Vec<String> {
    if by_word {
        line.split_inclusive(' ').map(str::to_owned).collect()
    } else {
        line.chars().map(String::from).collect()
    }
}

/// Traits d'une figure dans un cadre `w` sur `h`, dans l'ordre où la main les ferait.
fn figure(kind: Figure, (w, h): Point) -> Vec<Vec<Point>> {
    let head = |tip: Point, angle: f64, size: f64| {
        let wing = |turn: f64| (tip.0 - size * (angle + turn).cos(), tip.1 - size * (angle + turn).sin());
        vec![wing(0.6), tip, wing(-0.6)]
    };
    match kind {
        Figure::Arrow => {
            let size = (w * 0.45).min(h / 2.0 / 0.6_f64.sin());
            vec![vec![(0.0, h / 2.0), (w, h / 2.0)], head((w, h / 2.0), 0.0, size)]
        }
        Figure::Curve => {
            let (a, b, c) = ((0.0, h), (w * 0.1, h * 0.1), (w, h * 0.35));
            let at = |t: f64| {
                let mix = |a: f64, b: f64, c: f64| (1.0 - t).powi(2) * a + 2.0 * t * (1.0 - t) * b + t * t * c;
                (mix(a.0, b.0, c.0), mix(a.1, b.1, c.1))
            };
            let angle = (c.1 - b.1).atan2(c.0 - b.0);
            vec![(0..=32).map(|i| at(f64::from(i) / 32.0)).collect(), head(c, angle, w.min(h) * 0.35)]
        }
        Figure::Line => vec![vec![(0.0, h / 2.0), (w, h / 2.0)]],
        Figure::Box => vec![vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (0.0, 0.0)]],
        Figure::Circle => {
            let turn = std::f64::consts::TAU;
            let at = |i: i32| f64::from(i) / 72.0 * turn - turn / 4.0;
            vec![(0..=72).map(|i| (w / 2.0 * (1.0 + at(i).cos()), h / 2.0 * (1.0 + at(i).sin()))).collect()]
        }
        Figure::Check => vec![vec![(0.0, h * 0.55), (w * 0.36, h), (w, 0.0)]],
        Figure::Cross => vec![vec![(0.0, 0.0), (w, h)], vec![(w, 0.0), (0.0, h)]],
        Figure::Text | Figure::Icon | Figure::Block | Figure::Code => vec![],
    }
}

/// Début des traits, jusqu'à la part `shown` de leur longueur.
fn trace(shapes: &[Vec<Point>], shown: f64) -> String {
    let far = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
    let total: f64 = shapes.iter().flat_map(|s| s.windows(2)).map(|p| far(p[0], p[1])).sum();
    let mut left = total * shown;
    let mut path = String::new();
    for shape in shapes {
        if left <= 0.0 {
            break;
        }
        let _ = write!(path, "M{:.2} {:.2}", shape[0].0, shape[0].1);
        for pair in shape.windows(2) {
            if left <= 0.0 {
                break;
            }
            let (a, b, long) = (pair[0], pair[1], far(pair[0], pair[1]));
            let part = if long > 0.0 { (left / long).min(1.0) } else { 1.0 };
            let _ = write!(path, "L{:.2} {:.2}", a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
            left -= long;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrit_un_texte_mot_par_mot_sans_le_deplacer() {
        let card = Card { text: "Un index\n<rapide> & sûr".into(), ..Card::default() };
        let at = |shown| card.svg((400.0, 200.0), 1000.0, "Test", Entrance::Words, (shown, 0.0));
        assert_eq!(at(1.0).matches("<tspan").count(), 2);
        assert!(at(1.0).contains("&lt;rapide&gt; &amp; sûr"));
        // À mi-chemin : deux mots et demi sur cinq.
        let half = at(0.5);
        assert!(half.contains(r#"<tspan fill-opacity="1.00" stroke-opacity="1.00">Un index</tspan>"#), "{half}");
        assert!(half.contains(r#"<tspan fill-opacity="0.50" stroke-opacity="0.50">&lt;rapide&gt; </tspan>"#), "{half}");
        assert!(half.contains(r#"<tspan fill-opacity="0.00" stroke-opacity="0.00">&amp; sûr</tspan>"#), "{half}");
    }

    #[test]
    fn trace_une_fleche_peu_a_peu() {
        let card = Card { figure: Figure::Line, thickness: 0.01, ..Card::default() };
        let at = |shown| card.svg((116.0, 40.0), 1000.0, "", Entrance::Write, (shown, 0.0));
        assert!(at(0.5).contains(r#"d="M8.00 20.00L58.00 20.00""#), "{}", at(0.5));
        assert!(!at(0.0).contains("<path"));
        for figure in [Figure::Arrow, Figure::Curve, Figure::Box, Figure::Circle, Figure::Check, Figure::Cross] {
            assert!(
                Card { figure, ..card.clone() }
                    .svg((300.0, 200.0), 1080.0, "", Entrance::Write, (1.0, 0.0))
                    .contains("<path")
            );
        }
    }

    #[test]
    fn n_accepte_pas_de_code_dans_une_couleur_ou_un_dessin() {
        assert_eq!(color("#12abEF", "x"), "#12abEF");
        for bad in ["red", "#12345", "\"/><a", "#12345é"] {
            assert_eq!(color(bad, "x"), "x");
        }
        let card = Card { figure: Figure::Icon, path: "M0 0\"/><script>".into(), ..Card::default() };
        assert!(!card.svg((10.0, 10.0), 100.0, "", Entrance::None, (1.0, 0.0)).contains("<script"));
    }
}
