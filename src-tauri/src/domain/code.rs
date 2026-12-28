//! Un éditeur de code dessiné : le code se tape, une ligne ressort, une autre part, le résultat arrive.
//! `src/domain/code.ts` écrit le même SVG : l'atelier montre ce qui sera exporté.
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use super::card::escape;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Les lignes se tapent.
    #[default]
    Write,
    /// Les lignes ressortent, les autres pâlissent.
    Mark,
    /// Les lignes disparaissent.
    Cut,
    /// Un panneau montre ce que fait le code.
    Result,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub action: Action,
    /// Depuis le début du calque. Négatif après une coupe : c'est déjà fait.
    pub at_ms: i64,
    /// Durée de la frappe ou de la mise en valeur.
    pub length_ms: u64,
    /// Première et dernière ligne, à partir de 1.
    pub from: usize,
    pub to: usize,
    /// Ce qu'affiche le résultat.
    pub text: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Code {
    /// Nom du fichier. Son extension donne le langage.
    pub name: String,
    pub dark: bool,
    pub steps: Vec<Step>,
}

/// Mesures en parts de la taille des lettres. La police a une largeur fixe.
const CHAR: f64 = 0.6;
const LINE: f64 = 1.55;
const SIDE: f64 = 0.9;
const GAP: f64 = 1.1;
const TOP: f64 = 0.7;
const HEAD: f64 = 2.3;
const PANEL: f64 = 1.9;
const FOOT: f64 = 0.6;
const BASE: f64 = 0.34;

/// Durée des passages, en millisecondes.
const FADE: f64 = 200.0;
const CUTTING: f64 = 600.0;
const ARRIVAL: f64 = 250.0;

