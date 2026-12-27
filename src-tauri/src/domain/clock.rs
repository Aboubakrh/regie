//! Horloge logique hybride. Elle ordonne les modifications de plusieurs PC,
//! même quand leurs horloges système ne sont pas parfaitement à l'heure.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Clock {
    millis: u64,
    counter: u32,
    device: String,
}

impl Clock {
    /// Plus ancienne que toute modification humaine : sert aux éléments
    /// générés, pour qu'ils n'écrasent jamais un texte déjà retouché.
    pub fn floor() -> Self {
        Self { millis: 0, counter: 0, device: String::new() }
    }

    /// Prochaine valeur, strictement supérieure à `last`.
    pub fn next(last: Option<&Clock>, now_millis: u64, device: &str) -> Self {
        let (millis, counter) = match last {
            Some(l) if l.millis >= now_millis => match l.counter.checked_add(1) {
                Some(c) => (l.millis, c),
                None => (l.millis + 1, 0),
            },
            _ => (now_millis, 0),
        };
        Self { millis, counter, device: device.to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progresse_meme_si_l_heure_recule() {
        let a = Clock::next(None, 1_000, "a");
        let b = Clock::next(Some(&a), 400, "b");
        assert!(b > a && a > Clock::floor());
    }
}
