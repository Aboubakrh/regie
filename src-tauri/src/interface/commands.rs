//! Points d'entrée appelés par React. Aucune règle métier ici.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, State};
use tauri_plugin_opener::{open_path, reveal_item_in_dir};

use super::background;
use crate::{
    application::{
        capture::{CaptureState, Captures, Request},
        filming::{Filming, FilmingState},
        jobs::Job,
        news::{self, News},
        online::Finder,
        phones::{PhoneView, Phones},
        ports::{Input, ScreenChoice},
        preferences::Preferences,
        recording::Recordings,
        speech::{Dictation, Speech, SpeechStatus},
        studio::{Applied, Library, Studio, Subject},
        transfers::{TransferView, Transfers},
        workspace::Workspace,
    },
    domain::{
        console::Loudness,
        entity::{Aspect, Kind},
        error::{Error, Result},
        export::Export,
        grade::Grade,
        music::Recipe,
        online::{Page, Query},
        peer::Device,
        picture::Framing,
        settings::Settings,
        sfx::{self, Effect},
        voice::{Span, Treatment},
    },
    infrastructure::{
        media_server::MediaServer,
        phone_server::{Invitation, PhoneServer},
        sync_engine::{SyncEngine, SyncStatus},
    },
};

type Engine<'a> = State<'a, Arc<SyncEngine>>;
type Atelier<'a> = State<'a, Arc<Studio>>;
type Voice<'a> = State<'a, Arc<Recordings>>;
type Camera<'a> = State<'a, Arc<Filming>>;
type Recorder<'a> = State<'a, Arc<Captures>>;
type Ears<'a> = State<'a, Arc<Speech>>;
type Courier<'a> = State<'a, Arc<Transfers>>;

#[tauri::command(async)]
pub fn list_records(workspace: State<Arc<Workspace>>, kind: Kind) -> Result<Vec<Value>> {
    workspace.list(kind)
}

#[tauri::command(async)]
pub fn save_record(
    workspace: State<Arc<Workspace>>,
    engine: Engine,
    news: State<Arc<News>>,
    kind: Kind,
    id: Option<String>,
    patch: Map<String, Value>,
) -> Result<Value> {
    let saved = workspace.save(kind, id, patch)?;
    if kind == Kind::Routine {
        workspace.run_routines(chrono::Local::now().date_naive())?;
    }
    engine.request_sync();
    news.changed(news::RECORDS);
    Ok(saved)
}

#[tauri::command(async)]
pub fn remove_record(
    workspace: State<Arc<Workspace>>,
    engine: Engine,
    news: State<Arc<News>>,
    kind: Kind,
    id: String,
) -> Result<()> {
    workspace.remove(kind, &id)?;
    engine.request_sync();
    news.changed(news::RECORDS);
    Ok(())
}

#[tauri::command(async)]
pub fn restore_record(
    workspace: State<Arc<Workspace>>,
    engine: Engine,
    news: State<Arc<News>>,
    kind: Kind,
    id: String,
) -> Result<()> {
    workspace.restore(kind, &id)?;
    engine.request_sync();
    news.changed(news::RECORDS);
    Ok(())
}

#[tauri::command(async)]
pub fn sync_status(engine: Engine) -> Result<SyncStatus> {
    engine.status()
}

#[tauri::command(async)]
pub fn sync_now(engine: Engine) {
    engine.sync_all();
}

#[tauri::command(async)]
pub fn open_pairing(engine: Engine, shares: bool) -> String {
    engine.open_pairing(shares)
}

#[tauri::command(async)]
pub fn close_pairing(engine: Engine) {
    engine.close_pairing();
}

#[tauri::command(async)]
pub fn pair_device(engine: Engine, target: String, code: String, shares: bool) -> Result<Device> {
    engine.pair(target.trim(), code.trim(), shares)
}

#[tauri::command(async)]
pub fn forget_device(engine: Engine, id: String) -> Result<()> {
    engine.forget(&id)
}

