pub mod application;
pub mod domain;
pub mod infrastructure;
mod interface;

use std::{path::PathBuf, sync::Arc, thread, time::Duration};

use application::{
    capture::Captures,
    filming::Filming,
    jobs::Jobs,
    news::{self, News},
    online::Finder,
    phones::Phones,
    ports::{MediaTools, MediaVault, Store},
    preferences::Preferences,
    recording::Recordings,
    remote::Remote,
    speech::Speech,
    studio::{Notice, Studio},
    transfers::{self, Transfers},
    workspace::Workspace,
};
use domain::error::Error;
use infrastructure::{
    android::Android,
    ffmpeg::Ffmpeg,
    inbox::Inbox,
    media_server::{Files, MediaServer},
    microphone::FfmpegMicrophone,
    model::{self, WhisperModel},
    phone_server::{self, PhoneServer},
    screen::{Monitor, SystemScreen},
    sqlite::SqliteStore,
    sync_engine::{Event, SyncEngine},
    vault::FileVault,
    web::Web,
    whisper::Whisper,
};
use interface::{background, commands};
use tauri::{AppHandle, Emitter, Listener, Manager, RunEvent, WindowEvent};

const ROUTINE_PERIOD: Duration = Duration::from_secs(15 * 60);

/// Le décodeur NVIDIA de WebKit perd de la mémoire à chaque image et réveille la carte pour rien :
/// les versions légères du montage se lisent sans peine avec le processeur. Leurs images passent alors
/// par la mémoire ordinaire, sinon WebKit donne une image noire aux dessins WebGL.
#[cfg(target_os = "linux")]
fn choose_decoders() {
    const RANKS: &str = "GST_PLUGIN_FEATURE_RANK";
    const SHARED: &str = "WEBKIT_GST_DMABUF_SINK_DISABLED";
    let off = ["h264", "h265", "av1", "vp8", "vp9", "jpeg", "mpeg2video", "mpeg4video", "mpegvideo"]
        .map(|c| format!("nv{c}dec:0"))
        .join(",");
    // Les réglages de l'utilisateur, placés après, restent prioritaires.
    let ranks = std::env::var(RANKS).map_or(off.clone(), |own| format!("{off},{own}"));
    // SAFETY: appelé en premier, avant tout autre fil d'exécution.
    unsafe {
        std::env::set_var(RANKS, ranks);
        if std::env::var_os(SHARED).is_none() {
            std::env::set_var(SHARED, "1");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    choose_decoders();
    let mut builder = tauri::Builder::default();
    // Deux instances de test ont chacune leur dossier de données.
    if std::env::var_os("REGIE_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| background::show_window(app)));
    }
    builder
        .plugin(tauri_plugin_autostart::Builder::new().arg(background::QUIET).build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(stay_in_app())
        .setup(|app| {
            compose(app.handle())?;
            let _ = background::add_tray(app.handle());
            if !std::env::args().any(|a| a == background::QUIET) {
                background::show_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_records,
            commands::save_record,
            commands::remove_record,
            commands::restore_record,
            commands::sync_status,
            commands::sync_now,
            commands::open_pairing,
            commands::close_pairing,
            commands::pair_device,
            commands::forget_device,
            commands::rename_device,
            commands::media_url,
            commands::library,
            commands::waveform,
            commands::list_jobs,
            commands::import_files,
            commands::sound_effects,
            commands::use_effect,
            commands::copy_asset,
            commands::search_online,
            commands::take_online,
            commands::register_online,
            commands::split_script,
            commands::fit_to_voice,
            commands::voice_spans,
            commands::treat_voice,
            commands::cut_silences,
            commands::compose_music,
            commands::list_microphones,
            commands::open_microphone,
            commands::close_microphone,
            commands::record_voice,
            commands::pause_voice,
            commands::finish_voice,
            commands::discard_voice,
            commands::render,
            commands::export,
            commands::show_export,
            commands::save_copy,
            commands::import_transitions,
            commands::transition_strip,
            commands::animation_frames,
            commands::cancel_render,
            commands::open_folder,
            commands::list_transfers,
            commands::send_files,
            commands::cancel_transfer,
            commands::retry_transfer,
            commands::clear_transfers,
            commands::show_transfer,
            commands::open_inbox,
            commands::settings,
            commands::save_settings,
            commands::list_fonts,
            commands::open_filming,
            commands::close_filming,
            commands::aim_filming,
            commands::filming_state,
            commands::filming_picture,
            commands::filming_shutter,
            commands::filming_camera,
            commands::filming_free_cable,
            commands::filming_forget_phone,
            commands::filming_tap,
            commands::screen_choice,
            commands::screen_state,
            commands::start_screen,
            commands::finish_screen,
            commands::discard_screen,
            commands::import_tables,
            commands::color_table,
            commands::measure_loudness,
            commands::speech_status,
            commands::install_speech,
            commands::cancel_install_speech,
            commands::import_voice,
            commands::dictate,
            commands::caption,
            commands::follow,
            commands::save_template,
            commands::apply_template,
            commands::read_words,
            commands::cancel_transcription,
            commands::set_peer_shares,
            commands::list_phones,
            commands::invite_phone,
            commands::close_phone_invitation,
            commands::forget_phone,
        ])
        .build(tauri::generate_context!())
        .expect("impossible de démarrer l'application")
        .run(|app, event| {
            // Le micro ne reste jamais ouvert derrière une fenêtre fermée.
            if let RunEvent::WindowEvent { event: WindowEvent::Destroyed, .. } | RunEvent::Exit = event {
                let _ = app.state::<Arc<Recordings>>().close();
            }
            if let RunEvent::Exit = event {
                app.state::<Arc<Captures>>().close();
            }
            // Sans code, c'est la dernière fenêtre qui se ferme, pas « Quitter ».
            if let RunEvent::ExitRequested { code: None, api, .. } = event
                && app.state::<Arc<Preferences>>().get().background
            {
                api.prevent_exit();
            }
        });
}

/// Un fichier lâché sur la fenêtre peut pousser le moteur web à l'ouvrir à la
/// place de l'interface. Seules les adresses de l'application sont permises.
fn stay_in_app() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("stay-in-app")
        .on_navigation(|_, url| {
            url.scheme() == "tauri" || matches!(url.host_str(), Some("tauri.localhost" | "localhost"))
        })
        .build()
}

/// Seul endroit où les couches sont reliées entre elles.
fn compose(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // REGIE_DATA_DIR permet de lancer deux instances de test sur un même PC.
    let dir = match std::env::var_os("REGIE_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    let preferences = Arc::new(Preferences::open(dir.join("reglages.json"), received_dir(app)?, projects_dir(app)?));
    background::first_start(app, &preferences, &dir.join("arriere-plan"));
    app.manage(preferences.clone());
    let store: Arc<dyn Store> = Arc::new(SqliteStore::open(&dir.join("regie.db"), &computer_name())?);

    // Ce que la fenêtre apprend, les téléphones l'apprennent aussi.
    let news = Arc::new(News::default());
    app.manage(news.clone());
    for topic in [news::RECORDS, news::MEDIA, news::JOBS, news::SPEECH] {
        let news = news.clone();
        app.listen_any(topic, move |_| news.changed(topic));
    }

    let workspace = Arc::new(Workspace::new(store.clone()));
    app.manage(workspace.clone());

    let vault: Arc<dyn MediaVault> = Arc::new(FileVault::open(dir.join("medias"))?);
    let tools: Arc<dyn MediaTools> = Arc::new(Ffmpeg::detect());
    let handle = app.clone();
    let jobs = Arc::new(Jobs::new(move || {
        let _ = handle.emit("jobs-changed", ());
    }));
    let handle = app.clone();
    let studio = Studio::start(
        workspace.clone(),
        store.clone(),
        vault.clone(),
        tools,
        jobs,
        preferences.clone(),
        move |notice| {
            let _ = match notice {
                Notice::Records => {
                    if let Some(engine) = handle.try_state::<Arc<SyncEngine>>() {
                        engine.request_sync();
                    }
                    handle.emit("records-changed", ())
                }
                Notice::Media => handle.emit("media-changed", ()),
                Notice::Message(text) => {
                    handle.state::<Arc<News>>().tell(text.clone());
                    background::tell(&handle, text);
                    Ok(())
                }
            };
        },
    )?;
    app.manage(studio.clone());
    let finder =
        Arc::new(Finder::new(studio.clone(), preferences.clone(), Arc::new(Web::new()), dir.join("recherches"))?);
    app.manage(finder.clone());
    let files = Files { vault: vault.clone(), studio: studio.clone(), finder };
    app.manage(MediaServer::start(files.clone())?);
    let handle = app.clone();
    app.manage(Filming::new(
        Arc::new(Android::new(dir.join("telephone.json"))),
        vault.clone(),
        studio.clone(),
        std::time::Duration::from_secs(1),
        move |state| {
            let _ = handle.emit("filming-changed", state);
        },
    ));
    let handle = app.clone();
    let (screens, window, changed) = (app.clone(), app.clone(), app.clone());
    app.manage(Captures::new(
        Arc::new(SystemScreen::new(move || monitors(&screens))),
        vault.clone(),
        studio.clone(),
        move |hidden| background::hide_window(&window, hidden),
        move |state| {
            background::show_capture(&changed, &state.step);
            let _ = changed.emit("screen-changed", state);
        },
    ));
    app.manage(Recordings::new(Arc::new(FfmpegMicrophone), vault, studio.clone(), move |level| {
        let _ = handle.emit("voice-level", level);
    }));
    let handle = app.clone();
    let speech = Speech::new(
        studio.clone(),
        preferences.clone(),
        Arc::new(Whisper),
        Arc::new(WhisperModel),
        dir.join("modeles").join(model::FILE),
        move |done| {
            let _ = handle.emit("speech-changed", ());
            match done {
                Ok(()) => background::tell(&handle, "La transcription est prête".into()),
                Err(Error::Cancelled) => {}
                Err(e) => background::tell(&handle, e.to_string()),
            }
        },
    );
    app.manage(speech.clone());
    Inbox::start(store.clone(), studio.clone());

    let handle = app.clone();
    let transfers = Transfers::new(store.clone(), preferences.clone(), move |notice| {
        let _ = match notice {
            transfers::Notice::Changed => handle.emit("transfers-changed", ()),
            transfers::Notice::Message(text) => {
                background::tell(&handle, text);
                Ok(())
            }
        };
    });
    app.manage(transfers.clone());

    let handle = app.clone();
    app.manage(SyncEngine::start(store, studio.clone(), transfers, move |event| {
        let _ = handle.emit(
            match event {
                Event::Records => "records-changed",
                Event::Status => "sync-changed",
            },
            (),
        );
    })?);

    let (handle, told, pages) = (app.clone(), app.clone(), app.clone());
    let remote = Remote::new(workspace, studio, preferences, speech, move || {
        handle.state::<Arc<SyncEngine>>().request_sync();
        let _ = handle.emit("records-changed", ());
    });
    let phones = Arc::new(Phones::open(dir.join("telephones.json"), move || {
        let _ = told.emit("phones-changed", ());
    }));
    app.manage(phones.clone());
    let pages = move |path: &str| pages.asset_resolver().get(path.into()).map(|a| (a.bytes, a.mime_type));
    app.manage(PhoneServer::new(phones, remote, news, files, Box::new(pages), phone_server::PORT)?);

    let handle = app.clone();
    thread::spawn(move || {
        loop {
            let today = chrono::Local::now().date_naive();
            if handle.state::<Arc<Workspace>>().run_routines(today).is_ok_and(|n| n > 0) {
                let _ = handle.emit("records-changed", ());
            }
            thread::sleep(ROUTINE_PERIOD);
        }
    });
    Ok(())
}

fn monitors(app: &AppHandle) -> Vec<Monitor> {
    let found = app.available_monitors().unwrap_or_default();
    let monitor = |m: tauri::Monitor| Monitor {
        name: m.name().cloned().unwrap_or_default(),
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
    };
    found.into_iter().map(monitor).collect()
}

/// Dossiers des vidéos, faciles à retrouver dans l'explorateur de fichiers.
fn projects_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("REGIE_PROJECTS_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = app.path().video_dir().or_else(|_| app.path().home_dir())?;
    Ok(base.join("Régie"))
}

/// Fichiers envoyés par l'autre PC, là où l'on cherche d'habitude.
fn received_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("REGIE_RECEIVED_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = app.path().download_dir().or_else(|_| app.path().home_dir())?;
    Ok(base.join("Régie"))
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Mon PC".into())
}
