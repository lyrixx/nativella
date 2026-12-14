# What runs where

Most native APIs are for computers, a few are for phones only, and some work on both. This page lists each one, so that you find out before you build a screen around it.

Computers are Linux, macOS and Windows. Nativella is developed on Linux. Every API was tried on a Mac too, with macOS 14, and most of those that need no click were tried again with macOS 27. Windows is untested (see [Limitations and roadmap](limitations.md#platforms)).

Phones are Android, tested on an emulator, and iOS, tested in the simulator. Apps have run on an Android phone and on an iPhone too, but on iOS, the phone APIs were tried in the simulator only (see [Mobile](mobile.md#what-is-tested)).

A call that the platform cannot answer throws a `Nativella\Exception\NativeCallException`, so check `Runtime::isMobile()` first, or `nativella_is_mobile()` in Twig. A dash in the table means that every call throws.

| API | Computers | Phones |
|---|---|---|
| [App](app.md) | Everything. `hide()` and `show()` on macOS only. | No badge count, no autostart, no `Directory::Desktop`, no `hide()` and `show()`. |
| [Windows](windows.md) | Everything. `printToPdf()` on Linux and macOS only. | Windows fill the screen, so their size, position and decoration options are ignored. `center()`, `minimize()`, `maximize()`, `unmaximize()`, `setAlwaysOnTop()`, `setFullscreen()`, `setProgress()`, `print()` and `printToPdf()` throw. |
| [Menus](menus.md) | Yes. | — |
| [Tray](tray.md) | Yes. On Linux, only its menu reports clicks; on macOS, a right click opens the menu, unreported. | — |
| [Dialogs](dialogs.md) | Yes. | Messages, questions and `openFile()`, `openFiles()`. `openDirectory()` and `saveFile()` throw. |
| [Notifications](notifications.md) | Yes. A click reaches PHP on Linux and macOS. | Yes, without clicks. |
| [Clipboard](clipboard.md) | Yes. | Yes. |
| [Global shortcuts](global-shortcuts.md) | Yes. On Linux, under X11 only. | — |
| [Settings](settings.md) | Yes. | Yes. |
| [Secrets](secrets.md) | Yes. | — |
| [Timers](timers.md) | Yes. | Yes. |
| [Child processes](child-processes.md) | Yes. | — |
| [Shell](shell.md) | Yes. | `openUrl()` and `openPath()`. `showInFolder()` and `trash()` throw. |
| [Screens](screens.md) | Yes. Under Wayland, `primary()` returns null. | Not tried. |
| [System](system.md) | Yes. | Yes. |
| [Power](power.md) | Yes. | — |
| [Pages and JavaScript](javascript.md) | Yes. | Yes. |
| [Downloads](downloads.md) | Yes. | — |
| [Updates](updates.md) | Standalone executables, and macOS apps. Linux and macOS tested. | — |
| [Phone APIs](phone-apis.md): `Haptics`, `Geolocation`, `Biometrics`, `BarcodeScanner`, `Share` | — | Tried on Android, and on iOS in the simulator. |
| [Phone APIs](phone-apis.md#nfc): `Nfc` | — | Untested, as neither the Android emulator nor the iOS simulator has NFC. On iOS, reading tags needs an entitlement, which the app gets from its [provisioning profile](mobile.md#building-an-ios-app). |
| The camera and the microphone, for the pages, with `getUserMedia()` | Yes, with the `camera` and `microphone` [permissions](configuration.md#permissions). Tried on Linux. On macOS, the system asks the user first, with the application's reasons. Refusing was tried there, allowing was not. | Yes, with the same permissions. |
| The location, for the pages, with `navigator.geolocation` | With the `geolocation` [permission](configuration.md#permissions). Tried on Linux. On macOS, tried only with Location Services off, where the page is refused at once. | Tried in the iOS simulator, where WebKit asks the user a question of its own, on top of the application's permission. |

## What there is no API for

There is no PHP API for photos and videos, the microphone or push notifications, on any platform. [Phone APIs](phone-apis.md#not-there-yet) says what a page can do in the meantime. [Limitations and roadmap](limitations.md) lists the rest.