#[tauri::command(async)]
pub fn rename_device(engine: Engine, name: String) -> Result<()> {
    engine.rename(&name)
}

#[tauri::command(async)]
pub fn media_url(server: State<MediaServer>) -> String {
    server.base_url.clone()
}

#[tauri::command(async)]
pub fn library(studio: Atelier) -> Result<Library> {
    studio.library()
}

#[tauri::command(async)]
pub fn waveform(studio: Atelier, hash: String) -> Vec<u8> {
    studio.waveform(&hash)
}

#[tauri::command(async)]
pub fn list_jobs(studio: Atelier) -> Vec<Job> {
    studio.jobs.all()
}

/// Importe tout ce qui peut l'être et renvoie les fichiers refusés.
#[tauri::command(async)]
pub fn import_files(studio: Atelier, content_id: Option<String>, paths: Vec<PathBuf>) -> Vec<String> {
    let name_of = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    paths
        .iter()
        .filter_map(|p| {
            let made = match &content_id {
                Some(id) => studio.import(Some(id), p, &name_of(p)),
                None => studio.import_shared(p, &name_of(p)),
            };
            made.err().map(|e| format!("{} : {e}", name_of(p)))
        })
        .collect()
}

#[tauri::command(async)]
pub fn sound_effects() -> &'static [Effect] {
    sfx::catalog()
}

/// Range un bruitage dans une vidéo, ou dans la bibliothèque sans `content_id`.
#[tauri::command(async)]
pub fn use_effect(studio: Atelier, content_id: Option<String>, id: String) -> Result<Value> {
    studio.use_effect(content_id.as_deref(), &id)
}

/// Copie un fichier d'une vidéo vers la bibliothèque, ou l'inverse.
#[tauri::command(async)]
pub fn copy_asset(studio: Atelier, content_id: Option<String>, asset_id: String) -> Result<Value> {
    studio.copy_asset(&asset_id, content_id.as_deref())
}

#[tauri::command(async)]
pub fn search_online(finder: State<Arc<Finder>>, query: Query) -> Result<Page> {
    finder.search(&query)
}

#[tauri::command(async)]
pub fn take_online(finder: State<Arc<Finder>>, content_id: Option<String>, id: String) -> Result<Value> {
    finder.take(content_id.as_deref(), &id)
}

#[tauri::command(async)]
pub fn register_online(finder: State<Arc<Finder>>, email: String) -> Result<()> {
    finder.register(&email)
}

#[tauri::command(async)]
pub fn split_script(studio: Atelier, content_id: String) -> Result<usize> {
    studio.split_script(&content_id)
}

#[tauri::command(async)]
pub fn fit_to_voice(studio: Atelier, content_id: String) -> Result<()> {
    studio.fit_to_voice(&content_id)
}

#[tauri::command(async)]
pub fn voice_spans(studio: Atelier, content_id: String) -> Result<Vec<Span>> {
    studio.voice_spans(&content_id)
}

/// Prépare la voix traitée et renvoie son adresse auprès du lecteur.
#[tauri::command(async)]
pub fn treat_voice(studio: Atelier, hash: String, treatment: Treatment) -> Result<String> {
    studio.treated(&hash, &treatment)?;
    Ok(format!("{hash}.{}", treatment.key()))
}

#[tauri::command(async)]
pub fn cut_silences(studio: Atelier, cue_id: String) -> Result<u64> {
    studio.cut_silences(&cue_id)
}

#[tauri::command(async)]
pub fn compose_music(studio: Atelier, content_id: String, recipe: Recipe) -> Result<Value> {
    studio.compose(&content_id, &recipe)
}

#[tauri::command(async)]
pub fn list_microphones(recordings: Voice) -> Result<Vec<Input>> {
    recordings.inputs()
}

#[tauri::command(async)]
pub fn open_microphone(recordings: Voice, content_id: String, input: String, dictation: bool) -> Result<()> {
    recordings.open(&content_id, &input, if dictation { "Dictée" } else { "Voix" })
}

