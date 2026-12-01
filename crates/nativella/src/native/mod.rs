//! The native methods PHP calls through `nativella_call()`: `<domain>.<method>`,
//! with a JSON payload whose keys are camelCase.
//!
//! Method names and payloads: keep in sync with the API classes of
//! packages/nativella/src/ (`Nativella\Window` for `window.*`, and so on).

pub(crate) mod app;
#[cfg(all(mobile, feature = "barcode-scanner"))]
pub(crate) mod barcode_scanner;
#[cfg(all(mobile, feature = "biometrics"))]
pub(crate) mod biometrics;
#[cfg(desktop)]
pub(crate) mod child_process;
pub(crate) mod clipboard;
pub(crate) mod dialog;
#[cfg(all(mobile, feature = "geolocation"))]
pub(crate) mod geolocation;
#[cfg(desktop)]
pub(crate) mod global_shortcut;
#[cfg(all(mobile, feature = "haptics"))]
pub(crate) mod haptics;
#[cfg(desktop)]
pub(crate) mod menu;
#[cfg(all(mobile, feature = "nfc"))]
pub(crate) mod nfc;
pub(crate) mod notification;
pub(crate) mod page;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod pdf;
#[cfg(desktop)]
pub(crate) mod power;
pub(crate) mod screen;
#[cfg(desktop)]
pub(crate) mod secrets;
pub(crate) mod settings;
#[cfg(all(mobile, feature = "share"))]
pub(crate) mod share;
pub(crate) mod shell;
pub(crate) mod system;
pub(crate) mod timer;
#[cfg(desktop)]
pub(crate) mod tray;
#[cfg(desktop)]
pub(crate) mod updater;
pub(crate) mod window;

#[cfg(desktop)]
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use nativella_runtime::NativeCall;
pub(crate) use nativella_runtime::{ErrorKind, NativeError};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
#[cfg(desktop)]
use tauri::Wry;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::MAIN_WINDOW;
use crate::project::Updates;

/// What the native methods remember between calls.
pub(crate) struct State {
    #[cfg(desktop)]
    pub(crate) child_processes: child_process::ChildProcesses,
    data_dir: PathBuf,
    default_window: Map<String, Value>,
    /// Where the releases of the application are: `updater.*`.
    #[cfg(desktop)]
    updates: Option<Updates>,
    /// What `updater.install` did since the start.
    #[cfg(desktop)]
    pub(crate) updater: std::sync::Arc<updater::Progress>,
    pub(crate) settings: settings::Store,
    pub(crate) timers: timer::Timers,
    /// What the clicks of the menus need, menu by menu.
    #[cfg(desktop)]
    pub(crate) menus: menu::Menus,
    /// Shortcut id → the accelerator PHP registered it with.
    #[cfg(desktop)]
    pub(crate) shortcuts: Mutex<HashMap<u32, String>>,
    #[cfg(desktop)]
    pub(crate) tray: Mutex<Option<tauri::tray::TrayIcon<Wry>>>,
    #[cfg(desktop)]
    pub(crate) tray_window: Mutex<Option<tray::TrayWindow>>,
    /// The labels of the windows a dialog is modal to, one per dialog shown:
    /// see `dialog::ModalDialog`.
    pub(crate) modal_dialogs: Mutex<Vec<String>>,
    /// What keeps the computer awake, until dropped.
    #[cfg(desktop)]
    pub(crate) awake: Mutex<Option<keepawake::KeepAwake>>,
    /// The menu of the tray icon, whose items `menu.update` finds: the icon
    /// does not give it back.
    #[cfg(desktop)]
    pub(crate) tray_menu: Mutex<Option<tauri::menu::Menu<Wry>>>,
}

impl State {
    #[cfg_attr(
        mobile,
        expect(
            unused_variables,
            reason = "Phones start no process, and update through their store."
        )
    )]
    pub(crate) fn new(
        project_dir: PathBuf,
        data_dir: PathBuf,
        variables: Vec<(&'static str, String)>,
        default_window: Map<String, Value>,
        updates: Option<Updates>,
    ) -> Self {
        Self {
            #[cfg(desktop)]
            child_processes: child_process::ChildProcesses::new(project_dir, variables),
            settings: settings::Store::new(data_dir.join("settings.json")),
            timers: timer::Timers::default(),
            data_dir,
            default_window,
            #[cfg(desktop)]
            updates,
            #[cfg(desktop)]
            updater: std::sync::Arc::default(),
            #[cfg(desktop)]
            menus: menu::Menus::default(),
            #[cfg(desktop)]
            shortcuts: Mutex::default(),
            #[cfg(desktop)]
            tray: Mutex::default(),
            #[cfg(desktop)]
            tray_window: Mutex::default(),
            modal_dialogs: Mutex::default(),
            #[cfg(desktop)]
            awake: Mutex::default(),
            #[cfg(desktop)]
            tray_menu: Mutex::default(),
        }
    }

    pub(crate) fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    pub(crate) fn default_window(&self) -> &Map<String, Value> {
        &self.default_window
    }

    #[cfg(desktop)]
    pub(crate) fn updates(&self) -> Option<&Updates> {
        self.updates.as_ref()
    }

    pub(crate) fn has_tray(&self) -> bool {
        #[cfg(desktop)]
        return lock(&self.tray).is_some();

        #[cfg(mobile)]
        return false;
    }
}

