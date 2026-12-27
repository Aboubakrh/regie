//! Atelier vidéo : fichiers, plans, sons et assemblage.
mod sound;
mod words;

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use chrono::Utc;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{
    jobs::{Job, JobKind, Jobs},
    ports::{MediaExchange, MediaTools, MediaVault, Need, Preview, Store},
    preferences::Preferences,
    workspace::Workspace,
};
use crate::domain::{
    entity::{Asset, CaptionStyle, Category, Content, Cue, Kind, Origin, Scene, SceneState, Track},
    error::{Error, Result},
    media::{category_of, folder_name, is_voice, scene_number},
    montage::{Clip, Montage, Source},
    storyboard::{fit_durations, split_script},
};

pub const RENDER_FOLDER: &str = "Montages";
const FILES_FOLDER: &str = "Fichiers";

pub enum Notice {
    /// Des éléments ont été créés ou modifiés : à afficher et à synchroniser.
    Records,
    /// Un fichier ou un aperçu vient d'arriver sur ce PC.
    Media,
    Message(String),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    /// Fichiers présents sur ce PC.
    available: Vec<String>,
    posters: Vec<String>,
    /// Vidéos dont la version légère est prête.
    proxies: Vec<String>,
    used_bytes: u64,
    tools: bool,
}

type Entry<T> = (String, T);

