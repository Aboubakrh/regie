//! Parole transcrite : mots datés, texte du script et sous-titres.
use serde::{Deserialize, Serialize};

use super::{
    error::{Error, Result},
    voice::Span,
};

/// Mot entendu. `text` garde l'espace qui le précède : certaines langues n'en ont pas.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Une ligne affichée à l'écran. Les temps sont ceux du fichier son.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Caption {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl Caption {
    /// Moment de chaque mot, estimé d'après sa longueur. `src/domain/captions.ts` suit la même règle.
    pub fn words(&self) -> Vec<(u64, u64, &str)> {
        let words: Vec<&str> = self.text.split([' ', '\n']).filter(|w| !w.is_empty()).collect();
        let weight = |w: &str| w.chars().count() as u64 + 1;
        let total: u64 = words.iter().map(|w| weight(w)).sum();
        let length = self.end_ms.saturating_sub(self.start_ms);
        let mut said = 0;
        words
            .into_iter()
            .map(|word| {
                let start = self.start_ms + length * said / total;
                said += weight(word);
                (start, self.start_ms + length * said / total, word)
            })
            .collect()
    }
}

impl Caption {
    /// Ce qui est dit de cette ligne entre deux instants : une coupe emporte les mots avec elle.
    /// `heard` donne le vrai moment des mots quand il est connu. `src/domain/captions.ts` suit la même règle.
    pub fn between(&self, from: u64, to: u64, heard: &[Word]) -> String {
        if from <= self.start_ms && self.end_ms <= to {
            return self.text.clone();
        }
        let mut words: Vec<(u64, &str)> = self.words().into_iter().map(|(a, b, w)| ((a + b) / 2, w)).collect();
        let middle = |w: &Word| (w.start_ms + w.end_ms) / 2;
        let exact: Vec<u64> = heard.iter().map(middle).filter(|m| (self.start_ms..self.end_ms).contains(m)).collect();
        if exact.len() == words.len() {
            words.iter_mut().zip(exact).for_each(|(word, at)| word.0 = at);
        }
        words.iter().filter(|(at, _)| (from..to).contains(at)).map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
    }
}

/// Place la limite entre deux mots serrés au moment le plus calme : une coupe n'y mord aucun son.
pub fn settle(words: &mut [Word], samples: &[f32], rate: usize) {
    const NEAR_MS: u64 = 150;
    /// Tranche écoutée, en millisecondes.
    const SLICE: u64 = 10;
    let at = |ms: u64| (ms as usize * rate / 1_000).min(samples.len());
    let energy = |ms: u64| {
        let part = &samples[at(ms.saturating_sub(SLICE))..at(ms + SLICE)];
        part.iter().map(|x| x * x).sum::<f32>() / part.len().max(1) as f32
    };
    for i in 1..words.len() {
        let (left, right) = (&words[i - 1], &words[i]);
        if right.start_ms > left.end_ms + NEAR_MS {
            continue;
        }
        let near = (left.end_ms + right.start_ms) / 2;
        // Jamais au-delà du milieu d'un mot.
        let low = near.saturating_sub(NEAR_MS).max((left.start_ms + left.end_ms) / 2);
        let high = (near + NEAR_MS).min((right.start_ms + right.end_ms) / 2);
        let calm = (low..=high.max(low)).step_by(5).min_by(|a, b| energy(*a).total_cmp(&energy(*b))).unwrap_or(near);
        words[i - 1].end_ms = calm;
        words[i].start_ms = calm;
    }
}

/// Fichier SRT, accepté par YouTube et les logiciels de montage.
pub fn srt(captions: &[Caption]) -> String {
    let time =
        |ms: u64| format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60, ms % 1_000);
    let mut text = String::new();
    for (i, c) in captions.iter().enumerate() {
        let line = c.text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
        text += &format!("{}\n{} --> {}\n{line}\n\n", i + 1, time(c.start_ms), time(c.end_ms));
    }
    text
}

/// Whisper écoute par fenêtres de trente secondes.
const WINDOW_MS: u64 = 28_000;
/// Avec plusieurs langues, une vraie pause peut annoncer un changement.
const LANGUAGE_PAUSE_MS: u64 = 1_000;
const MARGIN_MS: u64 = 200;
const PARAGRAPH_PAUSE_MS: u64 = 1_500;
const PAUSE_MS: u64 = 500;
const LONGEST_CAPTION: usize = 42;
const LONGEST_BEFORE_COMMA: usize = 20;

