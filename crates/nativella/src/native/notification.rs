//! `notification.*`: system notifications, on the desktop and on phones.

#[cfg(any(mobile, test))]
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use serde_json::{Value, json};
#[cfg(any(mobile, test))]
use tauri::plugin::PermissionState;
use tauri_plugin_notification::NotificationExt;

#[cfg(any(mobile, test))]
use super::timeout;
use super::{Call, NativeError, failed};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Send {
    title: String,
    body: Option<String>,
    /// Given back by `notification.clicked`, when the user clicks it.
    #[cfg_attr(
        not(any(target_os = "linux", target_os = "macos")),
        allow(dead_code, reason = "Only Linux and macOS report clicks.")
    )]
    reference: Option<String>,
}

pub(crate) fn call(call: &Call<'_>, method: &str) -> Option<Result<Value, NativeError>> {
    Some(match method {
        "send" => call.payload::<Send>().and_then(|payload| {
            #[cfg(target_os = "macos")]
            macos::name_the_sender(call.app);
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if let Some(reference) = payload.reference {
                #[cfg(target_os = "linux")]
                clickable::show(call.app, &payload.title, payload.body.as_deref(), reference)?;
                #[cfg(target_os = "macos")]
                macos::show(call.app, &payload.title, payload.body.as_deref(), reference)?;

                return Ok(json!({}));
            }

            // Phones show nothing until the user allows it, and say nothing
            // either: as on macOS, a notification they refused is not an error.
            #[cfg(mobile)]
            if !mobile::allowed(call.app)? {
                return Ok(json!({}));
            }

            let mut notification = call.app.notification().builder().title(payload.title);
            if let Some(body) = payload.body {
                notification = notification.body(body);
            }
            notification.show().map_err(failed)?;

            Ok(json!({}))
        }),
        _ => return None,
    })
}

/// Whether to ask the user: when they never answered, and on Android after
/// a first refusal (`PromptWithRationale`), which it lets an application ask
/// once more. After that, only the settings of the phone change the answer.
#[cfg(any(mobile, test))]
fn to_ask(state: &PermissionState) -> bool {
    matches!(
        state,
        PermissionState::Prompt | PermissionState::PromptWithRationale
    )
}

/// Asks the user, unless a question is still open: `send()` stops waiting
/// for the answer, the phone does not, and a second question would pile up
/// on the first.
#[cfg(any(mobile, test))]
fn ask_once(
    asking: &AtomicBool,
    ask: impl FnOnce() -> Result<PermissionState, NativeError>,
) -> Result<PermissionState, NativeError> {
    if asking.swap(true, Ordering::AcqRel) {
        return Err(timeout(
            "The user has not answered yet whether the application may send notifications.",
        ));
    }

    let answer = ask();
    asking.store(false, Ordering::Release);

    answer
}

/// Android 13 and iOS ask the user before the first notification, but only
/// when the application asks them to; otherwise they drop every notification,
/// without an error.
#[cfg(mobile)]
mod mobile {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use tauri::AppHandle;
    use tauri::plugin::PermissionState;
    use tauri_plugin_notification::NotificationExt;

    use super::{ask_once, to_ask};
    use crate::native::{NativeError, failed, in_thread};

    /// The user reads the question of the system: longer, but not forever.
    /// Keep in sync with docs/notifications.md.
    const PERMISSION_TIMEOUT: Duration = Duration::from_secs(60);

    /// Not checked again once true: when the user turns notifications off
    /// later in the settings, the phone drops them, as if never allowed.
    static GRANTED: AtomicBool = AtomicBool::new(false);
    static ASKING: AtomicBool = AtomicBool::new(false);

    /// Whether the user allows notifications, asked on the first one.
    pub(super) fn allowed(app: &AppHandle) -> Result<bool, NativeError> {
        if GRANTED.load(Ordering::Relaxed) {
            return Ok(true);
        }

        let app = app.clone();
        let state = in_thread(
            "notification",
            PERMISSION_TIMEOUT,
            "The user did not answer whether the application may send notifications",
            move || {
                let notification = app.notification();
                // Even while a question is open: the user may allow them in
                // the settings meanwhile.
                let state = notification.permission_state().map_err(failed)?;
                if !to_ask(&state) {
                    return Ok(state);
                }

                ask_once(&ASKING, || {
                    notification.request_permission().map_err(failed)
                })
            },
        )?;

        let granted = state == PermissionState::Granted;
        GRANTED.store(granted, Ordering::Relaxed);

        Ok(granted)
    }
}

/// The plugin cannot tell a click. notify-rust shows the notification with
/// the "default" action of the XDG specification, which notification servers
/// invoke when the user clicks the notification itself; one listener on the
/// session bus, for the whole application, hears it. macOS reports clicks its
/// own way (see below); Windows, not there yet.
#[cfg(target_os = "linux")]
mod clickable {
    use std::collections::VecDeque;
    use std::sync::{Mutex, OnceLock};
    use std::thread;

    use futures_util::TryStreamExt;
    use serde_json::json;
    use tauri::AppHandle;
    use zbus::message::Type;
    use zbus::{Connection, MatchRule, MessageStream};

    use super::{NativeError, failed};
    use crate::events;
    use crate::native::lock;

    /// Notification id → reference, until the user clicks or dismisses it.
    /// GNOME keeps the notifications nobody clicked without saying when it
    /// drops them: the oldest go past that many.
    const KEPT: usize = 256;

    static PENDING: Mutex<VecDeque<(u32, String)>> = Mutex::new(VecDeque::new());
    static LISTENER: OnceLock<()> = OnceLock::new();

