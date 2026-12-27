//! Tournage avec le téléphone : son image s'affiche dans Régie, et chaque vidéo
//! filmée rejoint le plan choisi.
use std::{
    collections::HashMap,
    fs,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde::Serialize;

use super::{
    ports::{Clip, MediaVault, Phone, PhoneLink},
    studio::Studio,
};
use crate::domain::error::{Error, Result};

/// Essais de copie d'une même vidéo.
const ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmingState {
    pub phone: PhoneLink,
    /// Avancement de la copie, de 0 à 1.
    pub copying: Option<f64>,
    /// Dernière prise rangée.
    pub taken: Option<Taken>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    pub scene_id: String,
    pub asset_id: String,
    pub title: String,
}

struct Session {
    content_id: String,
    scene_id: Mutex<String>,
    ended: AtomicBool,
    state: Mutex<FilmingState>,
    picture: Mutex<Option<Vec<u8>>>,
}

pub struct Filming {
    phone: Arc<dyn Phone>,
    vault: Arc<dyn MediaVault>,
    studio: Arc<Studio>,
    session: Mutex<Option<Arc<Session>>>,
    notify: Box<dyn Fn(FilmingState) + Send + Sync>,
    /// Temps entre deux regards sur le téléphone.
    pace: Duration,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Filming {
    pub fn new(
        phone: Arc<dyn Phone>,
        vault: Arc<dyn MediaVault>,
        studio: Arc<Studio>,
        pace: Duration,
        notify: impl Fn(FilmingState) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self { phone, vault, studio, session: Mutex::default(), notify: Box::new(notify), pace })
    }

    /// Commence à suivre le téléphone, branché ou pas encore.
    pub fn open(self: &Arc<Self>, content_id: &str, scene_id: &str) {
        self.close();
        let session = Arc::new(Session {
            content_id: content_id.to_owned(),
            scene_id: Mutex::new(scene_id.to_owned()),
            ended: AtomicBool::new(false),
            state: Mutex::new(FilmingState { phone: PhoneLink::Searching, copying: None, taken: None, error: None }),
            picture: Mutex::default(),
        });
        *lock(&self.session) = Some(session.clone());
        let filming = self.clone();
        thread::spawn(move || {
            thread::scope(|scope| {
                scope.spawn(|| filming.show(&session));
                filming.follow(&session);
            });
            // Une autre séance a pu s'ouvrir entre-temps : elle garde le téléphone.
            if lock(&filming.session).is_none() {
                filming.phone.release();
            }
        });
    }

    pub fn close(&self) {
        if let Some(session) = lock(&self.session).take() {
            session.ended.store(true, Ordering::Relaxed);
        }
    }

    /// Plan que la prochaine vidéo rejoindra.
    pub fn aim(&self, scene_id: &str) -> Result<()> {
        *lock(&self.current()?.scene_id) = scene_id.to_owned();
        Ok(())
    }

    pub fn state(&self) -> Option<FilmingState> {
        self.current().ok().map(|s| lock(&s.state).clone())
    }

    /// Image la plus récente, donnée une seule fois.
    pub fn picture(&self) -> Option<Vec<u8>> {
        lock(&self.current().ok()?.picture).take()
    }

    pub fn shutter(&self) -> Result<()> {
        self.phone.shutter(&self.serial()?)
    }

    pub fn open_camera(&self) -> Result<()> {
        self.phone.open_camera(&self.serial()?)
    }

    /// Touche l'écran du téléphone, en fraction de sa largeur et de sa hauteur.
    pub fn tap(&self, x: f64, y: f64, landscape: bool) -> Result<()> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return Err(Error::Invalid("Point hors de l’écran".into()));
        }
        self.phone.tap(&self.serial()?, x, y, landscape)
    }

    /// Passe par le Wi-Fi : le port USB du téléphone peut servir au micro.
    pub fn free_cable(&self) -> Result<()> {
        self.phone.free_cable(&self.serial()?)
    }

    pub fn forget_phone(&self) -> Result<()> {
        self.phone.forget()
    }

    fn current(&self) -> Result<Arc<Session>> {
        lock(&self.session).clone().ok_or_else(|| Error::Invalid("Le tournage est fermé".into()))
    }

    fn serial(&self) -> Result<String> {
        match &lock(&self.current()?.state).phone {
            PhoneLink::Ready { serial, .. } => Ok(serial.clone()),
            _ => Err(Error::Invalid("Le téléphone n’est pas prêt".into())),
        }
    }

    fn change(&self, session: &Session, change: impl FnOnce(&mut FilmingState)) {
        let state = {
            let mut state = lock(&session.state);
            change(&mut state);
            state.clone()
        };
        if !session.ended.load(Ordering::Relaxed) {
            (self.notify)(state);
        }
    }

    /// Relance l'image du téléphone chaque fois qu'elle s'arrête.
    fn show(&self, session: &Session) {
        while !session.ended.load(Ordering::Relaxed) {
            let phone = lock(&session.state).phone.clone();
            if let PhoneLink::Ready { serial, .. } = phone {
                let _ = self.phone.watch(&serial, &session.ended, &mut |picture| {
                    *lock(&session.picture) = Some(picture);
                });
            }
            thread::sleep(Duration::from_millis(300).min(self.pace));
        }
    }

    /// Repère les nouvelles vidéos du téléphone. Celles d'avant la séance ne sont pas touchées.
    fn follow(&self, session: &Session) {
        let mut known: Option<(String, HashMap<String, u64>)> = None;
        let mut growing: HashMap<String, u64> = HashMap::new();
        let mut failures = 0;
        while !session.ended.load(Ordering::Relaxed) {
            let link = self.phone.link();
            if lock(&session.state).phone != link {
                self.change(session, |s| s.phone = link.clone());
            }
            if let PhoneLink::Ready { serial, id, .. } = link
                && let Ok(clips) = self.phone.clips(&serial)
            {
                match known.as_mut().filter(|(phone, _)| *phone == id) {
                    None => {
                        known = Some((id, clips.into_iter().map(|c| (c.name, c.size)).collect()));
                        if let Err(e) = self.phone.open_camera(&serial) {
                            self.change(session, |s| s.error = Some(e.to_string()));
                        }
                    }
                    Some((_, known)) => {
                        for clip in clips {
                            if known.get(&clip.name) == Some(&clip.size) {
                                continue;
                            }
                            // Une vidéo est finie quand sa taille ne bouge plus.
                            if clip.size == 0 || growing.insert(clip.name.clone(), clip.size) != Some(clip.size) {
                                continue;
                            }
                            let taken = self.take(session, &serial, &clip);
                            if session.ended.load(Ordering::Relaxed) {
                                break;
                            }
                            // Un câble retiré ou un Wi-Fi faible coupe la copie : on réessaie avant d'abandonner.
                            failures = if taken.is_ok() { 0 } else { failures + 1 };
                            if failures == 0 || failures == ATTEMPTS {
                                known.insert(clip.name, clip.size);
                                failures = 0;
                            }
                            self.change(session, |s| {
                                s.copying = None;
                                match taken {
                                    Ok(taken) => (s.taken, s.error) = (Some(taken), None),
                                    Err(e) => s.error = Some(e.to_string()),
                                }
                            });
                        }
                    }
                }
            }
            thread::sleep(self.pace);
        }
    }

    fn take(&self, session: &Session, serial: &str, clip: &Clip) -> Result<Taken> {
        let scene_id = lock(&session.scene_id).clone();
        self.change(session, |s| (s.copying, s.error) = (Some(0.0), None));
        let temporary = self.vault.temporary(&format!("tournage-{}.mp4", uuid::Uuid::now_v7()));
        let shown = Mutex::new(0.0);
        let copied = self
            .phone
            .copy(serial, clip, &temporary, &session.ended, &|p| {
                let mut shown = lock(&shown);
                if p - *shown >= 0.02 {
                    *shown = p;
                    self.change(session, |s| s.copying = Some(p));
                }
            })
            .and_then(|()| self.studio.add_take(&session.content_id, &scene_id, &temporary));
        let _ = fs::remove_file(&temporary);
        let (asset_id, title) = copied?;
        Ok(Taken { scene_id, asset_id, title })
    }
}
