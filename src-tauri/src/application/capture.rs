//! Enregistrement de l'écran, rangé sur un plan.
use std::{
    fs,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use serde::Serialize;

use super::{
    ports::{MediaVault, Screen, ScreenChoice},
    studio::Studio,
};
use crate::domain::error::{Error, Result};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    #[default]
    Idle,
    /// Le système demande quoi filmer.
    Choosing,
    Recording,
    Saving,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureState {
    pub step: Step,
    pub elapsed_ms: u64,
    /// Dernier enregistrement rangé.
    pub asset_id: Option<String>,
    pub scene_id: Option<String>,
    pub title: Option<String>,
    pub error: Option<String>,
}

pub struct Request {
    pub content_id: String,
    /// `None` : un nouveau plan est créé à la fin.
    pub scene_id: Option<String>,
    pub source: String,
    pub sound: Option<String>,
    /// Cache la fenêtre de Régie pendant l'enregistrement.
    pub hide: bool,
}

struct Current {
    state: CaptureState,
    since: Option<Instant>,
    stop: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

pub struct Captures {
    screen: Arc<dyn Screen>,
    vault: Arc<dyn MediaVault>,
    studio: Arc<Studio>,
    current: Mutex<Current>,
    /// Cache la fenêtre (vrai), puis la ramène (faux).
    hide: Box<dyn Fn(bool) + Send + Sync>,
    notify: Box<dyn Fn(CaptureState) + Send + Sync>,
}

impl Captures {
    pub fn new(
        screen: Arc<dyn Screen>,
        vault: Arc<dyn MediaVault>,
        studio: Arc<Studio>,
        hide: impl Fn(bool) + Send + Sync + 'static,
        notify: impl Fn(CaptureState) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let current = Current {
            state: CaptureState::default(),
            since: None,
            stop: Arc::default(),
            dropped: Arc::default(),
        };
        Arc::new(Self {
            screen,
            vault,
            studio,
            current: Mutex::new(current),
            hide: Box::new(hide),
            notify: Box::new(notify),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn choice(&self) -> ScreenChoice {
        self.screen.choice()
    }

    pub fn state(&self) -> CaptureState {
        let current = self.lock();
        let elapsed_ms = current.since.map_or(0, |s| s.elapsed().as_millis() as u64);
        CaptureState { elapsed_ms, ..current.state.clone() }
    }

    fn enter(&self, change: impl FnOnce(&mut Current)) {
        change(&mut self.lock());
        (self.notify)(self.state());
    }

    pub fn start(self: &Arc<Self>, request: Request) -> Result<()> {
        let (stop, dropped) = {
            let mut current = self.lock();
            if current.state.step != Step::Idle {
                return Err(Error::Invalid("Un enregistrement d’écran est déjà en cours".into()));
            }
            current.state = CaptureState { step: Step::Choosing, ..CaptureState::default() };
            current.stop = Arc::default();
            current.dropped = Arc::default();
            (current.stop.clone(), current.dropped.clone())
        };
        (self.notify)(self.state());
        let captures = self.clone();
        thread::spawn(move || {
            let result = captures.run(&request, &stop, &dropped);
            captures.enter(|current| {
                current.since = None;
                current.state = match result {
                    Ok((scene, asset, title)) => CaptureState {
                        scene_id: Some(scene),
                        asset_id: Some(asset),
                        title: Some(title),
                        ..CaptureState::default()
                    },
                    Err(Error::Cancelled) => CaptureState::default(),
                    Err(e) => CaptureState { error: Some(e.to_string()), ..CaptureState::default() },
                };
            });
        });
        Ok(())
    }

    fn run(&self, request: &Request, stop: &AtomicBool, dropped: &AtomicBool) -> Result<(String, String, String)> {
        let path = self.vault.temporary(&format!("ecran-{}.mp4", uuid::Uuid::now_v7()));
        let recorded =
            self.screen.record(&request.source, request.sound.as_deref(), &path, stop, &|| self.show_or_hide(request, true), &|| {
                self.enter(|current| {
                    current.state.step = Step::Recording;
                    current.since = Some(Instant::now());
                });
            });
        self.show_or_hide(request, false);
        let saved = recorded.and_then(|()| {
            if dropped.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            self.enter(|current| {
                current.state.step = Step::Saving;
                current.since = None;
            });
            self.studio.add_screen(&request.content_id, request.scene_id.as_deref(), &path)
        });
        let _ = fs::remove_file(&path);
        saved
    }

    fn show_or_hide(&self, request: &Request, hidden: bool) {
        if request.hide {
            (self.hide)(hidden);
        }
    }

    pub fn finish(&self) {
        self.lock().stop.store(true, Ordering::Relaxed);
    }

    pub fn discard(&self) {
        self.lock().dropped.store(true, Ordering::Relaxed);
        self.finish();
    }

    /// L'application se ferme : ce qui est filmé est gardé avant de partir.
    pub fn close(&self) {
        self.finish();
        let limit = Instant::now();
        while self.state().step != Step::Idle && limit.elapsed().as_secs() < 25 {
            if self.state().step == Step::Choosing {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
