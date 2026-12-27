//! Un enregistrement porte une horloge par champ. Deux PC peuvent donc
//! modifier hors ligne deux champs du même contenu sans rien perdre.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{clock::Clock, entity::Kind};

const DELETED: &str = "_deleted";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub value: Value,
    pub clock: Clock,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub kind: Kind,
    pub id: String,
    pub fields: BTreeMap<String, Field>,
}

impl Record {
    pub fn new(kind: Kind, id: String) -> Self {
        Self { kind, id, fields: BTreeMap::new() }
    }

    pub fn set(&mut self, name: &str, value: Value, clock: &Clock) {
        self.fields.insert(name.to_owned(), Field { value, clock: clock.clone() });
    }

    pub fn delete(&mut self, clock: &Clock) {
        self.set(DELETED, Value::Bool(true), clock);
    }

    pub fn restore(&mut self, clock: &Clock) {
        self.set(DELETED, Value::Bool(false), clock);
    }

    pub fn is_deleted(&self) -> bool {
        self.fields.get(DELETED).is_some_and(|f| f.value == Value::Bool(true))
    }

    pub fn values(&self) -> Map<String, Value> {
        self.fields
            .iter()
            .filter(|(name, _)| *name != DELETED)
            .map(|(name, f)| (name.clone(), f.value.clone()))
            .collect()
    }

    pub fn latest_clock(&self) -> Option<&Clock> {
        self.fields.values().map(|f| &f.clock).max()
    }

    /// Garde le champ le plus récent de chaque côté. L'opération donne le même
    /// résultat dans tous les ordres. Renvoie vrai si quelque chose a changé.
    pub fn merge(&mut self, other: Record) -> bool {
        let mut changed = false;
        for (name, incoming) in other.fields {
            let wins = self.fields.get(&name).is_none_or(|current| {
                (&incoming.clock, incoming.value.to_string())
                    > (&current.clock, current.value.to_string())
            });
            if wins {
                self.fields.insert(name, incoming);
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fusionne_champ_par_champ_dans_les_deux_sens() {
        let t0 = Clock::next(None, 1, "a");
        let mut base = Record::new(Kind::Content, "1".into());
        base.set("title", json!("Gauss"), &t0);
        let (mut a, mut b) = (base.clone(), base);
        a.set("script", json!("Bonjour"), &Clock::next(Some(&t0), 5, "a"));
        b.set("status", json!("ready"), &Clock::next(Some(&t0), 5, "b"));

        let mut ab = a.clone();
        assert!(ab.merge(b.clone()));
        b.merge(a);
        assert_eq!(ab, b);
        assert_eq!(ab.values().len(), 3);
        assert!(!ab.merge(b), "refusionner ne change rien");
    }
}