#[tauri::command(async)]
pub fn close_microphone(recordings: Voice) -> Result<()> {
    recordings.close()
}

#[tauri::command(async)]
pub fn record_voice(recordings: Voice) -> Result<()> {
    recordings.record()
}

#[tauri::command(async)]
pub fn pause_voice(recordings: Voice) {
    recordings.pause();
}

#[tauri::command(async)]
pub fn finish_voice(recordings: Voice) -> Result<Option<Value>> {
    recordings.finish()
}

#[tauri::command(async)]
pub fn discard_voice(recordings: Voice) {
    recordings.discard();
}

#[tauri::command(async)]
pub fn open_filming(filming: Camera, content_id: String, scene_id: String) {
    filming.open(&content_id, &scene_id);
}

#[tauri::command(async)]
pub fn close_filming(filming: Camera) {
    filming.close();
}

#[tauri::command(async)]
pub fn aim_filming(filming: Camera, scene_id: String) -> Result<()> {
    filming.aim(&scene_id)
}

#[tauri::command(async)]
pub fn filming_state(filming: Camera) -> Option<FilmingState> {
    filming.state()
}

/// Image du téléphone en JPEG, vide si rien n'a changé.
#[tauri::command(async)]
pub fn filming_picture(filming: Camera) -> tauri::ipc::Response {
    tauri::ipc::Response::new(filming.picture().unwrap_or_default())
}

#[tauri::command(async)]
pub fn filming_shutter(filming: Camera) -> Result<()> {
    filming.shutter()
}

#[tauri::command(async)]
pub fn filming_camera(filming: Camera) -> Result<()> {
    filming.open_camera()
}

#[tauri::command(async)]
pub fn filming_free_cable(filming: Camera) -> Result<()> {
    filming.free_cable()
}

#[tauri::command(async)]
pub fn filming_forget_phone(filming: Camera) -> Result<()> {
    filming.forget_phone()
}

#[tauri::command(async)]
pub fn filming_tap(filming: Camera, x: f64, y: f64, landscape: bool) -> Result<()> {
    filming.tap(x, y, landscape)
}

#[tauri::command(async)]
pub fn speech_status(speech: Ears) -> SpeechStatus {
    speech.status()
}

#[tauri::command(async)]
pub fn install_speech(speech: Ears) {
    speech.install();
}

#[tauri::command(async)]
pub fn cancel_install_speech(speech: Ears) {
    speech.cancel_install();
}

/// Importe un son ou une vidéo déjà enregistrés, pour les écouter.
#[tauri::command(async)]
pub fn import_voice(studio: Atelier, content_id: String, path: PathBuf) -> Result<Value> {
    let name = path.file_name().ok_or(Error::NotFound)?.to_string_lossy().into_owned();
    studio.import(Some(&content_id), &path, &name)
}

#[tauri::command(async)]
pub fn dictate(speech: Ears, content_id: String, asset_id: String, language: Option<String>) -> Result<Dictation> {
    speech.dictate(&content_id, &asset_id, language)
}

#[tauri::command(async)]
pub fn caption(speech: Ears, content_id: String, asset_id: String, language: Option<String>) -> Result<usize> {
    speech.caption(&content_id, &asset_id, language)
}

#[tauri::command(async)]
pub fn read_words(speech: Ears, content_id: String, asset_id: String, language: Option<String>) -> Result<usize> {
    speech.read(&content_id, &asset_id, language)
}

#[tauri::command(async)]
pub fn cancel_transcription(speech: Ears) {
    speech.cancel();
}

#[tauri::command(async)]
pub fn save_template(studio: Atelier, content_id: String, title: String, kept: Vec<String>) -> Result<Value> {
    studio.save_template(&content_id, &title, &kept)
}

#[tauri::command(async)]
pub fn apply_template(studio: Atelier, content_id: String, template_id: String, with_script: bool) -> Result<Applied> {
    studio.apply_template(&content_id, &template_id, with_script)
}