/// One native call, as the domain modules see it.
pub(crate) struct Call<'a> {
    pub(crate) app: &'a AppHandle,
    pub(crate) method: &'a str,
    pub(crate) payload: Value,
    /// The window of the request that made the call.
    pub(crate) window: Option<&'a str>,
}

impl Call<'_> {
    /// The payload as `T`, or an error naming the method.
    pub(crate) fn payload<T: DeserializeOwned>(&self) -> Result<T, NativeError> {
        serde_json::from_value(self.payload.clone()).map_err(|error| {
            invalid_payload(format!(
                "The payload of \"{}\" is invalid: {error}.",
                self.method
            ))
        })
    }

    /// The window the payload names, or the one that made the call, or the
    /// focused one, or the main one.
    pub(crate) fn target_window(&self, label: Option<&str>) -> Result<WebviewWindow, NativeError> {
        let windows = self.app.webview_windows();

        let window = match label.or(self.window) {
            Some(label) => windows.get(label).cloned(),
            None => windows
                .values()
                .find(|window| window.is_focused().unwrap_or(false))
                .or_else(|| windows.get(MAIN_WINDOW))
                .or_else(|| windows.values().next())
                .cloned(),
        };

        window.ok_or_else(|| {
            not_found(match label.or(self.window) {
                Some(label) => format!("There is no \"{label}\" window."),
                None => "There is no window.".to_owned(),
            })
        })
    }

    pub(crate) fn state(&self) -> tauri::State<'_, State> {
        self.app.state::<State>()
    }
}

/// Runs on the PHP thread: blocking here (a modal dialog) is fine, the main
/// thread keeps the UI alive.
pub(crate) fn call(app: &AppHandle, call: NativeCall<'_>) -> Result<Value, NativeError> {
    let Some((domain, method)) = call.method.split_once('.') else {
        return Err(unknown(call.method));
    };
    let full_method = call.method;
    let call = Call {
        app,
        method: full_method,
        payload: call.payload,
        window: call.window,
    };

    let result = match domain {
        "app" => app::call(&call, method),
        #[cfg(all(mobile, feature = "barcode-scanner"))]
        "barcodeScanner" if barcode_scanner::registered(app) => {
            barcode_scanner::call(&call, method)
        }
        #[cfg(desktop)]
        "childProcess" => child_process::call(&call, method),
        #[cfg(all(mobile, feature = "biometrics"))]
        "biometrics" if biometrics::registered(app) => biometrics::call(&call, method),
        "clipboard" => clipboard::call(&call, method),
        "dialog" => dialog::call(&call, method),
        #[cfg(all(mobile, feature = "geolocation"))]
        "geolocation" if geolocation::registered(app) => geolocation::call(&call, method),
        #[cfg(desktop)]
        "globalShortcut" => global_shortcut::call(&call, method),
        #[cfg(all(mobile, feature = "haptics"))]
        "haptics" if haptics::registered(app) => haptics::call(&call, method),
        #[cfg(desktop)]
        "menu" => menu::call(&call, method),
        #[cfg(all(mobile, feature = "nfc"))]
        "nfc" if nfc::registered(app) => nfc::call(&call, method),
        "notification" => notification::call(&call, method),
        "page" => page::call(&call, method),
        #[cfg(desktop)]
        "power" => power::call(&call, method),
        "screen" => screen::call(&call, method),
        #[cfg(desktop)]
        "secrets" => secrets::call(&call, method),
        "settings" => settings::call(&call, method),
        #[cfg(all(mobile, feature = "share"))]
        "share" => share::call(&call, method),
        "shell" => shell::call(&call, method),
        "system" => system::call(&call, method),
        "timer" => timer::call(&call, method),
        #[cfg(desktop)]
        "tray" => tray::call(&call, method),
        #[cfg(desktop)]
        "updater" => updater::call(&call, method),
        "window" => window::call(&call, method),
        #[cfg(mobile)]
        "childProcess" | "globalShortcut" | "menu" | "power" | "secrets" | "tray" | "updater" => {
            Some(Err(unavailable(format!(
                "\"{full_method}\" is not available on mobile: check Nativella\\Runtime::isMobile() first."
            ))))
        }
        // A phone API this build lacks is not available, which is an answer.
        // Keep in sync with the isAvailable() of packages/nativella/src/.
        _ if matches!(full_method, "biometrics.isAvailable" | "nfc.isAvailable") => {
            Some(Ok(serde_json::json!({ "available": false })))
        }
        // The APIs of phones this build lacks. A guard, not a pattern: the
        // arms above take the ones it has.
        _ if PHONE_DOMAINS.contains(&domain) => Some(Err(unavailable(if cfg!(mobile) {
            format!(
                "\"{full_method}\" needs \"{domain}\" in the permissions of the application: see extra.nativella in its composer.json."
            )
        } else {
            format!(
                "\"{full_method}\" is only available on phones: check Nativella\\Runtime::isMobile() first."
            )
        }))),
        _ => None,
    };

    result.unwrap_or_else(|| Err(unknown(full_method)))
}