    pub(super) fn show(
        app: &AppHandle,
        title: &str,
        body: Option<&str>,
        reference: String,
    ) -> Result<(), NativeError> {
        LISTENER.get_or_init(|| {
            let app = app.clone();
            let spawned = thread::Builder::new()
                .name("notification clicks".to_owned())
                .spawn(move || {
                    if let Err(error) = listen(&app) {
                        eprintln!("[notification] Clicks are not reported: {error}.");
                    }
                });
            if let Err(error) = spawned {
                eprintln!("[notification] Clicks are not reported: {error}.");
            }
        });

        let mut notification = notify_rust::Notification::new();
        notification
            .summary(title)
            .auto_icon()
            // Servers show no button for this one.
            .action("default", "Open");
        if let Some(body) = body {
            notification.body(body);
        }
        let id = notification.show().map_err(failed)?.id();

        let mut pending = lock(&PENDING);
        if pending.len() == KEPT {
            pending.pop_front();
        }
        pending.push_back((id, reference));

        Ok(())
    }

    fn listen(app: &AppHandle) -> zbus::Result<()> {
        zbus::block_on(async {
            let connection = Connection::session().await?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .interface("org.freedesktop.Notifications")
                .build()?;
            let mut messages = MessageStream::for_match_rule(rule, &connection, None).await?;

            while let Some(message) = messages.try_next().await? {
                let header = message.header();
                let clicked = match header.member().map(|member| member.as_str()) {
                    Some("ActionInvoked") => match message.body().deserialize::<(u32, String)>() {
                        Ok((id, action)) => Some((id, action == "default")),
                        Err(_) => None,
                    },
                    Some("NotificationClosed") => message
                        .body()
                        .deserialize::<(u32, u32)>()
                        .ok()
                        .map(|(id, _reason)| (id, false)),
                    _ => None,
                };
                let Some((id, clicked)) = clicked else {
                    continue;
                };

                // Other applications get their signals too: only ours are known.
                let reference = {
                    let mut pending = lock(&PENDING);
                    pending
                        .iter()
                        .position(|(pending, _)| *pending == id)
                        .and_then(|index| pending.remove(index))
                        .map(|(_, reference)| reference)
                };
                if let Some(reference) = reference
                    && clicked
                {
                    events::send(
                        app,
                        "notification.clicked",
                        json!({ "reference": reference }),
                    );
                }
            }

            Ok(())
        })
    }
}

/// On macOS, the plugin sends through mac-notification-sys, as the Terminal
/// while Tauri builds without its `custom-protocol` feature, which Nativella
/// does (`tauri::is_dev()`): its notifications would be the Terminal's.
/// mac-notification-sys keeps the first application it is given, so an app
/// gives its own first. And a notification with a reference waits for its
/// click, in a thread of its own, as mac-notification-sys waits: until the
/// user clicks it, closes it, or clears it from Notification Center.
#[cfg(target_os = "macos")]
mod macos {
    use std::sync::Once;
    use std::{env, thread};

    use mac_notification_sys::{Notification, NotificationResponse};
    use serde_json::json;
    use tauri::AppHandle;

    use super::{NativeError, failed};
    use crate::embedded;
    use crate::events;

    /// Sends the notifications of an app as its own. `nativella run` runs no
    /// app, which macOS knows of: they stay the Terminal's.
    pub(super) fn name_the_sender(app: &AppHandle) {
        static NAMED: Once = Once::new();
        NAMED.call_once(|| {
            let in_an_app = env::current_exe()
                .is_ok_and(|executable| embedded::app_bundle_of(&executable).is_some());
            if in_an_app
                && let Err(error) = mac_notification_sys::set_application(&app.config().identifier)
            {
                eprintln!("[notification] The notifications are not the application's: {error}.");
            }
        });
    }

    pub(super) fn show(
        app: &AppHandle,
        title: &str,
        body: Option<&str>,
        reference: String,
    ) -> Result<(), NativeError> {
        let app = app.clone();
        let title = title.to_owned();
        let body = body.map(str::to_owned);
        thread::Builder::new()
            .name("notification".to_owned())
            .spawn(move || {
                let mut notification = Notification::new();
                notification.title(&title).wait_for_click(true);
                if let Some(body) = &body {
                    notification.message(body);
                }
                match notification.send() {
                    Ok(NotificationResponse::Click) => events::send(
                        &app,
                        "notification.clicked",
                        json!({ "reference": reference }),
                    ),
                    Ok(_) => {}
                    Err(error) => eprintln!("[notification] \"{title}\" is not shown: {error}."),
                }
            })
            .map_err(failed)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tauri::plugin::PermissionState;

    use super::{ask_once, to_ask};
    use crate::native::timeout;

    #[test]
    fn asks_while_the_phone_lets_the_application_ask() {
        assert!(to_ask(&PermissionState::Prompt));
        assert!(to_ask(&PermissionState::PromptWithRationale));
        assert!(!to_ask(&PermissionState::Granted));
        assert!(!to_ask(&PermissionState::Denied));
    }

    #[test]
    fn does_not_ask_while_a_question_is_open() {
        let asking = AtomicBool::new(true);

        assert_eq!(
            ask_once(&asking, || panic!("The user is asked twice.")),
            Err(timeout(
                "The user has not answered yet whether the application may send notifications."
            ))
        );
        assert!(asking.load(Ordering::Acquire));
    }

    #[test]
    fn asks_again_once_the_user_answered() {
        let asking = AtomicBool::new(false);

        assert_eq!(
            ask_once(&asking, || Ok(PermissionState::Denied)),
            Ok(PermissionState::Denied)
        );
        assert!(!asking.load(Ordering::Acquire));
    }
}