#[tauri::command(async)]
pub fn follow(studio: Atelier, scene_id: String, subject: Subject) -> Result<Vec<Framing>> {
    studio.follow(&scene_id, subject)
}

#[tauri::command(async)]
pub fn render(studio: Atelier, content_id: String, draft: bool) -> Result<()> {
    studio.render(&content_id, draft)
}

#[tauri::command(async)]
pub fn export(studio: Atelier, content_id: String, export: Export) -> Result<()> {
    studio.export(&content_id, export)
}

/// Montre le dernier export dans l'explorateur de fichiers, ou le dossier de la vidéo.
#[tauri::command(async)]
pub fn show_export(studio: Atelier, content_id: String) -> Result<()> {
    let shown = match studio.last_export(&content_id) {
        Some(file) => reveal_item_in_dir(file),
        None => open_path(studio.folder(&content_id)?, None::<&str>),
    };
    shown.map_err(|e| Error::File(e.to_string()))
}

#[tauri::command(async)]
pub fn save_copy(studio: Atelier, asset_id: String, path: PathBuf) -> Result<()> {
    studio.save_copy(&asset_id, &path)
}

/// Renvoie les modèles refusés, avec la raison.
#[tauri::command(async)]
pub fn import_transitions(studio: Atelier, paths: Vec<PathBuf>) -> Vec<String> {
    paths.iter().filter_map(|p| studio.import_transition(p).err().map(|e| e.to_string())).collect()
}

#[tauri::command(async)]
pub fn animation_frames(studio: Atelier, asset_id: String) -> Result<String> {
    studio.animation_frames(&asset_id)
}

#[tauri::command(async)]
pub fn transition_strip(studio: Atelier, asset_id: String, aspect: Aspect) -> Result<String> {
    studio.transition_strip(&asset_id, aspect)
}

#[tauri::command(async)]
pub fn cancel_render(studio: Atelier, content_id: String) {
    studio.cancel_render(&content_id);
}

#[tauri::command(async)]
pub fn open_folder(studio: Atelier, content_id: String, with_files: bool) -> Result<()> {
    let folder = if with_files { studio.copy_to_folder(&content_id)? } else { studio.folder(&content_id)? };
    open_path(folder, None::<&str>).map_err(|e| Error::File(e.to_string()))
}

#[tauri::command(async)]
pub fn list_transfers(transfers: Courier) -> Result<Vec<TransferView>> {
    transfers.list()
}

#[tauri::command(async)]
pub fn send_files(transfers: Courier, peer_id: String, paths: Vec<PathBuf>) -> Result<()> {
    transfers.send(&peer_id, &paths)
}

#[tauri::command(async)]
pub fn cancel_transfer(transfers: Courier, id: String) -> Result<()> {
    transfers.cancel(&id)
}

#[tauri::command(async)]
pub fn retry_transfer(transfers: Courier, id: String) -> Result<()> {
    transfers.retry(&id)
}

#[tauri::command(async)]
pub fn clear_transfers(transfers: Courier) -> Result<()> {
    transfers.clear_finished()
}

/// Montre le fichier dans l'explorateur, ou au moins le dossier qui le contient.
#[tauri::command(async)]
pub fn show_transfer(transfers: Courier, id: String) -> Result<()> {
    let path = transfers.location(&id)?;
    reveal_item_in_dir(&path)
        .or_else(|_| open_path(path.parent().unwrap_or(&path), None::<&str>))
        .map_err(|e| Error::File(e.to_string()))
}

#[tauri::command(async)]
pub fn open_inbox(transfers: Courier) -> Result<()> {
    open_path(transfers.inbox()?, None::<&str>).map_err(|e| Error::File(e.to_string()))
}

/// Réglages, avec les dossiers réellement utilisés.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    received_path: PathBuf,
    projects_path: PathBuf,
}

#[tauri::command(async)]
pub fn settings(preferences: State<Arc<Preferences>>) -> SettingsView {
    SettingsView {
        settings: preferences.get(),
        received_path: preferences.received_dir(),
        projects_path: preferences.projects_dir(),
    }
}