/// Passages à écouter séparément, coupés dans les silences.
pub fn passages(speech: &[Span], several_languages: bool, end: u64) -> Vec<Span> {
    let mut passages: Vec<Span> = Vec::new();
    for &(from, to) in speech {
        match passages.last_mut() {
            Some(last) if to - last.0 <= WINDOW_MS && !(several_languages && from - last.1 >= LANGUAGE_PAUSE_MS) => {
                last.1 = to;
            }
            _ => passages.push((from, to)),
        }
    }
    passages.iter().map(|(a, b)| (a.saturating_sub(MARGIN_MS), (b + MARGIN_MS).min(end))).collect()
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '»', ')', '”', ' ']).ends_with(['.', '!', '?', '…', '。', '！', '？'])
}

/// Texte à lire : une longue pause après une phrase ouvre un paragraphe.
pub fn text(words: &[Word]) -> String {
    let mut text = String::new();
    let mut before: Option<&Word> = None;
    for word in words {
        let pause = before.map_or(0, |b| word.start_ms.saturating_sub(b.end_ms));
        if pause >= PARAGRAPH_PAUSE_MS && ends_sentence(&text) {
            text.push_str("\n\n");
            text.push_str(word.text.trim_start());
        } else {
            text.push_str(&word.text);
        }
        before = Some(word);
    }
    text.trim().to_owned()
}

/// Lignes courtes, coupées aux phrases, aux pauses et aux virgules.
pub fn captions(words: &[Word]) -> Vec<Caption> {
    let mut lines: Vec<Caption> = Vec::new();
    let mut open = false;
    for word in words {
        let length = |line: &Caption| line.text.chars().count();
        let joins = open
            && lines.last().is_some_and(|line| {
                length(line) + word.text.chars().count() <= LONGEST_CAPTION
                    && word.start_ms.saturating_sub(line.end_ms) < PAUSE_MS
            });
        match lines.last_mut().filter(|_| joins) {
            Some(line) => {
                line.text.push_str(&word.text);
                line.end_ms = word.end_ms;
            }
            None => lines.push(Caption {
                start_ms: word.start_ms,
                end_ms: word.end_ms,
                text: word.text.trim_start().to_owned(),
            }),
        }
        open = lines.last().is_some_and(|line| {
            !ends_sentence(&line.text)
                && !(line.text.ends_with([',', ';', ':']) && length(line) >= LONGEST_BEFORE_COMMA)
        });
    }
    // Reste affiché un instant : une ligne qui disparaît trop tôt ne se lit pas.
    for i in 0..lines.len() {
        let next = lines.get(i + 1).map_or(u64::MAX, |l| l.start_ms);
        lines[i].end_ms = (lines[i].end_ms + 350).min(next).max(lines[i].start_ms + 1);
    }
    lines
}

pub fn check_captions(captions: &[Caption]) -> Result<()> {
    if captions.iter().any(|c| c.end_ms <= c.start_ms) {
        return Err(Error::Invalid("Un sous-titre finit avant de commencer".into()));
    }
    Ok(())
}

