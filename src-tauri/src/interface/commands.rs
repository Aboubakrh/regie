//! Points d'entrée appelés par React. Aucune règle métier ici.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::{Map, Value};
use tauri::{AppHandle, State};
use tauri_plugin_opener::{open_path, reveal_item_in_dir};

use super::background::Background;
use crate::{
    application::{
        jobs::Job,
        studio::{Library, Studio},
        transfers::{TransferView, Transfers},
        workspace::Workspace,
    },
    domain::{entity::Kind, error::{Error, Result}, peer::Device},
    infrastructure::{
        media_server::MediaServer,
        sync_engine::{SyncEngine, SyncStatus},
    },
};

type Engine<'a> = State<'a, Arc<SyncEngine>>;
type Atelier<'a> = State<'a, Arc<Studio>>;
type Courier<'a> = State<'a, Arc<Transfers>>;

#[tauri::command(async)]
pub fn list_records(workspace: State<Arc<Workspace>>, kind: Kind) -> Result<Vec<Value>> {
    workspace.list(kind)
}

#[tauri::command(async)]
pub fn save_record(
    workspace: State<Arc<Workspace>>,
    engine: Engine,
    kind: Kind,
    id: Option<String>,
    patch: Map<String, Value>,
) -> Result<Value> {
    let saved = workspace.save(kind, id, patch)?;
    if kind == Kind::Routine {
        workspace.run_routines(chrono::Local::now().date_naive())?;
    }
    engine.request_sync();
    Ok(saved)
}

#[tauri::command(async)]
pub fn remove_record(workspace: State<Arc<Workspace>>, engine: Engine, kind: Kind, id: String) -> Result<()> {
    workspace.remove(kind, &id)?;
    engine.request_sync();
    Ok(())
}

#[tauri::command(async)]
pub fn restore_record(workspace: State<Arc<Workspace>>, engine: Engine, kind: Kind, id: String) -> Result<()> {
    workspace.restore(kind, &id)?;
    engine.request_sync();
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
pub fn open_pairing(engine: Engine) -> String {
    engine.open_pairing()
}

#[tauri::command(async)]
pub fn close_pairing(engine: Engine) {
    engine.close_pairing();
}

#[tauri::command(async)]
pub fn pair_device(engine: Engine, target: String, code: String) -> Result<Device> {
    engine.pair(target.trim(), code.trim())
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
pub fn import_files(studio: Atelier, content_id: String, paths: Vec<PathBuf>) -> Vec<String> {
    let name_of = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    paths
        .iter()
        .filter_map(|p| studio.import(Some(&content_id), p, &name_of(p)).err().map(|e| format!("{} : {e}", name_of(p))))
        .collect()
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
pub fn render(studio: Atelier, content_id: String, draft: bool) -> Result<()> {
    studio.render(&content_id, draft)
}

#[tauri::command(async)]
pub fn cancel_render(studio: Atelier, content_id: String) {
    studio.cancel_render(&content_id);
}

#[tauri::command(async)]
pub fn open_folder(studio: Atelier, content_id: String, with_files: bool) -> Result<()> {
    let folder =
        if with_files { studio.copy_to_folder(&content_id)? } else { studio.folder(&content_id)? };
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

#[tauri::command(async)]
pub fn runs_in_background(background: State<Background>) -> bool {
    background.enabled()
}

#[tauri::command(async)]
pub fn set_background(app: AppHandle, background: State<Background>, enabled: bool) -> Result<()> {
    background.set(&app, enabled)
}