#[tauri::command(async)]
pub fn save_settings(
    app: AppHandle,
    preferences: State<Arc<Preferences>>,
    transfers: Courier,
    settings: Settings,
) -> Result<()> {
    settings.check()?;
    let before = preferences.get();
    if settings.received_dir != before.received_dir {
        transfers.leave_inbox()?;
    }
    if settings.background != before.background {
        background::start_with_session(&app, settings.background)?;
    }
    preferences.save(settings)
}

/// Polices installées sur ce PC, par ordre alphabétique.
#[tauri::command(async)]
pub fn list_fonts() -> BTreeSet<String> {
    if let Some(names) = indexed_fonts() {
        return names;
    }
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    // Les noms cachés commencent par un point (macOS) ou une arobase (Windows).
    let names = fonts.faces().filter_map(|f| f.families.first().map(|(name, _)| name.clone()));
    names.filter(|n| !n.starts_with(['.', '@'])).collect()
}

/// Sous Linux, le système tient déjà un index : ouvrir des milliers de
/// fichiers un par un prendrait plusieurs secondes.
#[cfg(target_os = "linux")]
fn indexed_fonts() -> Option<BTreeSet<String>> {
    let output = std::process::Command::new("fc-list").args([":", "family"]).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    // Une ligne liste les traductions d'un même nom, séparées par des virgules.
    let names: BTreeSet<String> = text
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|n| n.replace('\\', ""))
        .filter(|n| !n.is_empty())
        .collect();
    (output.status.success() && !names.is_empty()).then_some(names)
}

#[cfg(not(target_os = "linux"))]
fn indexed_fonts() -> Option<BTreeSet<String>> {
    None
}

#[tauri::command(async)]
pub fn set_peer_shares(engine: Engine, id: String, shares: bool) -> Result<()> {
    engine.set_shares(&id, shares)
}

#[tauri::command(async)]
pub fn screen_choice(captures: Recorder) -> ScreenChoice {
    captures.choice()
}

#[tauri::command(async)]
pub fn screen_state(captures: Recorder) -> CaptureState {
    captures.state()
}

#[tauri::command(async)]
pub fn start_screen(
    captures: Recorder,
    content_id: String,
    scene_id: Option<String>,
    source: String,
    sound: Option<String>,
    hide: bool,
) -> Result<()> {
    captures.start(Request { content_id, scene_id, source, sound, hide })
}

#[tauri::command(async)]
pub fn finish_screen(captures: Recorder) {
    captures.finish();
}

#[tauri::command(async)]
pub fn discard_screen(captures: Recorder) {
    captures.discard();
}

#[tauri::command(async)]
pub fn import_tables(studio: Atelier, paths: Vec<PathBuf>) -> Vec<String> {
    paths.iter().filter_map(|p| studio.import_table(p).err().map(|e| e.to_string())).collect()
}

/// Points de la table en RGBA, ou rien si le réglage ne change rien.
#[tauri::command(async)]
pub fn color_table(studio: Atelier, grade: Grade) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(studio.table(&grade)?.map(|t| t.pixels()).unwrap_or_default()))
}

#[tauri::command(async)]
pub fn measure_loudness(studio: Atelier, content_id: String) -> Result<Loudness> {
    studio.loudness(&content_id)
}

#[tauri::command(async)]
pub fn list_phones(phones: State<Arc<Phones>>) -> Vec<PhoneView> {
    phones.list()
}

#[tauri::command(async)]
pub fn invite_phone(server: State<PhoneServer>, anywhere: bool) -> Result<Invitation> {
    server.invite(anywhere)
}

#[tauri::command(async)]
pub fn close_phone_invitation(server: State<PhoneServer>) {
    server.close_invitation();
}

#[tauri::command(async)]
pub fn forget_phone(server: State<PhoneServer>, id: String) -> Result<()> {
    server.forget(&id)
}