struct Theme {
    page: &'static str,
    panel: &'static str,
    line: &'static str,
    muted: &'static str,
    accent: &'static str,
    gone: &'static str,
    /// Dans l'ordre de `Kind`.
    letters: [&'static str; 6],
}
const LIGHT: Theme = Theme {
    page: "#FBFAF6",
    panel: "#F0EDE4",
    line: "#D9D5C9",
    muted: "#8B877D",
    accent: "#2E4A96",
    gone: "#C0392B",
    letters: ["#1E1C1B", "#9E4230", "#3B6B4B", "#8A5A00", "#2E4A96", "#8B877D"],
};
const DARK: Theme = Theme {
    page: "#1B1C1E",
    panel: "#26272A",
    line: "#3A3B3F",
    muted: "#85847F",
    accent: "#8FB4FF",
    gone: "#FF7A6B",
    letters: ["#E9E7E1", "#F0987F", "#A9C99A", "#E3C07A", "#8FB4FF", "#85847F"],
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Key,
    Text,
    Number,
    Name,
    Comment,
}

const KEYS: &str = "abstract and as async await bool break case catch char class const continue crate def default del delete do double elif else enum except export extends extern false False final finally float fn for foreach from func function go if impl implements import in instanceof int interface is lambda let long loop match mod move mut namespace new nil None not null of or override package pass private protected pub public raise readonly return self Self static struct super switch this throw throws trait true True try type typeof undefined union unsafe unsigned use using var virtual void when where while with yield echo fi then done";
const SQL: &str = "select from where insert into values update set delete join left right inner outer on group by order having limit create table primary foreign key references index and or not null as distinct union all drop alter add exists in is like between desc asc default";

fn rows(text: &str) -> Vec<Vec<char>> {
    text.lines().map(|line| line.replace('\r', "").replace('\t', "  ").chars().collect()).collect()
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Découpe chaque ligne en morceaux de même couleur.
fn color(lines: &[Vec<char>], name: &str) -> Vec<Vec<(Kind, String)>> {
    let extension = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    let is = |list: &str| list.split(' ').any(|e| e == extension);
    let hash = is("py sh bash zsh rb yml yaml toml dockerfile env r terminal");
    let sql = is("sql");
    let markup = is("html xml vue svelte svg");
    let tags = markup || is("jsx tsx");
    let mark = if hash {
        "#"
    } else if sql || is("lua") {
        "--"
    } else if markup || is("css") {
        ""
    } else {
        "//"
    };
    let block = if markup {
        ("<!--", "-->")
    } else if hash {
        ("", "")
    } else {
        ("/*", "*/")
    };
    let word = |c: char| c.is_alphabetic() || c.is_ascii_digit() || c == '_' || c == '$';
    // Ce qui ferme un commentaire ou un texte commencé plus haut.
    let mut open: Option<(Kind, &str)> = None;
    lines
        .iter()
        .map(|c| {
            let mut done: Vec<(Kind, String)> = Vec::new();
            let starts = |i: usize, what: &str| {
                !what.is_empty() && what.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x))
            };
            let end_of = |from: usize, what: &str| (from..c.len()).find(|&i| starts(i, what)).map(|i| i + what.len());
            let mut i = 0;
            while i < c.len() {
                let (kind, to) = if let Some((kind, close)) = open {
                    let end = end_of(i, close);
                    if end.is_some() {
                        open = None;
                    }
                    (kind, end.unwrap_or(c.len()))
                } else if starts(i, mark) {
                    (Kind::Comment, c.len())
                } else if starts(i, block.0) {
                    let end = end_of(i + block.0.len(), block.1);
                    if end.is_none() {
                        open = Some((Kind::Comment, block.1));
                    }
                    (Kind::Comment, end.unwrap_or(c.len()))
                } else if hash && starts(i, "\"\"\"") {
                    let end = end_of(i + 3, "\"\"\"");
                    if end.is_none() {
                        open = Some((Kind::Text, "\"\"\""));
                    }
                    (Kind::Text, end.unwrap_or(c.len()))
                } else if c[i] == '"' || c[i] == '`' || (c[i] == '\'' && !markup) {
                    let mut end = i + 1;
                    while end < c.len() && c[end] != c[i] {
                        end += if c[end] == '\\' { 2 } else { 1 };
                    }
                    if end < c.len() {
                        (Kind::Text, end + 1)
                    } else if c[i] == '`' {
                        open = Some((Kind::Text, "`"));
                        (Kind::Text, c.len())
                    } else {
                        (Kind::Plain, i + 1)
                    }
                } else if c[i].is_ascii_digit() {
                    let end = (i..c.len()).find(|&k| !word(c[k]) && c[k] != '.').unwrap_or(c.len());
                    (Kind::Number, end)
                } else if word(c[i]) {
                    let end = (i..c.len()).find(|&k| !word(c[k])).unwrap_or(c.len());
                    let text: String = c[i..end].iter().collect();
                    let slash = i > 0 && c[i - 1] == '/';
                    let before = if slash { i.checked_sub(2) } else { i.checked_sub(1) };
                    let tag = tags && before.is_some_and(|b| c[b] == '<' && (b == 0 || !word(c[b - 1])));
                    let known = if sql {
                        SQL.split(' ').any(|k| k == text.to_lowercase())
                    } else {
                        !markup && KEYS.split(' ').any(|k| k == text)
                    };
                    let kind = if tag || known {
                        Kind::Key
                    } else if c.get(end) == Some(&'(') {
                        Kind::Name
                    } else if !markup && c[i].is_uppercase() {
                        Kind::Number
                    } else {
                        Kind::Plain
                    };
                    (kind, end)
                } else {
                    (Kind::Plain, i + 1)
                };
                let text: String = c[i..to].iter().collect();
                match done.last_mut() {
                    Some((former, all)) if *former == kind => all.push_str(&text),
                    _ => done.push((kind, text)),
                }
                i = to;
            }
            done
        })
        .collect()
}

/// Une ligne à cet instant.
#[derive(Clone, Copy)]
struct Line {
    /// De 0, absente, à 1.
    room: f64,
    /// Lettres déjà tapées.
    typed: usize,
    mark: f64,
    gone: f64,
}