/// Keep in sync with the features of Cargo.toml and the permissions of
/// project.rs.
const PHONE_DOMAINS: &[&str] = &[
    "barcodeScanner",
    "biometrics",
    "geolocation",
    "haptics",
    "nfc",
    "share",
];

/// A method this version of Nativella does not have.
pub(crate) fn unknown(method: &str) -> NativeError {
    unavailable(format!("Unknown native method \"{method}\"."))
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic while holding one of these locks leaves consistent data behind:
    // each one only guards a plain map or option.
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A Tauri or plugin error, as the plain failure PHP throws.
pub(crate) fn failed(error: impl std::fmt::Display) -> NativeError {
    NativeError::new(ErrorKind::Failed, error.to_string())
}

pub(crate) fn invalid_payload(message: impl Into<String>) -> NativeError {
    NativeError::new(ErrorKind::InvalidPayload, message)
}

pub(crate) fn not_found(message: impl Into<String>) -> NativeError {
    NativeError::new(ErrorKind::NotFound, message)
}

// Only printing to PDF, on Linux and macOS, and the phone APIs wait with a
// limit
#[cfg(any(target_os = "linux", target_os = "macos", mobile, test))]
pub(crate) fn timeout(message: impl Into<String>) -> NativeError {
    NativeError::new(ErrorKind::Timeout, message)
}

pub(crate) fn unavailable(message: impl Into<String>) -> NativeError {
    NativeError::new(ErrorKind::Unavailable, message)
}

/// Runs `work` on a thread named `name`, for at most `limit`: a plugin that
/// never answers (iOS without the reason for a permission in Info.plist, a
/// question of the system the user leaves open) must not hold PHP.
#[cfg(any(mobile, test))]
pub(crate) fn in_thread<T: Send + 'static>(
    name: &str,
    limit: std::time::Duration,
    what: &str,
    work: impl FnOnce() -> Result<T, NativeError> + Send + 'static,
) -> Result<T, NativeError> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            // The receiver is gone if it took too long.
            let _ = sender.send(work());
        })
        .map_err(|error| format!("The {name} thread cannot start: {error}."))?;

    receiver
        .recv_timeout(limit)
        .map_err(|_| timeout(format!("{what} within {} seconds.", limit.as_secs_f64())))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_helper_says_its_kind() {
        assert_eq!(failed("The disk is full.").kind, ErrorKind::Failed);
        assert_eq!(invalid_payload("").kind, ErrorKind::InvalidPayload);
        assert_eq!(not_found("").kind, ErrorKind::NotFound);
        assert_eq!(timeout("").kind, ErrorKind::Timeout);
        assert_eq!(unavailable("").kind, ErrorKind::Unavailable);
    }

    #[test]
    fn in_thread_gives_back_what_the_work_returns() {
        let limit = std::time::Duration::from_secs(5);

        assert_eq!(in_thread("test", limit, "", || Ok(42)), Ok(42));
        assert_eq!(
            in_thread::<()>("test", limit, "", || Err(failed("No camera."))),
            Err(failed("No camera."))
        );
    }

    #[test]
    fn in_thread_stops_waiting_at_the_limit() {
        let outcome = in_thread(
            "test",
            std::time::Duration::from_millis(50),
            "The plugin did not answer",
            || {
                std::thread::sleep(std::time::Duration::from_secs(1));
                Ok(())
            },
        );

        assert_eq!(
            outcome,
            Err(timeout("The plugin did not answer within 0.05 seconds."))
        );
    }

    #[test]
    fn a_method_nativella_does_not_have_is_unavailable() {
        assert_eq!(
            unknown("window.teleport"),
            unavailable("Unknown native method \"window.teleport\".")
        );
    }
}
