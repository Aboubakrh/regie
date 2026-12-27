//! Vie de l'application sans fenêtre : icône près de l'horloge, démarrage avec
//! la session, et une seule Régie à la fois.
use std::{fs, path::PathBuf, thread};

use tauri::{
    AppHandle, Emitter, Manager, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

use crate::domain::error::{Error, Result};

/// Passé par le démarrage automatique : aucune fenêtre ne s'ouvre.
pub const QUIET: &str = "--discret";
const WINDOW: &str = "main";

/// Choix de l'utilisateur, propre à ce PC.
pub struct Background {
    choice: PathBuf,
}

impl Background {
    /// Actif dès la première ouverture. Ensuite, seul le réglage décide : un
    /// démarrage désactivé dans le système n'est pas rétabli dans son dos.
    pub fn start(app: &AppHandle, choice: PathBuf) -> Self {
        let background = Self { choice };
        // Une version de développement ne doit pas s'inscrire au démarrage.
        if !background.choice.exists() && !cfg!(debug_assertions) {
            let _ = background.set(app, true);
        }
        background
    }

    pub fn enabled(&self) -> bool {
        fs::read_to_string(&self.choice).map_or(true, |text| text.trim() != "non")
    }

    pub fn set(&self, app: &AppHandle, enabled: bool) -> Result<()> {
        let launch = app.autolaunch();
        if enabled {
            launch.enable().map_err(|e| Error::File(e.to_string()))?;
        } else if launch.is_enabled().unwrap_or(false) {
            launch.disable().map_err(|e| Error::File(e.to_string()))?;
        }
        fs::write(&self.choice, if enabled { "oui" } else { "non" }).map_err(|e| Error::File(e.to_string()))
    }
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
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("regie")
        .tooltip("Régie")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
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
    Ok(())
}

/// Message dans la fenêtre, ou notification du système si elle est fermée.
pub fn tell(app: &AppHandle, text: String) {
    if app.get_webview_window(WINDOW).is_some() {
        let _ = app.emit("message", text);
    } else {
        let _ = app.notification().builder().title("Régie").body(text).show();
    }
}
