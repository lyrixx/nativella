# Limitations and roadmap

Nativella is experimental. This page lists what does not work, what is untested and what is planned.

## Platforms

| Platform | Status |
|---|---|
| Linux | Developed and tested on Ubuntu 26.04, with WebKitGTK 2.52. The release executables run on Ubuntu 22.04 and 24.04, Debian 12 and 13 too. |
| macOS | Built and tested by the CI (arm64), which opens the app of a demo. Tried on a Mac, macOS 14: the three demos, as apps, and the native APIs, with their clicks. With macOS 27: the three demos, and most of the native APIs that need no click. See [macOS](#macos). |
| Windows | Untested. Pages would be served from `http://php.localhost/`, as Tauri does for custom schemes there. |
| Android | Experimental: the three demos run on an Android 16 emulator (arm64 builds, and the Symfony demo built for x86_64). The CI opens the Symfony demo in an emulator. An APK has also run on an Android phone. See [Mobile](mobile.md#what-is-tested). |
| iOS | Experimental: the CI makes the Symfony demo app for the simulator with `nativella ios`, and opens it there. An app for devices has run on an iPhone, with iOS 27. See [Mobile](mobile.md#what-is-tested). |

### macOS

- `saveFile()` and [downloads](downloads.md) open their dialog in the last directory the user saved to, not in the one asked. See [Dialogs](dialogs.md).
- Quitting from the Dock, or as the user logs out, does not wait for PHP. The Quit menu item does.
- A right click on a [tray](tray.md) icon opens its menu, and is not reported.
- Apps are signed ad hoc, not by a developer, and Apple does not notarize them: macOS warns on their first launch. See [macOS apps](building.md#macos-apps).

### Linux

- Screen readers do not work. WebKitGTK 2.52 crashes in its accessibility bridge as soon as a page loads, so Nativella disables the bridge (`NO_AT_BRIDGE=1`). Only the application is affected: the [child processes](child-processes.md) it starts and the browser it opens keep their bridge. This should be reported upstream.
- Tray icons report no click. Only their menu works.
- Downloads made by pages need the first window. A page can make a file from a `blob:` or `data:` URL (an export built in JavaScript). Once the first window the application opened is closed, that download is silently cancelled, until a window with the same label opens again. WebKitGTK asks the windows in the order they opened, and Tauri answers no for a closed one. [Downloads](downloads.md) that PHP answers are not affected.
- Menu roles are Nativella's own. GTK implements few of them, so Nativella implements them, on the focused page and window. See [Menus](menus.md#roles).
- Global shortcuts need X11. Under Wayland, expect them not to fire.
- There is no primary display under Wayland, so `Screen::primary()` returns null.

## One request at a time

- Every request of every window goes through the same PHP thread, one after the other. A slow request holds back the others, and so does an open [dialog](dialogs.md). Files in `public/` are served without PHP and keep loading.
- There is no worker mode. The framework boots on every request, as under PHP-FPM, which takes about 3 ms for Symfony on top of your code.
- PHP does no background work. It only runs to answer a request, a native event or a [timer](timers.md), and a timer stands in for cron. A queue worker can run as a [child process](child-processes.md) if the machine has PHP's command line.
- `putenv()` is not thread-safe. PHP runs in the window's process, so `putenv()` changes an environment that the window's threads can read at any time. The C library does not guard against both at once, so the application may crash, though rarely.
- Laravel calls `putenv()` for every `.env` variable on every request, until its configuration is cached. `Illuminate\Support\Env::disablePutenv()`, at the top of `bootstrap/app.php`, leaves the variables in `$_ENV` and `$_SERVER` only.

## The web layer

- Sessions end with the application, as in a browser, unless their cookie has an expiry date. A cookie with one is kept in the [data directory](configuration.md#the-data-directory). Keep what must last in the [database](database.md) or the [settings](settings.md).
- `SameSite` does not apply. The runtime keeps the cookies itself, with their paths and expiry dates, and sends them with every request that reaches PHP. So if a page of another website, embedded in an `<iframe>`, manages to send a request to the application (`php://localhost/…`, or `http://php.localhost/…` on Windows and Android), that request carries the session.
- As a precaution, keep CSRF tokens on the routes that change something, and embed only content you trust. PHP gets the `Origin` header of another website unchanged, so the checks that rely on it hold too.
- A `fetch()` that is redirected gets the right response, but `response.redirected` is `false` and `response.url` is the original URL. A form sent to a `307` or a `308` shows the target page at the form's address.
- A `fetch()` gives up after 20 redirects, and so does a window that is redirected from page to page 20 times in a row. Both get a `508`, where a browser would show an error of its own.
- Absolute URLs are only partly handled. PHP believes it is served from `http://localhost/`. The runtime rewrites such URLs in the HTML URL attributes (`srcset` included) and in the CSS `url()` that PHP answers. It also brings back the requests that `fetch()`, `XMLHttpRequest` and `EventSource` send there.
- An absolute URL in a static file of `public/`, or one a script uses otherwise (the `src` of an image), still points to where nothing listens. Prefer relative URLs there.
- Frames of other websites do not work. Nativella cannot tell a frame's navigation from its window's, because wry, Tauri's webview library, does not say which frame navigates.
- An `<iframe>` of another website (a video, a map, a payment form) opens that website in the browser and stays empty. An `<iframe>` of `http://localhost/…` takes its window to that application page. Frames of the application's own pages work. Windows tells its frames apart, but this is untested.
- Static files are read whole by the thread that receives the request, and `Range` requests are not supported. That is fine for styles, scripts and images, but not for a large video.
- Responses are not streamed. A response reaches the page once PHP is done with it, so `flush()` sends nothing, a streamed response arrives whole, and server-sent events (`text/event-stream`) arrive all at once, at the end. The runtime logs a warning for a `text/event-stream` response. Push to the page with [events](javascript.md#from-php-to-the-page-events) instead.
- A stream that never ends holds the PHP thread, and every window, forever, because `connection_aborted()` is always false and `sleep()` does not count against `max_execution_time` on Linux.
- Request and response bodies are held whole in memory, which is fine for a form or a photo but not for a large video.
- Uploads are tested on Linux and macOS. On Linux, a request that carries a `Blob` or a `File` made by a script crashes the application. It does so as the body of a `fetch()`, in a `FormData`, or in the `<input type="file">` of a form. WebKitGTK crashes as it hands the body to Nativella (seen with WebKitGTK 2.52).
- To avoid that crash, send the bytes instead: `body: await blob.arrayBuffer()`. Files the user picks upload fine.

## The native side

- Clicking a [notification](notifications.md#clicks) reaches PHP on Linux and macOS only.
- PHP gets no event before a window closes. Only [its page](javascript.md#unsaved-changes) can keep it open.
- [Power](power.md) knows the battery and the power source, but not the screen lock or the thermal state, which NativePHP's `PowerMonitor` reports.

## Distribution

- The PHP is fixed. The executable carries [the PHP of the `nativella` command](building.md#the-php-inside), and an Android application carries its template's PHP, with the same extensions, those of the build. On Linux x86_64, an application leaves some of them out with [`extensions`](configuration.md#extensions), and cannot add one. The PHP only reads Nativella's [`php.ini`](configuration.md#phpini), and the application's [`ini`](configuration.md#ini) settings over it. Using another PHP, or an extension the release lacks, means [building `nativella`](custom-php.md) again.
- Installers are few. Linux has [Debian packages](building.md#debian-packages), and macOS has [apps](building.md#macos-apps), signed ad hoc. There is no `.dmg` or `.msi` yet, no signing by a developer, and no notarization. Standalone executables and apps [update themselves](updates.md).
- Do not put secrets in the project. Everything in it ships, readable by anyone who has the executable.

## Roadmap

Next:

- Worker mode, to boot the framework once and loop over requests. ext-php-rs ships `worker_request_startup()` and `worker_request_shutdown()`. On the PHP side, it is a `symfony/runtime` runner, as with FrankenPHP.
- ZTS and several PHP threads, so that a slow request or a dialog does not hold back the others.
- Windows needs building, testing and fixing; macOS, apps signed by a developer and notarized by Apple.
- On macOS and on the phones, where [`extensions`](configuration.md#extensions) is ignored, let an application pick its PHP extensions without [building `nativella`](custom-php.md). Everywhere, let it add an extension the release lacks. On Linux x86_64, `extensions` already leaves extensions out, and on Linux, [`locales`](configuration.md#locales) already takes about 19 MB of ICU's data off.
- `.dmg` and `.msi` installers.
- On mobile, more [phone APIs](phone-apis.md) (photos and videos, push notifications), all of them tried on an iPhone, and PCRE's JIT on Android. See [Mobile](mobile.md).

If you find something that is not on this page, [open an issue](https://github.com/lyrixx/nativella/issues).
