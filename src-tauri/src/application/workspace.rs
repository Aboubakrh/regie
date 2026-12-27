//! Lecture et modification des contenus, tâches, routines et ressources.
use std::sync::{Arc, Mutex};

use chrono::{NaiveDate, Utc};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::ports::Store;
use crate::domain::{
    clock::Clock,
    entity::{Kind, Routine},
    error::{Error, Result},
    record::Record,
    routine::due_records,
};

pub struct Workspace {
    store: Arc<dyn Store>,
    /// Une seule écriture locale à la fois, pour des horloges toujours croissantes.
    writing: Mutex<()>,
}

impl Workspace {
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self { store, writing: Mutex::new(()) }
    }

    pub fn list(&self, kind: Kind) -> Result<Vec<Value>> {
        let records = self.store.list(kind)?;
        // Une donnée illisible, venue d'une autre version, ne doit pas bloquer la liste.
        Ok(records.iter().filter(|r| !r.is_deleted()).filter_map(|r| present(r).ok()).collect())
    }

    /// Crée l'élément si `id` est absent, sinon ne modifie que les champs fournis.
    pub fn save(&self, kind: Kind, id: Option<String>, patch: Map<String, Value>) -> Result<Value> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut patch = patch;
        let mut record = match id {
            Some(id) => self
                .store
                .get(kind, &id)?
                .filter(|r| !r.is_deleted())
                .ok_or(Error::NotFound)?,
            None => {
                patch.insert("createdAt".into(), json!(Utc::now()));
                Record::new(kind, Uuid::now_v7().to_string())
            }
        };
        if kind == Kind::Content
            && let Some(status) = patch.get("status")
        {
            let date = if status == "published" { json!(Utc::now()) } else { Value::Null };
            patch.entry("publishedAt").or_insert(date);
        }

        let mut merged = record.values();
        merged.extend(patch.clone());
        let normalized = kind.normalize(merged)?;
        if normalized.get("title").and_then(Value::as_str).is_none_or(|t| t.trim().is_empty()) {
            return Err(Error::Invalid("Le titre est obligatoire".into()));
        }

        let clock = self.tick()?;
        for name in patch.keys() {
            let value = normalized
                .get(name)
                .ok_or_else(|| Error::Invalid(format!("Champ inconnu : {name}")))?;
            record.set(name, value.clone(), &clock);
        }
        let view = present(&record)?;
        self.store.merge(vec![record])?;
        Ok(view)
    }

    pub fn remove(&self, kind: Kind, id: &str) -> Result<()> {
        self.set_deleted(kind, id, true)
    }

    pub fn restore(&self, kind: Kind, id: &str) -> Result<()> {
        self.set_deleted(kind, id, false)
    }

    fn set_deleted(&self, kind: Kind, id: &str, deleted: bool) -> Result<()> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut record = self.store.get(kind, id)?.ok_or(Error::NotFound)?;
        let clock = self.tick()?;
        if deleted { record.delete(&clock) } else { record.restore(&clock) }
        self.store.merge(vec![record]).map(|_| ())
    }

    /// Crée ce que les routines attendent cette semaine, sans doublon.
    pub fn run_routines(&self, today: NaiveDate) -> Result<usize> {
        let mut missing = Vec::new();
        for record in self.store.list(Kind::Routine)?.iter().filter(|r| !r.is_deleted()) {
            let Ok(values) = Kind::Routine.normalize(record.values()) else { continue };
            let Ok(routine) = serde_json::from_value::<Routine>(Value::Object(values)) else {
                continue;
            };
            for due in due_records(&record.id, &routine, today) {
                if self.store.get(due.kind, &due.id)?.is_none() {
                    missing.push(due);
                }
            }
        }
        if missing.is_empty() { Ok(0) } else { self.store.merge(missing) }
    }

    fn tick(&self) -> Result<Clock> {
        let last = self.store.latest_clock()?;
        let now = Utc::now().timestamp_millis().max(0) as u64;
        Ok(Clock::next(last.as_ref(), now, &self.store.device()?.id))
    }
}

fn present(record: &Record) -> Result<Value> {
    let mut values = record.kind.normalize(record.values())?;
    values.insert("id".into(), json!(record.id));
    Ok(Value::Object(values))
}
