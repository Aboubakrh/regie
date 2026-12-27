//! Découpage d'un script en plans et calage sur la voix.

/// 150 mots par minute, le même rythme que l'estimation de durée affichée.
const MILLIS_PER_WORD: u64 = 400;
const SHORTEST: u64 = 1_500;
const WORDS_PER_SCENE: usize = 7;

#[derive(Debug, PartialEq)]
pub struct Beat {
    pub narration: String,
    pub duration_ms: u64,
}

/// Un plan par phrase. Les phrases très courtes rejoignent la suivante ;
/// un saut de ligne impose toujours un nouveau plan.
pub fn split_script(script: &str) -> Vec<Beat> {
    let mut beats = Vec::new();
    for paragraph in script.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut current: Vec<&str> = Vec::new();
        for word in paragraph.split_whitespace() {
            current.push(word);
            let ends = word.trim_end_matches(['"', '»', ')', '”']).ends_with(['.', '!', '?', '…']);
            // « ! » et « ? » sont précédés d'une espace en français.
            if ends && current.len() >= WORDS_PER_SCENE {
                beats.push(beat(&current));
                current.clear();
            }
        }
        if !current.is_empty() {
            beats.push(beat(&current));
        }
    }
    beats
}

fn beat(words: &[&str]) -> Beat {
    let spoken = words.iter().filter(|w| w.chars().any(char::is_alphanumeric)).count() as u64;
    Beat { narration: words.join(" "), duration_ms: (spoken * MILLIS_PER_WORD).max(SHORTEST) }
}

/// Étire ou resserre les plans pour que leur somme soit exactement `target`.
pub fn fit_durations(durations: &[u64], target: u64) -> Vec<u64> {
    let total: u64 = durations.iter().sum();
    if total == 0 || target == 0 {
        return durations.to_vec();
    }
    let at = |sum: u64| (sum as u128 * target as u128 / total as u128) as u64;
    let mut sum = 0;
    durations
        .iter()
        .map(|d| {
            let start = at(sum);
            sum += d;
            at(sum) - start
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoupe_par_phrases_et_par_paragraphes() {
        let beats = split_script("Ton code est bon. C’est ton ordinateur qui te ment !\n\nRegarde.");
        let texts: Vec<_> = beats.iter().map(|b| b.narration.as_str()).collect();
        assert_eq!(texts, ["Ton code est bon. C’est ton ordinateur qui te ment !", "Regarde."]);
        assert_eq!(beats[0].duration_ms, 10 * 400);
        assert_eq!(beats[1].duration_ms, SHORTEST);
    }

    #[test]
    fn cale_les_plans_sans_perdre_une_milliseconde() {
        let fitted = fit_durations(&[1_000, 2_000, 4_000], 10_001);
        assert_eq!(fitted.iter().sum::<u64>(), 10_001);
        assert!(fitted[2] > fitted[1] && fitted[1] > fitted[0]);
    }
}
