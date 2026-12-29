//! Ce qui a changé sur ce PC, raconté aux téléphones qui attendent.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use chrono::Utc;
use serde::Serialize;

/// Les mêmes noms que les événements envoyés à la fenêtre.
pub const RECORDS: &str = "records-changed";
pub const MEDIA: &str = "media-changed";
pub const JOBS: &str = "jobs-changed";
pub const SPEECH: &str = "speech-changed";

/// Un export avance plusieurs fois par seconde : ces nouvelles partent ensemble.
const GATHER: Duration = Duration::from_millis(200);
const KEPT_MESSAGES: usize = 20;

struct State {
    revision: u64,
    topics: BTreeMap<&'static str, u64>,
    messages: VecDeque<(u64, String)>,
}

pub struct News {
    state: Mutex<State>,
    bell: Condvar,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Bulletin {
    pub revision: u64,
    pub topics: Vec<&'static str>,
    pub messages: Vec<String>,
}

impl Default for News {
    fn default() -> Self {
        // Partir de l'heure garde des numéros croissants quand Régie redémarre.
        let revision = Utc::now().timestamp_millis().max(1) as u64;
        Self {
            state: Mutex::new(State { revision, topics: BTreeMap::new(), messages: VecDeque::new() }),
            bell: Condvar::new(),
        }
    }
}

impl News {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn changed(&self, topic: &'static str) {
        let mut state = self.lock();
        state.revision += 1;
        let revision = state.revision;
        state.topics.insert(topic, revision);
        self.bell.notify_all();
    }

    pub fn tell(&self, text: String) {
        let mut state = self.lock();
        state.revision += 1;
        let revision = state.revision;
        state.messages.push_back((revision, text));
        if state.messages.len() > KEPT_MESSAGES {
            state.messages.pop_front();
        }
        self.bell.notify_all();
    }

    /// Attend du nouveau depuis `since`. Zéro : donne seulement le numéro du moment.
    pub fn wait(&self, since: u64, patience: Duration) -> Bulletin {
        let end = Instant::now() + patience;
        let mut state = self.lock();
        while since == state.revision {
            let Some(left) = end.checked_duration_since(Instant::now()) else { break };
            state = self.bell.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
            if since != state.revision {
                drop(state);
                std::thread::sleep(GATHER);
                state = self.lock();
            }
        }
        let recent = |revision: u64| since > 0 && revision > since;
        Bulletin {
            revision: state.revision,
            topics: state.topics.iter().filter(|(_, r)| recent(**r)).map(|(t, _)| *t).collect(),
            messages: state.messages.iter().filter(|(r, _)| recent(*r)).map(|(_, m)| m.clone()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ne_raconte_que_ce_qui_est_nouveau() {
        let news = News::default();
        news.changed(MEDIA);
        let first = news.wait(0, Duration::ZERO);
        assert!(first.topics.is_empty(), "un téléphone qui arrive lit tout lui-même");
        assert_eq!(news.wait(first.revision, Duration::from_millis(20)), first);
        news.changed(RECORDS);
        news.tell("Export terminé".into());
        let next = news.wait(first.revision, Duration::ZERO);
        assert_eq!((next.topics, next.messages), (vec![RECORDS], vec!["Export terminé".to_owned()]));
    }
}
