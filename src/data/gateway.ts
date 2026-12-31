/** Seul fichier qui parle à Rust. Le reste de l'interface passe par `hooks`. */
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { getVersion } from "@tauri-apps/api/app";
import { invoke, listen } from "./transport";
import type { Applied, Aspect, Asset, CaptureState, Device, Dictation, EntityMap, Export, FilmingState, FoundPage, Framing, Grade, Job, Kind, Library, Loudness, Medium, Patch, Phone, PhoneInvitation, Recipe, ScreenChoice, Settings, SoundEffect, Span, SpeechStatus, SyncStatus, Template, Transfer, Treatment, VoiceLevel } from "../domain/types";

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
  /** Renvoie les fichiers refusés, avec la raison. `null` : dans la bibliothèque commune. */
  importFiles: (contentId: string | null, paths: string[]) => invoke<string[]>("import_files", { contentId, paths }),
  soundEffects: () => invoke<SoundEffect[]>("sound_effects"),
  takeEffect: (contentId: string | null, id: string) => invoke<Asset>("use_effect", { contentId, id }),
  copyAsset: (contentId: string | null, assetId: string) => invoke<Asset>("copy_asset", { contentId, assetId }),
  searchOnline: (query: { medium: Medium; text: string; page: number; credited: boolean }) => invoke<FoundPage>("search_online", { query }),
  takeOnline: (contentId: string | null, id: string) => invoke<Asset>("take_online", { contentId, id }),
  registerOnline: (email: string) => invoke<void>("register_online", { email }),
  splitScript: (contentId: string) => invoke<number>("split_script", { contentId }),
  fitToVoice: (contentId: string) => invoke<void>("fit_to_voice", { contentId }),
  voiceSpans: (contentId: string) => invoke<Span[]>("voice_spans", { contentId }),
  /** Fabrique la voix traitée si besoin, et renvoie son nom auprès du lecteur. */
  treatVoice: (hash: string, treatment: Treatment) => invoke<string>("treat_voice", { hash, treatment }),
  /** Renvoie la durée gagnée. */
  cutSilences: (cueId: string) => invoke<number>("cut_silences", { cueId }),
  composeMusic: (contentId: string, recipe: Recipe) => invoke<Asset>("compose_music", { contentId, recipe }),

  microphones: () => invoke<Device[]>("list_microphones"),
  openMicrophone: (contentId: string, input: string, dictation: boolean) =>
    invoke<void>("open_microphone", { contentId, input, dictation }),
  closeMicrophone: () => invoke<void>("close_microphone"),
  recordVoice: () => invoke<void>("record_voice"),
  pauseVoice: () => invoke<void>("pause_voice"),
  finishVoice: () => invoke<Asset | null>("finish_voice"),
  discardVoice: () => invoke<void>("discard_voice"),
  onVoiceLevel: (run: (level: VoiceLevel) => void) => listen<VoiceLevel>("voice-level", (e) => run(e.payload)),

  openFilming: (contentId: string, sceneId: string) => invoke<void>("open_filming", { contentId, sceneId }),
  closeFilming: () => invoke<void>("close_filming"),
  aimFilming: (sceneId: string) => invoke<void>("aim_filming", { sceneId }),
  filmingState: () => invoke<FilmingState | null>("filming_state"),
  filmingPicture: () => invoke<ArrayBuffer>("filming_picture"),
  filmingShutter: () => invoke<void>("filming_shutter"),
  filmingCamera: () => invoke<void>("filming_camera"),
  freeCable: () => invoke<void>("filming_free_cable"),
  forgetPhone: () => invoke<void>("filming_forget_phone"),
  filmingTap: (x: number, y: number, landscape: boolean) => invoke<void>("filming_tap", { x, y, landscape }),
  onFilmingChanged: (run: (state: FilmingState) => void) => listen<FilmingState>("filming-changed", (e) => run(e.payload)),

  screenChoice: () => invoke<ScreenChoice>("screen_choice"),
  screenState: () => invoke<CaptureState>("screen_state"),
  startScreen: (contentId: string, sceneId: string | null, source: string, sound: string | null, hide: boolean) =>
    invoke<void>("start_screen", { contentId, sceneId, source, sound, hide }),
  finishScreen: () => invoke<void>("finish_screen"),
  discardScreen: () => invoke<void>("discard_screen"),
  onScreenChanged: (run: (state: CaptureState) => void) => listen<CaptureState>("screen-changed", (e) => run(e.payload)),

  chooseTables: () => open({ multiple: true, title: "Importer des tables de couleurs", filters: [{ name: "Table de couleurs", extensions: ["cube"] }] }),
  importTables: (paths: string[]) => invoke<string[]>("import_tables", { paths }),
  /** Points de la table en RGBA. Vide si le réglage ne change rien. */
  colorTable: (grade: Grade) => invoke<ArrayBuffer>("color_table", { grade }),
  loudness: (contentId: string) => invoke<Loudness>("measure_loudness", { contentId }),

  speech: () => invoke<SpeechStatus>("speech_status"),
  installSpeech: () => invoke<void>("install_speech"),
  cancelInstallSpeech: () => invoke<void>("cancel_install_speech"),
  chooseVoice: () =>
    open({ title: "Choisir un vocal ou une vidéo", filters: [{ name: "Son ou vidéo", extensions: ["opus", "ogg", "m4a", "mp3", "wav", "aac", "flac", "mp4", "mov", "webm", "mkv", "m4v"] }] }),
  importVoice: (contentId: string, path: string) => invoke<Asset>("import_voice", { contentId, path }),
  /** Ajoute ce qui est dit à la fin du script. */
  dictate: (contentId: string, assetId: string, language: string | null) => invoke<Dictation>("dictate", { contentId, assetId, language }),
  /** Écoute chaque mot, hésitations comprises. */
  readWords: (contentId: string, assetId: string, language: string | null) => invoke<number>("read_words", { contentId, assetId, language }),
  /** `kept` : plans repris avec leur image. */
  saveTemplate: (contentId: string, title: string, kept: string[]) => invoke<Template>("save_template", { contentId, title, kept }),
  applyTemplate: (contentId: string, templateId: string, withScript: boolean) => invoke<Applied>("apply_template", { contentId, templateId, withScript }),
  /** Points de cadrage proposés : là où l’écran change, ou sur le visage. Rien n’est enregistré. */
  follow: (sceneId: string, subject: "action" | "face") => invoke<Framing[]>("follow", { sceneId, subject }),
  caption: (contentId: string, assetId: string, language: string | null) => invoke<number>("caption", { contentId, assetId, language }),
  cancelTranscription: () => invoke<void>("cancel_transcription"),
  onSpeechChanged: (run: () => void) => listen("speech-changed", run),

  /** Images et vidéos des modèles de transition. */
  chooseTransitions: () =>
    open({ multiple: true, title: "Importer des modèles de transition", filters: [{ name: "Vidéo ou image", extensions: ["mp4", "mov", "webm", "mkv", "m4v", "png", "jpg", "jpeg", "webp"] }] }),
  importTransitions: (paths: string[]) => invoke<string[]>("import_transitions", { paths }),
  transitionStrip: (assetId: string, aspect: Aspect) => invoke<string>("transition_strip", { assetId, aspect }),

  /** Images d’un GIF, rangées en grille. */
  animationFrames: (assetId: string) => invoke<string>("animation_frames", { assetId }),

  export: (contentId: string, options: Export) => invoke<void>("export", { contentId, export: options }),
  showExport: (contentId: string) => invoke<void>("show_export", { contentId }),
  chooseCopy: (name: string) => save({ title: "Enregistrer sous", defaultPath: name }),
  saveCopy: (assetId: string, path: string) => invoke<void>("save_copy", { assetId, path }),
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

  phones: () => invoke<Phone[]>("list_phones"),
  invitePhone: (anywhere: boolean) => invoke<PhoneInvitation>("invite_phone", { anywhere }),
  closePhoneInvitation: () => invoke<void>("close_phone_invitation"),
  dropPhone: (id: string) => invoke<void>("forget_phone", { id }),
  onPhonesChanged: (run: () => void) => listen("phones-changed", run),

  onRecordsChanged: (run: () => void) => listen("records-changed", run),
  /** Fichiers glissés depuis le système. Sous Windows, ils passent par la page. */
  onFileDrag: (run: (event: DragDropEvent) => void) => getCurrentWebview().onDragDropEvent((e) => run(e.payload)),
  onMediaChanged: (run: () => void) => listen("media-changed", run),
  onJobsChanged: (run: () => void) => listen("jobs-changed", run),
  onTransfersChanged: (run: () => void) => listen("transfers-changed", run),
  onMessage: (run: (text: string) => void) => listen<string>("message", (e) => run(e.payload)),
  onSyncChanged: (run: () => void) => listen("sync-changed", run),
};