pub struct Studio {
    workspace: Arc<Workspace>,
    store: Arc<dyn Store>,
    vault: Arc<dyn MediaVault>,
    tools: Arc<dyn MediaTools>,
    pub jobs: Arc<Jobs>,
    preferences: Arc<Preferences>,
    previews: Sender<Asset>,
    renders: Mutex<HashMap<String, Arc<AtomicBool>>>,
    claimed: Mutex<HashSet<String>>,
    /// Un seul import à la fois : deux fichiers de même nom ne se croisent pas.
    importing: Mutex<()>,
    /// Deux lectures du même réglage n'en fabriquent qu'un fichier.
    treating: Mutex<()>,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn patch(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl Studio {
    pub fn start(
        workspace: Arc<Workspace>,
        store: Arc<dyn Store>,
        vault: Arc<dyn MediaVault>,
        tools: Arc<dyn MediaTools>,
        jobs: Arc<Jobs>,
        preferences: Arc<Preferences>,
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let (previews, queue) = mpsc::channel();
        let studio = Arc::new(Self {
            workspace,
            store,
            vault,
            tools,
            jobs,
            preferences,
            previews,
            renders: Mutex::default(),
            claimed: Mutex::default(),
            importing: Mutex::default(),
            treating: Mutex::default(),
            notify: Box::new(notify),
        });
        let assets = studio.live_assets()?;
        studio.vault.sweep(&assets.iter().map(|(_, a)| a.hash.clone()).collect::<Vec<_>>())?;
        for (_, asset) in assets {
            let _ = studio.previews.send(asset);
        }
        let worker = studio.clone();
        thread::spawn(move || worker.make_previews(queue));
        Ok(studio)
    }

    // Lecture

    fn all<T: DeserializeOwned>(&self, kind: Kind) -> Result<Vec<Entry<T>>> {
        let values = self.workspace.list(kind)?;
        Ok(values
            .into_iter()
            .filter_map(|v| Some((v["id"].as_str()?.to_owned(), serde_json::from_value(v).ok()?)))
            .collect())
    }

    fn content(&self, id: &str) -> Result<Content> {
        self.all::<Content>(Kind::Content)?
            .into_iter()
            .find(|(i, _)| i == id)
            .map(|(_, c)| c)
            .ok_or(Error::NotFound)
    }

    fn scenes(&self, content_id: &str) -> Result<Vec<Entry<Scene>>> {
        let mut scenes = self.all::<Scene>(Kind::Scene)?;
        scenes.retain(|(_, s)| s.content_id == content_id);
        scenes.sort_by(|a, b| a.1.position.total_cmp(&b.1.position).then_with(|| a.0.cmp(&b.0)));
        Ok(scenes)
    }

    fn cues(&self, content_id: &str) -> Result<Vec<Entry<Cue>>> {
        let mut cues = self.all::<Cue>(Kind::Cue)?;
        cues.retain(|(_, c)| c.content_id == content_id);
        Ok(cues)
    }

    /// Fichiers encore utiles : ni supprimés, ni liés à un contenu supprimé.
    fn live_assets(&self) -> Result<Vec<Entry<Asset>>> {
        let contents: HashSet<String> =
            self.all::<Content>(Kind::Content)?.into_iter().map(|(id, _)| id).collect();
        let mut assets = self.all::<Asset>(Kind::Asset)?;
        assets.retain(|(_, a)| a.content_id.as_ref().is_none_or(|c| contents.contains(c)));
        Ok(assets)
    }

    pub fn library(&self) -> Result<Library> {
        let available = self.vault.hashes()?;
        let with = |preview| -> Vec<String> {
            available.iter().filter(|h| self.vault.preview(h, preview).exists()).cloned().collect()
        };
        let (posters, proxies) = (with(Preview::Poster), with(Preview::Proxy));
        Ok(Library { posters, proxies, used_bytes: self.vault.used_bytes(), tools: self.tools.available(), available })
    }

    pub fn waveform(&self, hash: &str) -> Vec<u8> {
        fs::read(self.vault.preview(hash, Preview::Waveform)).unwrap_or_default()
    }

    // Import

    /// Copie un fichier dans le coffre. Le même nom remplace la version
    /// précédente partout où elle est utilisée dans le montage.
    pub fn import(&self, content_id: Option<&str>, path: &Path, name: &str) -> Result<Value> {
        let _guard = lock(&self.importing);
        let job = format!("import-{name}-{}", content_id.unwrap_or_default());
        self.jobs.put(Job {
            id: job.clone(),
            kind: JobKind::Import,
            content_id: content_id.map(str::to_owned),
            label: name.to_owned(),
            progress: None,
            bytes: None,
        });
        let result = self.import_file(content_id, path, name, Origin::Import);
        self.jobs.finish(&job);
        if result.is_ok() {
            (self.notify)(Notice::Records);
            (self.notify)(Notice::Media);
        }
        result
    }

    fn import_file(&self, content_id: Option<&str>, path: &Path, name: &str, origin: Origin) -> Result<Value> {
        let category = category_of(name);
        let info = if category == Category::File || !self.tools.available() {
            Default::default()
        } else {
            self.tools.probe(path, category)?
        };
        let stored = self.vault.store(path)?;
        let assets = self.all::<Asset>(Kind::Asset)?;
        let same_place = |a: &Asset| a.content_id.as_deref() == content_id && a.origin == origin;
        if let Some((id, _)) = assets.iter().find(|(_, a)| same_place(a) && a.hash == stored.hash) {
            return self.find_value(Kind::Asset, id);
        }
        let previous = assets.into_iter().find(|(_, a)| same_place(a) && a.title == name);
        let version = previous.as_ref().map_or(1, |(_, a)| a.version + 1);
        let saved = self.workspace.save(
            Kind::Asset,
            previous.as_ref().map(|(id, _)| id.clone()),
            patch(json!({
                "title": name, "contentId": content_id, "category": category, "origin": origin,
                "hash": stored.hash, "size": stored.size, "durationMs": info.duration_ms,
                "width": info.width, "height": info.height, "hasAudio": info.has_audio,
                "version": version, "updatedAt": Utc::now(), "captions": [],
            })),
        )?;
        let id = saved["id"].as_str().unwrap_or_default();
        let asset: Asset = serde_json::from_value(saved.clone()).map_err(failed)?;
        if let Some(content_id) = content_id.filter(|_| origin == Origin::Import) {
            if previous.is_some() {
                self.follow_new_version(content_id, id, &asset)?;
            } else {
                self.place(content_id, id, &asset)?;
            }
        }
        let _ = self.previews.send(asset);
        Ok(saved)
    }

    fn find_value(&self, kind: Kind, id: &str) -> Result<Value> {
        self.workspace.list(kind)?.into_iter().find(|v| v["id"] == id).ok_or(Error::NotFound)
    }

    /// Un nouveau fichier rejoint seul le plan que son nom désigne.
    fn place(&self, content_id: &str, id: &str, asset: &Asset) -> Result<()> {
        match asset.category {
            Category::Video | Category::Image => {
                let scenes = self.scenes(content_id)?;
                let target = scene_number(&asset.title).and_then(|n| scenes.get(n - 1));
                if let Some((scene_id, scene)) = target.filter(|(_, s)| s.asset_id.is_none()) {
                    let mut change = json!({"assetId": id, "state": SceneState::Done, "inMs": 0});
                    if scene.narration.is_empty() && asset.duration_ms > 0 {
                        change["durationMs"] = json!(asset.duration_ms);
                    }
                    self.workspace.save(Kind::Scene, Some(scene_id.clone()), patch(change))?;
                }
            }
            Category::Audio if is_voice(&asset.title) => {
                if self.cues(content_id)?.iter().all(|(_, c)| c.track != Track::Voice) {
                    let cue = json!({
                        "title": asset.title, "contentId": content_id, "assetId": id,
                        "track": Track::Voice, "durationMs": asset.duration_ms,
                    });
                    self.workspace.save(Kind::Cue, None, patch(cue))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Range une vidéo filmée et la place sur son plan. La prise précédente reste dans les fichiers.
    pub(super) fn add_take(&self, content_id: &str, scene_id: &str, path: &Path) -> Result<(String, String)> {
        let scenes = self.scenes(content_id)?;
        let number = scenes.iter().position(|(id, _)| id == scene_id).ok_or(Error::NotFound)? + 1;
        let used: Vec<String> = self
            .all::<Asset>(Kind::Asset)?
            .into_iter()
            .filter(|(_, a)| a.content_id.as_deref() == Some(content_id))
            .map(|(_, a)| a.title)
            .collect();
        let title = (1..)
            .map(|take| format!("Plan {number:02} prise {take}.mp4"))
            .find(|name| !used.contains(name))
            .ok_or(Error::NotFound)?;
        let asset = self.import(Some(content_id), path, &title)?;
        let asset_id = asset["id"].as_str().unwrap_or_default().to_owned();
        let mut change = json!({"assetId": asset_id, "state": SceneState::Done, "inMs": 0});
        // Sans voix off, on entend et on garde tout ce qui a été filmé.
        if self.cues(content_id)?.iter().all(|(_, c)| c.track != Track::Voice) {
            change["durationMs"] = asset["durationMs"].clone();
            change["volume"] = json!(1.0);
        }
        self.workspace.save(Kind::Scene, Some(scene_id.to_owned()), patch(change))?;
        (self.notify)(Notice::Records);
        Ok((asset_id, title))
    }

    /// Un son qui jouait en entier continue de jouer en entier.
    fn follow_new_version(&self, content_id: &str, id: &str, asset: &Asset) -> Result<()> {
        for (cue_id, cue) in self.cues(content_id)?.into_iter().filter(|(_, c)| c.asset_id == id) {
            if cue.in_ms == 0 || cue.in_ms + cue.duration_ms > asset.duration_ms {
                let duration = asset.duration_ms.saturating_sub(cue.in_ms);
                self.workspace.save(Kind::Cue, Some(cue_id), patch(json!({"durationMs": duration})))?;
            }
        }
        Ok(())
    }

    // Plans

    /// Crée les plans à partir du script. Refusé s'il y en a déjà.
    pub fn split_script(&self, content_id: &str) -> Result<usize> {
        if !self.scenes(content_id)?.is_empty() {
            return Err(Error::Invalid("Cette vidéo a déjà des plans".into()));
        }
        let beats = split_script(&self.content(content_id)?.script, self.preferences.get().words_per_minute);
        if beats.is_empty() {
            return Err(Error::Invalid("Le script est vide".into()));
        }
        for (i, beat) in beats.iter().enumerate() {
            let scene = json!({
                "title": "Plan", "contentId": content_id, "position": i + 1,
                "narration": beat.narration, "durationMs": beat.duration_ms,
            });
            self.workspace.save(Kind::Scene, None, patch(scene))?;
        }
        // Les fichiers numérotés arrivés avant le découpage prennent leur place.
        for (id, asset) in self.live_assets()? {
            if asset.content_id.as_deref() == Some(content_id) && asset.origin == Origin::Import {
                self.place(content_id, &id, &asset)?;
            }
        }
        (self.notify)(Notice::Records);
        Ok(beats.len())
    }

    /// Ajuste la durée des plans pour finir en même temps que la voix.
    pub fn fit_to_voice(&self, content_id: &str) -> Result<()> {
        let cues = self.cues(content_id)?;
        let end = cues
            .iter()
            .filter(|(_, c)| c.track == Track::Voice)
            .map(|(_, c)| c.start_ms + c.duration_ms)
            .max()
            .ok_or_else(|| Error::Invalid("Ajoute d’abord une voix".into()))?;
        let scenes = self.scenes(content_id)?;
        let durations: Vec<u64> = scenes.iter().map(|(_, s)| s.duration_ms).collect();
        for ((id, scene), duration) in scenes.iter().zip(fit_durations(&durations, end)) {
            if scene.duration_ms != duration {
                self.workspace.save(Kind::Scene, Some(id.clone()), patch(json!({"durationMs": duration})))?;
            }
        }
        (self.notify)(Notice::Records);
        Ok(())
    }

    // Dossiers

    /// Dossier de la vidéo sur ce PC, créé à la première demande.
    pub fn folder(&self, content_id: &str) -> Result<PathBuf> {
        let folders = self.store.folders()?;
        if let Some((_, path)) = folders.iter().find(|(id, _)| id == content_id) {
            fs::create_dir_all(path).map_err(failed)?;
            return Ok(path.clone());
        }
        let name = folder_name(&self.content(content_id)?.title);
        let projects = self.preferences.projects_dir();
        let path = (1..)
            .map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") })
            .map(|n| projects.join(n))
            .find(|p| !p.exists() && folders.iter().all(|(_, used)| used != p))
            .ok_or(Error::NotFound)?;
        fs::create_dir_all(&path).map_err(failed)?;
        self.store.set_folder(content_id, &path)?;
        Ok(path)
    }

    /// Dépose les fichiers dans le dossier, pour les ouvrir dans un autre logiciel.
    pub fn copy_to_folder(&self, content_id: &str) -> Result<PathBuf> {
        let folder = self.folder(content_id)?.join(FILES_FOLDER);
        fs::create_dir_all(&folder).map_err(failed)?;
        for (_, asset) in self.live_assets()? {
            let ours = asset.content_id.as_deref() == Some(content_id) && asset.origin == Origin::Import;
            if ours && let Some(source) = self.vault.path(&asset.hash) {
                // Un titre reçu de l'autre PC ne doit jamais désigner un autre dossier.
                let name = Path::new(&asset.title).file_name().ok_or(Error::Rejected)?;
                fs::copy(source, folder.join(name)).map_err(failed)?;
            }
        }
        Ok(folder)
    }

    // Assemblage

    pub fn montage(&self, content_id: &str, draft: bool) -> Result<Montage> {
        let assets: HashMap<String, Asset> = self.all::<Asset>(Kind::Asset)?.into_iter().collect();
        let local = |asset: &Asset| {
            self.vault
                .path(&asset.hash)
                .ok_or_else(|| Error::Invalid(format!("« {} » n’est pas encore arrivé sur ce PC", asset.title)))
        };
        let scenes = self.scenes(content_id)?;
        if scenes.is_empty() {
            return Err(Error::Invalid("Ajoute au moins un plan".into()));
        }
        let mut clips = Vec::new();
        for (_, scene) in &scenes {
            let asset = scene.asset_id.as_ref().and_then(|id| assets.get(id));
            let source = match asset {
                Some(a) if a.category == Category::Video => Source::Video(local(a)?),
                Some(a) if a.category == Category::Image => Source::Image(local(a)?),
                _ => Source::Missing,
            };
            clips.push(Clip {
                source,
                in_ms: scene.in_ms,
                duration_ms: scene.duration_ms.max(100),
                fit: scene.fit,
                volume: if asset.is_some_and(|a| a.has_audio) { scene.volume } else { 0.0 },
            });
        }
        let missing = clips.iter().filter(|c| c.source == Source::Missing).count();
        if missing > 0 && !draft {
            let plans = if missing == 1 { "1 plan".into() } else { format!("{missing} plans") };
            return Err(Error::Invalid(format!(
                "Il reste {plans} sans image. Assemble un brouillon en attendant."
            )));
        }
        let sounds = self.sounds(content_id, &assets, local)?;
        let settings = self.preferences.get();
        // Un brouillon doit sortir vite : 30 images par seconde suffisent.
        let fps = if draft { 30 } else { settings.fps };
        let content = self.content(content_id)?;
        let captions =
            if content.caption_style == CaptionStyle::None { Vec::new() } else { self.captions(content_id, &assets)? };
        Ok(Montage {
            aspect: content.aspect,
            draft,
            fps,
            quality: settings.quality,
            clips,
            sounds,
            captions,
            caption_style: content.caption_style,
            caption_place: content.caption_place,
        })
    }

    /// Lance l'assemblage en arrière-plan.
    pub fn render(self: &Arc<Self>, content_id: &str, draft: bool) -> Result<()> {
        if !self.tools.available() {
            return Err(Error::NoTools);
        }
        let title = self.content(content_id)?.title;
        let montage = self.montage(content_id, draft)?;
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut renders = lock(&self.renders);
            if renders.contains_key(content_id) {
                return Err(Error::Invalid("Un assemblage est déjà en cours".into()));
            }
            renders.insert(content_id.to_owned(), cancel.clone());
        }
        let job = render_job(content_id);
        self.jobs.put(Job {
            id: job.clone(),
            kind: JobKind::Render,
            content_id: Some(content_id.to_owned()),
            label: title.clone(),
            progress: Some(0.0),
            bytes: None,
        });
        let (studio, content_id) = (self.clone(), content_id.to_owned());
        thread::spawn(move || {
            let result = studio.run_render(&content_id, &montage, &cancel, &job);
            lock(&studio.renders).remove(&content_id);
            studio.jobs.finish(&job);
            match result {
                Ok(path) => {
                    (studio.notify)(Notice::Records);
                    (studio.notify)(Notice::Media);
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    (studio.notify)(Notice::Message(format!("Vidéo assemblée : {name}")));
                }
                Err(Error::Cancelled) => {}
                Err(e) => (studio.notify)(Notice::Message(format!("Assemblage de « {title} » : {e}"))),
            }
        });
        Ok(())
    }

    fn run_render(&self, content_id: &str, montage: &Montage, cancel: &AtomicBool, job: &str) -> Result<PathBuf> {
        let output = self.vault.temporary(&format!("{job}.mp4"));
        let live = self.live_image(content_id);
        let rendered =
            self.tools.render(montage, &output, &live, cancel, &|p| self.jobs.progress(job, p)).and_then(|()| {
                let folder = self.folder(content_id)?.join(RENDER_FOLDER);
                fs::create_dir_all(&folder).map_err(failed)?;
                let suffix = if montage.draft { " brouillon" } else { "" };
                let known: Vec<String> =
                    self.all::<Asset>(Kind::Asset)?.into_iter().map(|(_, a)| a.title).collect();
                let base = folder_name(&self.content(content_id)?.title);
                let name = (1..)
                    .map(|n| format!("{base} v{n}{suffix}.mp4"))
                    .find(|n| !folder.join(n).exists() && !known.contains(n))
                    .ok_or(Error::NotFound)?;
                self.import_file(Some(content_id), &output, &name, Origin::Render)?;
                fs::copy(&output, folder.join(&name)).map_err(failed)?;
                Ok(folder.join(name))
            });
        let _ = fs::remove_file(&output);
        let _ = fs::remove_file(&live);
        rendered
    }

    pub fn cancel_render(&self, content_id: &str) {
        if let Some(cancel) = lock(&self.renders).get(content_id) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Dernière image produite par l'assemblage en cours.
    pub fn live_image(&self, content_id: &str) -> PathBuf {
        self.vault.temporary(&format!("{}.jpg", render_job(content_id)))
    }

    // Aperçus

    fn make_previews(&self, queue: Receiver<Asset>) {
        for asset in queue {
            if self.tools.available()
                && let Some(source) = self.vault.path(&asset.hash)
            {
                self.make_preview(&asset, &source);
            }
        }
    }

    fn make_preview(&self, asset: &Asset, source: &Path) {
        let target = |p| self.vault.preview(&asset.hash, p);
        let mut made = false;
        if matches!(asset.category, Category::Video | Category::Image) && !target(Preview::Poster).exists() {
            let at = (asset.duration_ms / 3).min(1_000);
            made |= self.tools.poster(source, at, &target(Preview::Poster)).is_ok();
        }
        if asset.has_audio && !target(Preview::Waveform).exists() {
            made |= self.tools.waveform(source, &target(Preview::Waveform)).is_ok();
        }
        if made {
            (self.notify)(Notice::Media);
        }
        if asset.category == Category::Video && !target(Preview::Proxy).exists() {
            let id = format!("apercu-{}", asset.hash);
            self.jobs.put(Job {
                id: id.clone(),
                kind: JobKind::Preview,
                content_id: asset.content_id.clone(),
                label: asset.title.clone(),
                progress: Some(0.0),
                bytes: None,
            });
            let done = self.tools.proxy(source, asset.duration_ms, &target(Preview::Proxy), &|p| {
                self.jobs.progress(&id, p)
            });
            self.jobs.finish(&id);
            if done.is_ok() {
                (self.notify)(Notice::Media);
            }
        }
    }
}

fn render_job(content_id: &str) -> String {
    // L'identifiant sert de nom de fichier.
    let safe: String = content_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    format!("montage-{safe}")
}

impl MediaExchange for Studio {
    fn claim_missing(&self) -> Vec<Need> {
        let mut claimed = lock(&self.claimed);
        let mut needs = Vec::new();
        for (_, asset) in self.live_assets().unwrap_or_default() {
            if !asset.hash.is_empty()
                && self.vault.path(&asset.hash).is_none()
                && claimed.insert(asset.hash.clone())
            {
                needs.push(Need { offset: self.vault.partial_size(&asset.hash), hash: asset.hash });
            }
        }
        needs
    }

    fn release(&self, needs: &[Need]) {
        let mut claimed = lock(&self.claimed);
        for need in needs {
            claimed.remove(&need.hash);
            self.jobs.finish(&format!("reception-{}", need.hash));
        }
    }

    fn open(&self, hash: &str) -> Option<File> {
        File::open(self.vault.path(hash)?).ok()
    }

    fn open_partial(&self, hash: &str) -> Result<File> {
        let asset = self.live_assets()?.into_iter().map(|(_, a)| a).find(|a| a.hash == hash);
        let asset = asset.ok_or(Error::Rejected)?;
        self.jobs.put(Job {
            id: format!("reception-{hash}"),
            kind: JobKind::Receive,
            content_id: asset.content_id,
            label: asset.title,
            progress: Some(0.0),
            bytes: Some(asset.size),
        });
        self.vault.open_partial(hash)
    }

    fn received(&self, hash: &str, progress: f64) {
        self.jobs.progress(&format!("reception-{hash}"), progress);
    }

    fn complete(&self, hash: &str) -> Result<()> {
        let accepted = self.vault.accept_partial(hash);
        self.jobs.finish(&format!("reception-{hash}"));
        accepted?;
        if let Some((_, asset)) = self.live_assets()?.into_iter().find(|(_, a)| a.hash == hash) {
            let _ = self.previews.send(asset);
        }
        (self.notify)(Notice::Media);
        Ok(())
    }
}