impl Code {
    /// Moment où plus rien ne bouge, depuis le début du calque.
    pub fn end_ms(&self) -> u64 {
        let end = |s: &Step| {
            s.at_ms
                + match s.action {
                    Action::Write | Action::Mark => s.length_ms as i64,
                    Action::Cut => CUTTING as i64,
                    Action::Result => ARRIVAL as i64,
                }
        };
        self.steps.iter().map(end).max().unwrap_or(0).max(0) as u64
    }

    /// État de chaque ligne, et celle où se trouve le curseur.
    fn state(&self, lines: &[Vec<char>], at: f64) -> (Vec<Line>, Option<usize>) {
        let mut state: Vec<Line> =
            lines.iter().map(|l| Line { room: 1.0, typed: l.len(), mark: 0.0, gone: 0.0 }).collect();
        let covers = |s: &Step, i: usize| s.from <= i + 1 && i < s.to;
        let mut caret = None;
        let writes: Vec<&Step> = self.steps.iter().filter(|s| s.action == Action::Write).collect();
        // Une ligne n'est tapée qu'une fois, par la première étape qui la demande.
        let owner = |i: usize| writes.iter().position(|s| covers(s, i));
        for (k, step) in writes.iter().enumerate() {
            let own: Vec<usize> = (0..lines.len()).filter(|&i| owner(i) == Some(k)).collect();
            let since = at - step.at_ms as f64;
            let total: usize = own.iter().map(|&i| lines[i].len() + 1).sum();
            let part = if since < 0.0 {
                -1.0
            } else if step.length_ms == 0 {
                1.0
            } else {
                (since / step.length_ms as f64).min(1.0)
            };
            let typed = part * total as f64;
            let mut before = 0.0;
            for i in own {
                let long = lines[i].len();
                state[i].room = if part >= 0.0 && typed >= before { 1.0 } else { 0.0 };
                state[i].typed = (typed - before).clamp(0.0, long as f64) as usize;
                if state[i].room > 0.0 && part < 1.0 {
                    caret = Some(i);
                }
                before += long as f64 + 1.0;
            }
        }
        for step in &self.steps {
            let since = at - step.at_ms as f64;
            for (i, line) in state.iter_mut().enumerate().filter(|(i, _)| covers(step, *i)) {
                let _ = i;
                match step.action {
                    Action::Mark => {
                        let left = step.length_ms as f64 - since;
                        line.mark = line.mark.max((since / FADE).min(left / FADE).clamp(0.0, 1.0));
                    }
                    Action::Cut => {
                        let part = since / CUTTING;
                        line.gone = line.gone.max((part * 2.5).clamp(0.0, 1.0));
                        line.room *= 1.0 - ease(part * 2.0 - 1.0);
                    }
                    _ => {}
                }
            }
        }
        (state, caret)
    }

