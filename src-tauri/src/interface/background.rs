//! Vie de l'application sans fenêtre : icône près de l'horloge, démarrage avec
//! la session, et une seule Régie à la fois.
use std::{fs, path::Path, sync::Arc, thread, time::Duration};

use tauri::{
    AppHandle, Emitter, Manager, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

use crate::{
    application::{
        capture::{Captures, Step},
        preferences::Preferences,
    },
    domain::error::{Error, Result},
};

/// Passé par le démarrage automatique : aucune fenêtre ne s'ouvre.
pub const QUIET: &str = "--discret";
const WINDOW: &str = "main";

/// Arrête l'enregistrement de l'écran, fenêtre fermée ou cachée.
pub struct StopItem(MenuItem<tauri::Wry>);

pub fn show_capture(app: &AppHandle, step: &Step) {
    if let Some(item) = app.try_state::<StopItem>() {
        let _ = item.0.set_enabled(*step == Step::Recording);
    }
}

/// La fenêtre se cache avant la première image, puis revient.
pub fn hide_window(app: &AppHandle, hidden: bool) {
    if !hidden {
        show_window(app);
    } else if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.minimize();
        // Le temps que l'animation du bureau se termine.
        thread::sleep(Duration::from_millis(500));
    }
}

/// Actif dès la première ouverture. Ensuite, seul le réglage décide : un
/// démarrage désactivé dans le système n'est pas rétabli dans son dos.
/// `former` est le réglage de la version 0.4.0, repris une fois.
pub fn first_start(app: &AppHandle, preferences: &Preferences, former: &Path) {
    // Une version de développement ne doit pas s'inscrire au démarrage.
    if preferences.exists() || cfg!(debug_assertions) {
        return;
    }
    let mut settings = preferences.get();
    match fs::read_to_string(former) {
        Ok(text) => settings.background = text.trim() != "non",
        Err(_) => settings.background = start_with_session(app, true).is_ok(),
    }
    if preferences.save(settings).is_ok() {
        let _ = fs::remove_file(former);
    }
}

pub fn start_with_session(app: &AppHandle, enabled: bool) -> Result<()> {
    let launch = app.autolaunch();
    let done = if enabled {
        launch.enable()
    } else if launch.is_enabled().unwrap_or(false) {
        launch.disable()
    } else {
        Ok(())
    };
    done.map_err(|e| Error::File(e.to_string()))
}

/// Ouvre la fenêtre, ou ramène devant celle qui existe. Sous Windows, créer
/// une fenêtre depuis un gestionnaire d'événement bloquerait l'application.
pub fn show_window(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        if let Some(window) = app.get_webview_window(WINDOW) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        } else if let Some(config) = app.config().app.windows.first() {
            let _ = WebviewWindowBuilder::from_config(&app, config).and_then(|builder| builder.build());
        }
    });
}

/// Sans icône possible sur ce bureau, relancer Régie rouvre la fenêtre.
pub fn add_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir Régie", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Arrêter l’enregistrement de l’écran", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("regie")
        .tooltip("Régie")
        .menu(&Menu::with_items(app, &[&open, &stop, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "stop" => app.state::<Arc<Captures>>().finish(),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(StopItem(stop));
    Ok(())
}

/// Message dans la fenêtre, ou notification du système si elle est fermée.
pub fn tell(app: &AppHandle, text: String) {
    if app.get_webview_window(WINDOW).is_some() {
        let _ = app.emit("message", text);
    } else if app.state::<Arc<Preferences>>().get().notifications {
        let _ = app.notification().builder().title("Régie").body(text).show();
    }
}