fn bare(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Ressemblance de 0 à 1, d'après les lettres à changer.
fn likeness(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    1.0 - row[b.len()] as f64 / a.len().max(b.len()).max(1) as f64
}

/// Quand la voix lit le script, reprend son orthographe : « Docker » y est juste.
/// Un passage improvisé garde ce qui a été entendu.
pub fn spelled_like(words: Vec<Word>, script: &str) -> Vec<Word> {
    // Au-delà, la comparaison mot à mot prendrait trop de mémoire.
    const MOST_WORDS: usize = 4_000;
    // « ! » ou « : » isolé reste avec le mot d'avant, « « » avec celui d'après.
    let mut written: Vec<String> = Vec::new();
    let mut opening = String::new();
    for token in script.split_whitespace() {
        if token.chars().any(char::is_alphanumeric) {
            written.push(format!("{opening}{token}"));
            opening.clear();
        } else if token == "«" {
            opening = "«\u{a0}".into();
        } else if let Some(last) = written.last_mut() {
            last.push('\u{a0}');
            last.push_str(token);
        }
    }
    let (n, m) = (words.len(), written.len());
    if n == 0 || m == 0 || n > MOST_WORDS || m > MOST_WORDS {
        return words;
    }
    let heard: Vec<String> = words.iter().map(|w| bare(&w.text)).collect();
    let plain: Vec<String> = written.iter().map(|w| bare(w)).collect();
    let likely = |i: usize, j: usize| {
        if heard[i] == plain[j] { 1.0 } else { likeness(&heard[i], &plain[j]) }
    };
    // Meilleur alignement des deux suites de mots.
    let width = m + 1;
    let mut best = vec![0f32; (n + 1) * width];
    for i in 1..=n {
        for j in 1..=m {
            let alike = likely(i - 1, j - 1) as f32;
            let pair = best[(i - 1) * width + j - 1] + if alike >= 0.5 { alike } else { 0.05 };
            best[i * width + j] = pair.max(best[(i - 1) * width + j]).max(best[i * width + j - 1]);
        }
    }
    let mut pairs: Vec<Option<usize>> = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        let here = best[i * width + j];
        if here == best[(i - 1) * width + j] {
            i -= 1;
        } else if here == best[i * width + j - 1] {
            j -= 1;
        } else {
            (i, j) = (i - 1, j - 1);
            pairs[i] = Some(j);
        }
    }
    let same = |i: usize| pairs[i].is_some_and(|j| likely(i, j) >= 0.99);
    if (0..n).filter(|i| same(*i)).count() * 10 < n * 6 {
        return words;
    }
    let spelled: Vec<Option<usize>> = (0..n)
        .map(|i| {
            let surrounded = (i == 0 || same(i - 1)) && (i + 1 == n || same(i + 1));
            pairs[i].filter(|j| surrounded || likely(i, *j) >= 0.5)
        })
        .collect();
    words
        .into_iter()
        .zip(spelled)
        .map(|(word, spelled)| match spelled {
            Some(j) => Word { text: format!(" {}", written[j]), ..word },
            None => word,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_limite_entre_deux_mots_tombe_au_calme() {
        let word = |start_ms, end_ms| Word { text: " a".into(), start_ms, end_ms };
        // Du bruit partout, sauf autour de 560 ms.
        let samples: Vec<f32> = (0..16_000).map(|i| if (8_800..9_120).contains(&i) { 0.0 } else { 0.5 }).collect();
        let mut words = vec![word(0, 480), word(480, 900), word(1_400, 1_600)];
        settle(&mut words, &samples, 16_000);
        assert!((555..=565).contains(&words[0].end_ms), "{words:?}");
        assert_eq!(words[0].end_ms, words[1].start_ms);
        // Une vraie pause reste comme elle est.
        assert_eq!((words[1].end_ms, words[2].start_ms), (900, 1_400));
    }

    #[test]
    fn une_ligne_coupee_ne_garde_que_ses_mots() {
        let line = Caption { start_ms: 1_000, end_ms: 3_000, text: "Bonjour euh les amis".into() };
        assert_eq!(line.between(0, 9_000, &[]), "Bonjour euh les amis");
        let heard: Vec<Word> = [(1_000, 1_400), (1_400, 2_400), (2_400, 2_600), (2_600, 3_000)]
            .map(|(start_ms, end_ms)| Word { text: "x".into(), start_ms, end_ms })
            .into();
        assert_eq!(line.between(0, 1_400, &heard), "Bonjour");
        assert_eq!(line.between(2_400, 9_000, &heard), "les amis");
    }

    fn words(text: &str, step: u64) -> Vec<Word> {
        text.split(' ')
            .enumerate()
            .map(|(i, w)| Word {
                text: format!(" {w}"),
                start_ms: i as u64 * step,
                end_ms: i as u64 * step + step - 50,
            })
            .collect()
    }

    #[test]
    fn coupe_dans_les_silences_et_aux_changements_de_langue() {
        let speech = [(500, 9_000), (9_600, 20_000), (21_500, 27_000), (27_600, 40_000)];
        assert_eq!(passages(&speech, false, 40_100), [(300, 27_200), (27_400, 40_100)]);
        assert_eq!(passages(&speech, true, 40_100), [(300, 20_200), (21_300, 40_100)]);
    }

    #[test]
    fn les_sous_titres_restent_courts_et_suivent_les_phrases() {
        let lines = captions(&words(
            "Ton code est bon. C’est ton ordinateur qui te ment, et il le fait très bien depuis longtemps.",
            300,
        ));
        let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Ton code est bon.", "C’est ton ordinateur qui te ment,", "et il le fait très bien depuis longtemps."]
        );
        assert!(lines.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
        assert!(check_captions(&lines).is_ok());
    }

    #[test]
    fn une_longue_pause_ouvre_un_paragraphe() {
        let mut said = words("Bonjour à tous. Voici Docker.", 300);
        for word in &mut said[3..] {
            word.start_ms += 2_000;
            word.end_ms += 2_000;
        }
        assert_eq!(text(&said), "Bonjour à tous.\n\nVoici Docker.");
    }

    #[test]
    fn reprend_l_orthographe_du_script_sans_effacer_l_improvisation() {
        let script = "Un conteneur Docker règle les trois problèmes : c’est tout !";
        let heard = words("Un conteneur d'occurrence règle les trois problèmes. C'est tout.", 300);
        assert_eq!(
            text(&spelled_like(heard, script)),
            "Un conteneur Docker règle les trois problèmes\u{a0}: c’est tout\u{a0}!"
        );
        let other = words("Aujourd'hui je parle d'autre chose, sans aucun rapport.", 300);
        assert_eq!(spelled_like(other.clone(), script), other);
    }
}