    /// `letters` : taille voulue des lettres. Elles rapetissent pour que tout le code tienne.
    pub fn svg(&self, text: &str, (w, h): (f64, f64), letters: f64, family: &str, at: f64) -> String {
        let theme = if self.dark { DARK } else { LIGHT };
        let lines = rows(text);
        let results: Vec<(&Step, Vec<Vec<char>>)> =
            self.steps.iter().filter(|s| s.action == Action::Result).map(|s| (s, rows(&s.text))).collect();
        let tallest = results.iter().map(|(_, r)| r.len()).max().unwrap_or(0) as f64;
        let widest = lines.iter().chain(results.iter().flat_map(|(_, r)| r)).map(Vec::len).max().unwrap_or(0).max(8);
        let digits = lines.len().to_string().len() as f64;
        let start = SIDE + digits * CHAR + GAP;
        let head = if self.name.trim().is_empty() { 0.0 } else { HEAD };
        let panel = if results.is_empty() { 0.0 } else { PANEL + tallest * LINE + FOOT };
        let size = letters
            .min(w / (start + widest as f64 * CHAR + SIDE))
            .min(h / (head + 2.0 * TOP + lines.len() as f64 * LINE + panel));

        let mut out = String::new();
        let edge = 0.07 * size;
        let _ = write!(
            out,
            r#"<rect width="{w:.2}" height="{h:.2}" rx="{:.2}" fill="{}"/><rect x="{edge:.2}" y="{edge:.2}" width="{:.2}" height="{:.2}" rx="{:.2}" fill="{}"/>"#,
            0.5 * size,
            theme.line,
            w - 2.0 * edge,
            h - 2.0 * edge,
            0.43 * size,
            theme.page
        );
        let font = |size: f64| format!(r#"font-family="{family}" font-size="{size:.2}" xml:space="preserve""#);
        if head > 0.0 {
            let long = self.name.chars().count() as f64 * CHAR * 0.85;
            let _ = write!(
                out,
                r#"<text x="{:.2}" y="{:.2}" {} fill="{}">{}</text><rect x="{edge:.2}" y="{:.2}" width="{:.2}" height="{edge:.2}" fill="{}"/><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{}"/>"#,
                SIDE * size,
                (HEAD / 2.0 + BASE * 0.85) * size,
                font(0.85 * size),
                theme.letters[0],
                escape(&self.name),
                HEAD * size,
                w - 2.0 * edge,
                theme.line,
                SIDE * size,
                (HEAD - 0.07) * size,
                long * size,
                0.14 * size,
                theme.accent
            );
        }

        let (state, caret) = self.state(&lines, at);
        let strongest = state.iter().map(|l| l.mark).fold(0.0, f64::max);
        let mut top = head + TOP;
        let mut number = 0;
        for (i, (line, pieces)) in state.iter().zip(color(&lines, &self.name)).enumerate() {
            if line.room <= 0.0 {
                continue;
            }
            number += 1;
            let tall = LINE * line.room;
            for (strength, hex) in [(line.mark, theme.accent), (line.gone, theme.gone)] {
                if strength > 0.0 {
                    let _ = write!(
                        out,
                        r#"<rect x="{edge:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{hex}" fill-opacity="{:.2}"/><rect x="{edge:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{hex}" fill-opacity="{strength:.2}"/>"#,
                        top * size,
                        w - 2.0 * edge,
                        tall * size,
                        0.14 * strength,
                        top * size,
                        0.22 * size,
                        tall * size
                    );
                }
            }
            let base = (top + tall / 2.0 + BASE) * size;
            let clear = (1.0 - 0.65 * (strongest - line.mark)) * line.room;
            let _ = write!(
                out,
                r#"<g opacity="{clear:.2}"><text x="{:.2}" y="{base:.2}" text-anchor="end" {} fill="{}">{number}</text><text x="{:.2}" y="{base:.2}" {}>"#,
                (SIDE + digits * CHAR) * size,
                font(size),
                theme.muted,
                start * size,
                font(size)
            );
            let mut left = line.typed;
            for (kind, text) in pieces {
                let seen: String = text.chars().take(left).collect();
                left -= seen.chars().count();
                if !seen.is_empty() {
                    let _ = write!(out, r#"<tspan fill="{}">{}</tspan>"#, theme.letters[kind as usize], escape(&seen));
                }
            }
            out.push_str("</text></g>");
            if caret == Some(i) {
                let _ = write!(
                    out,
                    r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{}"/>"#,
                    (start + line.typed as f64 * CHAR) * size,
                    base - 0.85 * size,
                    0.1 * size,
                    1.1 * size,
                    theme.accent
                );
            }
            top += tall;
        }

        let shown = results.iter().filter(|(s, _)| at >= s.at_ms as f64).max_by_key(|(s, _)| s.at_ms);
        if let Some((step, lines)) = shown {
            let come = ease((at - step.at_ms as f64) / ARRIVAL);
            let top = h - (panel - 0.5 * (1.0 - come)) * size;
            let _ = write!(
                out,
                r#"<g opacity="{come:.2}"><rect x="{edge:.2}" y="{top:.2}" width="{:.2}" height="{:.2}" rx="{:.2}" fill="{}"/><rect x="{edge:.2}" y="{top:.2}" width="{:.2}" height="{edge:.2}" fill="{}"/><text x="{:.2}" y="{:.2}" {} fill="{}">Résultat</text>"#,
                w - 2.0 * edge,
                h - edge - top,
                0.43 * size,
                theme.panel,
                w - 2.0 * edge,
                theme.line,
                SIDE * size,
                top + 1.25 * size,
                font(0.8 * size),
                theme.muted
            );
            for (i, line) in lines.iter().enumerate() {
                let _ = write!(
                    out,
                    r#"<text x="{:.2}" y="{:.2}" {} fill="{}">{}</text>"#,
                    SIDE * size,
                    top + (PANEL + (i as f64 + 0.5) * LINE + BASE) * size,
                    font(size),
                    theme.letters[0],
                    escape(&line.iter().collect::<String>())
                );
            }
            out.push_str("</g>");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(action: Action, at_ms: i64, length_ms: u64, from: usize, to: usize) -> Step {
        Step { action, at_ms, length_ms, from, to, text: "Bonjour".into() }
    }
    fn code(steps: Vec<Step>) -> Code {
        Code { name: "app.js".into(), dark: false, steps }
    }
    const TEXT: &str = "const nom = \"Awa\";\nsaluer(nom); // <ici>\nfin";

    #[test]
    fn le_code_se_tape_puis_une_ligne_part() {
        let code = code(vec![step(Action::Write, 1_000, 1_000, 1, 3), step(Action::Cut, 3_000, 0, 2, 2)]);
        let at = |ms: f64| code.svg(TEXT, (800.0, 600.0), 30.0, "F", ms);
        assert!(!at(500.0).contains("const"));
        assert!(at(1_100.0).contains("cons") && !at(1_100.0).contains("saluer"));
        assert!(at(2_000.0).contains("saluer") && at(2_000.0).contains("&lt;ici&gt;"));
        assert!(!at(3_600.0).contains("saluer") && at(3_600.0).contains("fin"));
        assert_eq!(code.end_ms(), 3_600);
    }

    #[test]
    fn une_ligne_reservee_attend_sa_propre_etape() {
        let code = code(vec![step(Action::Write, 2_000, 100, 2, 2), step(Action::Write, 0, 100, 1, 3)]);
        let at = |ms: f64| code.svg(TEXT, (800.0, 600.0), 30.0, "F", ms);
        assert!(at(1_000.0).contains("fin") && !at(1_000.0).contains("saluer"));
        assert!(at(2_100.0).contains("saluer"));
    }

    #[test]
    fn les_couleurs_suivent_le_langage() {
        let kinds = |text: &str, name: &str| color(&rows(text), name).concat();
        assert_eq!(kinds("let x = 12;", "a.js")[0], (Kind::Key, "let".into()));
        assert!(kinds("x = 1 # non", "a.py").contains(&(Kind::Comment, "# non".into())));
        assert!(kinds("SELECT nom FROM t", "a.sql").contains(&(Kind::Key, "SELECT".into())));
        assert!(kinds("<p>l'eau</p>", "a.html").contains(&(Kind::Key, "p".into())));
        assert_eq!(kinds("/* un\ndeux */ x", "a.js")[1], (Kind::Comment, "deux */".into()));
        // Rien ne se perd, même mal fermé.
        for text in ["\"ouvert \\", "'", "`a\nb` c", "é€𝄞 = \\"] {
            let all: String = color(&rows(text), "a.js").concat().into_iter().map(|(_, t)| t).collect();
            assert_eq!(all, text.replace('\n', ""));
        }
    }

    #[test]
    fn un_code_vide_ne_bloque_rien() {
        assert!(
            code(vec![step(Action::Result, 0, 0, 0, 0)]).svg("", (300.0, 200.0), 30.0, "F", 900.0).contains("Bonjour")
        );
    }
}
