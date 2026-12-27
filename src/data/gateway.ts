/** Seul fichier qui parle à Rust. Le reste de l'interface passe par `hooks`. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { getVersion } from "@tauri-apps/api/app";
import type { Asset, Device, EntityMap, Job, Kind, Library, Patch, Recipe, Settings, Span, SyncStatus, Transfer, Treatment, VoiceLevel } from "../domain/types";

export const gateway = {
  list: <K extends Kind>(kind: K) => invoke<EntityMap[K][]>("list_records", { kind }),
  save: <K extends Kind>(kind: K, id: string | null, patch: Patch<K>) =>
    invoke<EntityMap[K]>("save_record", { kind, id, patch }),
  remove: (kind: Kind, id: string) => invoke<void>("remove_record", { kind, id }),
  restore: (kind: Kind, id: string) => invoke<void>("restore_record", { kind, id }),

  mediaUrl: () => invoke<string>("media_url"),
  library: () => invoke<Library>("library"),
  waveform: (hash: string) => invoke<number[]>("waveform", { hash }),
  jobs: () => invoke<Job[]>("list_jobs"),
  chooseFiles: () => open({ multiple: true, title: "Importer des fichiers" }),
  /** Renvoie les fichiers refusés, avec la raison. */
  importFiles: (contentId: string, paths: string[]) => invoke<string[]>("import_files", { contentId, paths }),
  splitScript: (contentId: string) => invoke<number>("split_script", { contentId }),
  fitToVoice: (contentId: string) => invoke<void>("fit_to_voice", { contentId }),
  voiceSpans: (contentId: string) => invoke<Span[]>("voice_spans", { contentId }),
  /** Fabrique la voix traitée si besoin, et renvoie son nom auprès du lecteur. */
  treatVoice: (hash: string, treatment: Treatment) => invoke<string>("treat_voice", { hash, treatment }),
  /** Renvoie la durée gagnée. */
  cutSilences: (cueId: string) => invoke<number>("cut_silences", { cueId }),
  composeMusic: (contentId: string, recipe: Recipe) => invoke<Asset>("compose_music", { contentId, recipe }),

  microphones: () => invoke<Device[]>("list_microphones"),
  openMicrophone: (contentId: string, input: string) => invoke<void>("open_microphone", { contentId, input }),
  closeMicrophone: () => invoke<void>("close_microphone"),
  recordVoice: () => invoke<void>("record_voice"),
  pauseVoice: () => invoke<void>("pause_voice"),
  finishVoice: () => invoke<Asset | null>("finish_voice"),
  discardVoice: () => invoke<void>("discard_voice"),
  onVoiceLevel: (run: (level: VoiceLevel) => void) => listen<VoiceLevel>("voice-level", (e) => run(e.payload)),

  render: (contentId: string, draft: boolean) => invoke<void>("render", { contentId, draft }),
  cancelRender: (contentId: string) => invoke<void>("cancel_render", { contentId }),
  openFolder: (contentId: string, withFiles: boolean) => invoke<void>("open_folder", { contentId, withFiles }),

  transfers: () => invoke<Transfer[]>("list_transfers"),
  chooseToSend: (folder: boolean) =>
    open({ multiple: true, directory: folder, title: folder ? "Envoyer des dossiers" : "Envoyer des fichiers" }),
  sendFiles: (peerId: string, paths: string[]) => invoke<void>("send_files", { peerId, paths }),
  cancelTransfer: (id: string) => invoke<void>("cancel_transfer", { id }),
  retryTransfer: (id: string) => invoke<void>("retry_transfer", { id }),
  clearTransfers: () => invoke<void>("clear_transfers"),
  showTransfer: (id: string) => invoke<void>("show_transfer", { id }),
  openInbox: () => invoke<void>("open_inbox"),

  settings: () => invoke<Settings>("settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  chooseFolder: () => open({ directory: true, title: "Choisir un dossier" }),
  fonts: () => invoke<string[]>("list_fonts"),
  version: () => getVersion(),
  setZoom: (zoom: number) => getCurrentWebview().setZoom(zoom),

  syncStatus: () => invoke<SyncStatus>("sync_status"),
  syncNow: () => invoke<void>("sync_now"),
  openPairing: (shares: boolean) => invoke<string>("open_pairing", { shares }),
  closePairing: () => invoke<void>("close_pairing"),
  pair: (target: string, code: string, shares: boolean) => invoke<Device>("pair_device", { target, code, shares }),
  setPeerShares: (id: string, shares: boolean) => invoke<void>("set_peer_shares", { id, shares }),
  forget: (id: string) => invoke<void>("forget_device", { id }),
  rename: (name: string) => invoke<void>("rename_device", { name }),

  onRecordsChanged: (run: () => void) => listen("records-changed", run),
  /** Fichiers glissés depuis le système. Sous Windows, ils passent par la page. */
  onFileDrag: (run: (event: DragDropEvent) => void) => getCurrentWebview().onDragDropEvent((e) => run(e.payload)),
  onMediaChanged: (run: () => void) => listen("media-changed", run),
  onJobsChanged: (run: () => void) => listen("jobs-changed", run),
  onTransfersChanged: (run: () => void) => listen("transfers-changed", run),
  onMessage: (run: (text: string) => void) => listen<string>("message", (e) => run(e.payload)),
  onSyncChanged: (run: () => void) => listen("sync-changed", run),
};
