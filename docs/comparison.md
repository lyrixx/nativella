# Compared to NativePHP, SurfacePHP and Symfony UX

Three projects stand next to Nativella. [NativePHP](https://nativephp.com) and [SurfacePHP](https://github.com/SurfacePHP/surface) also run PHP inside a desktop or phone application. [UX Native](https://symfony.com/bundles/ux-native/current/index.html), the part of Symfony UX that reaches phones, leaves PHP on your server and puts a native shell around your website.

They make different bets:

- NativePHP turns a Laravel application into a native one, with Electron on computers and native views on phones. It is the mature one, and the one to pick today for Windows, macOS or the stores.
- SurfacePHP draws native widgets that your PHP describes. It can also show an existing website in the system webview, with PHP's built-in server behind it. It is the newest of the four: its first release came out in December 2026.
- UX Native keeps your website where it is, and gives it an app on iOS and Android.
- Nativella takes a PHP application as it is, whatever its framework, and runs it on the user's machine, in the system webview, without a web server.

All are open source, under the MIT license. NativePHP adds paid extras: Bifrost, its build and deployment service, and premium plugins.

This page compares Nativella 0.5, NativePHP Desktop 2.4, NativePHP Mobile 4.7 and UX Native 3.7, as of November 2026. SurfacePHP 0.4.1 joined the page in December 2026, and it is measured against Nativella 0.9.0. Nativella's APKs were made with 0.9.0 too. What the page says about the others comes from their documentation and sources, and from the [measures](#size-memory-and-cpu) below.

The other projects move fast, so check their documentation before you decide.

## At a glance

| | Nativella | NativePHP Desktop | NativePHP Mobile | SurfacePHP | UX Native |
|---|---|---|---|---|---|
| Status | Experimental | Production-ready, says [its roadmap](https://nativephp.com/docs/desktop/2/getting-started/status) | Made for the stores | A preview: [its roadmap](https://github.com/SurfacePHP/surface/blob/main/docs/wiki/Roadmap.md) plans a private beta at 0.8 | Experimental |
| Platforms | Linux and macOS, not every API of macOS tried. Windows untested, Android and iOS experimental (see [Platforms](limitations.md#platforms)) | Windows, macOS, Linux | iOS, Android | Linux. Native Mode passed smoke tests on Windows, macOS and the iOS simulator, and its tests on an Android emulator. Web Mode makes packages for Linux, and for Android from a source checkout of SurfacePHP | iOS, Android |
| Applications | Any PHP application with a `public/index.php` | Laravel | Laravel | Web Mode: any PHP application with a front controller. Native Mode: PHP written for its components | Symfony |
| Where PHP runs | On the device, in the application's process | On the device, in a process of its own | On the device, in the application | On the device. Web Mode: in a process of its own, PHP's built-in server. Native Mode: in the application | On your server |
| How the interface reaches PHP | In memory, no port | HTTP, between two local web servers | Shared memory, no network | Web Mode: HTTP, on a local port, with a token made at each start. Native Mode: in memory | HTTP, over the network |
| Interface | Your pages, in the system webview | Your pages, in Chromium | Blade rendered as SwiftUI and Jetpack Compose views; a web view on request | Web Mode: your pages, in the system webview. Native Mode: widgets drawn by its toolkit, NSH, without a browser | Your pages, in a web view, with native navigation |
| Without a network | Works | Works | Works | Works | The pages come from your server |
| Tools to build | The `nativella` command, without Xcode, the Android SDK or a Mac | PHP and Node.js 22 or later | Xcode on a Mac with Apple silicon and Android Studio, or Bifrost | The `surface` command. Android also needs its SDK and a JDK, and, for Web Mode, a source checkout of SurfacePHP | Xcode and Android Studio, as the shells are your own projects |
| Signing and stores | Android and iOS apps are signed, but none is ready for the stores (see [Mobile](mobile.md#what-is-tested)). macOS apps are signed ad hoc, not notarized. Nothing on Linux and Windows | Signing and notarization, for macOS and Windows | `native:package`, for the App Store and Google Play | Android apps are signed with a debug key by default, and macOS builds ad hoc. Signed packages for distribution are planned for 1.0 | Those of your native projects |
| Updates | [Standalone executables](updates.md) update themselves | Automatic, through its `publish` command | Through the stores, or over the air with Bifrost | None for computers. On Android, a plugin compares the installed version with a minimum, and links to the store | Pages at each deployment, without the stores. The shell through the stores |

## NativePHP

It is the closest project: PHP on the user's device, a static build of it from [static-php-cli](https://github.com/crazywhalecc/static-php-cli) on computers, and a local SQLite database, migrated when the application starts.

### On a computer

- NativePHP is built on Laravel, and needs it. Nativella takes any PHP application with a front controller, and has integrations for [Symfony](symfony.md) and [Laravel](laravel.md).
- NativePHP ships Electron, so Chromium. Pages render the same everywhere, and every application carries a browser.
- Nativella uses the system webview, so it has no browser to carry. It has one engine per platform, each with its gaps. See [What WebKit does not do](how-it-works.md#what-webkit-does-not-do).
- NativePHP starts a web server on each side of the application. They talk over HTTP with a key made at each start, which [its security guide](https://nativephp.com/docs/desktop/2/digging-deeper/security) tells you never to bypass. Nativella has no port to protect, because a request stays in the process's memory.
- For background work, NativePHP starts [Laravel queue workers](https://nativephp.com/docs/desktop/2/digging-deeper/queues) as child processes. Nativella has [one PHP thread](limitations.md#one-request-at-a-time), so a slow request holds back the others. A queue worker needs PHP's command line on the machine.
- NativePHP [signs and notarizes](https://nativephp.com/docs/desktop/2/publishing/building) for macOS and Windows. Nativella has Debian packages, and macOS apps signed ad hoc, which Apple does not notarize. See [Distribution](limitations.md#distribution).

### On a phone

- Since version 4, NativePHP renders Blade as SwiftUI and Jetpack Compose views, without a web view (see [SuperNative](https://nativephp.com/docs/mobile/4/architecture/super-native)). The app gets the platform's scrolling and accessibility, and you write its screens for it, with EDGE components. A web view stays available, as a component. Nativella shows the pages you already have, so there is nothing to rewrite, and they remain web pages.
- NativePHP [builds with Xcode](https://nativephp.com/docs/mobile/4/getting-started/environment-setup), on a Mac with Apple silicon, and Android Studio. Bifrost does it for you, for a fee. Nativella makes an app from a [template](mobile.md#how-it-differs-from-the-desktop), without the tools of either platform.
- NativePHP [packages for the App Store and Google Play](https://nativephp.com/docs/mobile/4/publishing/introduction). Nativella writes APKs, which Google Play does not take, and IPAs that have run on an iPhone. They have not gone through TestFlight or the App Store yet.
- NativePHP's native features come as [plugins](https://nativephp.com/docs/mobile/4/plugins/introduction), Composer packages that carry Swift and Kotlin code. You can write your own, and they include push notifications. Nativella's [phone APIs](phone-apis.md) are a fixed set, in its template, without push notifications.

## SurfacePHP

SurfacePHP is built on NSH, a UI toolkit by Longbridge, under the Apache license. Its repository dates from 7 December 2026. Its first public preview, 0.3.0, came out on 13 December, and 0.4.1, the version compared here, on 15 December.

Its releases are previews: [its roadmap](https://github.com/SurfacePHP/surface/blob/main/docs/wiki/Roadmap.md) plans a private beta at 0.8, then 1.0.

It has two ways to make an application:

- In Native Mode, your PHP builds a tree of components with callbacks, and NSH draws it with its own widgets, without a browser. PHP runs in the application's process and keeps its state between events. Nativella has nothing like it: it shows pages.
- In Web Mode, an existing website runs in the system webview, with PHP on the machine. This is the mode that compares with Nativella, and the one measured [below](#surfacephp-web-mode).

It also has a hybrid mode, which puts native screens and a web view in one window, on Linux.

### Web Mode

- On Linux, both show your pages in WebKitGTK, through the same API (4.1), so the pages render the same.
- SurfacePHP starts PHP's built-in server, `php -S`, in a process of its own, on a random port of 127.0.0.1. Its router lets the webview in with a cookie that holds a token made at each start, and checks the `Host` and `Origin` headers. Nativella has no port: a request stays in the process's memory.
- Both answer one request at a time. The built-in server runs a single worker, and Nativella has [one PHP thread](limitations.md#one-request-at-a-time). Both boot the framework at each request.
- SurfacePHP runs the project in place, and its documentation leaves the writable directories to you. The Debian package puts it in `/opt`, and the AppImage runs it from a read-only mount. From either, the Laravel project used for the [measures](#surfacephp-web-mode) returns an error 500 on its first page: Laravel cannot write its compiled views there.
- Nativella extracts the project to the user's cache directory, and its integrations put the database in the user's [data directory](configuration.md#the-data-directory).
- SurfacePHP leaves `.env` out of its packages, so a Laravel application needs its `APP_KEY` somewhere else, and that key is the same for every user. Nativella ships `.env`, and its Laravel integration gives each installation [its own key](laravel.md#the-encryption-key).
- Its native features are plugins, which PHP calls over a private Unix socket. You list the ones a website may use in `surface.web.json`, and the page's JavaScript does not reach them.
- It packages a directory with a launcher, and AppImage, Flatpak, Debian, RPM and Arch packages. Nativella makes one executable, and Debian packages.
- Its PHP is linked to shared libraries from Ubuntu 24.04, which it ships, and needs glibc 2.38. It does not start on Ubuntu 22.04 or Debian 12, where Nativella runs. Its Debian package installs there all the same.
- Beyond Linux, Web Mode builds for Android from a source checkout of SurfacePHP, with the Android NDK. Windows, macOS and iOS ran a PHP form in its CI's test hosts. Its documentation says this does not make them supported for packaging.

### Surface Go

Surface Go is an Android app that previews a Native Mode application while PHP runs on your computer. The phone draws the widgets, runs the plugins, and reloads when you save. Nativella has no such preview: a change on a phone takes a new APK, which `nativella android --qr` serves to the phone.

## UX Native

Symfony UX is a family of front-end packages. One of them compares with Nativella: UX Native, which is experimental too.

It runs nothing on the phone. It is a server-side bundle for [Hotwire Native](https://native.hotwired.dev), which does four things:

- It detects the app's requests.
- It gives Twig `ux_is_native()`.
- It generates the JSON the app reads to know how to open each path.
- It drives the app's navigation from PHP.

The shells are projects you create in Xcode and Android Studio, with Hotwire Native. In the words of [its documentation](https://native.hotwired.dev/overview/how-it-works): "Content is all web. Navigation is all native."

So it answers another question than Nativella:

- UX Native needs your server and the network, and every user reaches the same application and the same database. With Nativella there is no server to run. Each user has their own [database](database.md), on their machine, and the application works offline.
- With UX Native, a change to your pages reaches everyone at the next deployment, without a store review. With Nativella, the project is inside the application, so a change takes a new build.
- Hotwire Native gives native navigation, modals and tabs. Bridge components connect a page to native code, and a screen can move to Swift or Kotlin when it needs to. Nativella has a webview and [PHP APIs](platforms.md), with no Swift or Kotlin to write, and none to reach for.
- UX Native is for phones only.

### The rest of Symfony UX

Stimulus, Turbo, Twig Components, Live Components and the others build pages, and Nativella shows pages. They are not alternatives to it. No demo uses them, so none is tested.

Two gaps are known:

- Turbo reads `response.redirected`, which stays `false` (see [What WebKit does not do](how-it-works.md#what-webkit-does-not-do)).
- [Nothing streams](limitations.md#the-web-layer), so what relies on server-sent events, as Mercure does, gets them all at the end. [Events](javascript.md#from-php-to-the-page-events) push to the page instead.

## Size, memory and CPU

Measured on one application: a new Laravel 13 project and its welcome page, packaged for Linux x86_64 with Nativella 0.5.0 and NativePHP Desktop 2.4.0, both with PHP 8.5. The sizes are in MB of 1,048,576 bytes, as in [Size and memory](building.md#size-and-memory).

| | Nativella | NativePHP Desktop |
|---|---|---|
| Standalone file | 94 MB, an executable | 145 MB, an AppImage |
| Debian package | 36 MB | 113 MB |
| Installed, on disk | 143 MB: the executable, and the project it extracts at first launch | 417 MB |
| Memory (PSS) | 255 MB | 405 MB |
| Memory (RSS) | 390 MB | 800 MB |
| Processes | 3 | 9, two of them PHP: the server and a queue worker, 75 MB together |
| First page, after the first launch | 0.8 s | 2 s |
| CPU at rest | 0.13% of a core | 0.43% of a core |

NativePHP carries Chromium and Node.js, and the Electron executable alone weighs 194 MB. Nativella leaves the webview to the system.

WebKitGTK is not in Nativella's sizes. On a machine that does not have it yet, it takes 131 MB, as a dependency of the Debian package. The desktops of Ubuntu 24.04 and later, Debian with GNOME and Fedora Workstation 43 have it already. The memory figures do include the processes WebKit starts.

Take the memory and the CPU as orders of magnitude, from one light page on one machine. Both ran in the same Docker container (Debian 13, WebKitGTK 2.54, Electron 40) on a virtual display, three times each. The memory was read 15 seconds after the first page, and the CPU over the next 60 seconds.

There is no GPU there, so GPU rendering was off in both (`WEBKIT_DISABLE_COMPOSITING_MODE=1` and `WEBKIT_DISABLE_DMABUF_RENDERER=1`, `--disable-gpu`), and Electron ran with `--no-sandbox`. With a GPU emulated in software instead, they take 405 MB and 450 MB. Nativella's 255 MB match what its Laravel demo takes on a real display. NativePHP was not measured on one.

Under load, Nativella's PHP uses one core at most. It has [one thread](limitations.md#one-request-at-a-time), and boots the framework at each request, until its [worker mode](limitations.md#roadmap). NativePHP Mobile keeps Laravel booted between requests, by default.

On a phone, for the same project, with Nativella 0.9.0:

| APK, arm64 | Nativella | NativePHP Mobile |
|---|---|---|
| Without intl | 49 MB, with [your own PHP](custom-php.md#on-phones): only the extensions the project needs | 53 MB |
| With intl | 83 MB | 56 MB |

The gap with intl comes from two choices. First, NativePHP compresses its native libraries, which Android unpacks at install. That is 43 MB of PHP for 13 MB in the APK, so the application takes more room on the phone than the APK says. Nativella stores its library as it is, 69 MB, and Android loads it from the APK.

Second, Nativella's ICU carries the data of every locale, where NativePHP's ICU data take 2 MB.

NativePHP leaves intl out on Android unless you ask for it, with `native:install --with-icu`. Nativella's releases carry it, but you can customize PHP to save room.

A [template with your own PHP](custom-php.md#on-phones), with only the extensions the project needs and so without intl, brings the library from 69 MB down to 34 MB. Every APK made from that template has the smaller library. It takes a build from the repository, until an application [picks its extensions](limitations.md#roadmap).

Neither was measured for memory or CPU on a phone.

With UX Native, PHP takes the memory and the CPU of your server, for all your users, and the phone only runs the shell and a web view. Its apps were not measured.

### SurfacePHP Web Mode

Measured in December 2026 on the same Laravel 13 project, with Nativella 0.9.0 and SurfacePHP 0.4.1 in Web Mode, in the same container and the same way, with GPU rendering off. Each one ran six times after its first launch, three times in a row, then alternating with the others. The table gives the medians.

Nativella's PHP is 8.5.13 and SurfacePHP's is 8.5.12. Both keep their opcache on.

The column "the project's extensions only" is Nativella with a PHP of its own, built with only the extensions the project needs (see [Smaller executables](smaller-executables.md)). The project's Composer packages require ctype, curl, dom, fileinfo, filter, iconv, mbstring, openssl, session, tokenizer and xml. Its database needs pdo and pdo_sqlite. opcache is part of PHP 8.5. intl is left out.

On the Linux desktop, [`extensions`](configuration.md#extensions) now gives a PHP with only those extensions, without building `nativella`. The figures were measured with the PHP of its own.

| | Nativella 0.9.0 | Nativella 0.9.0, the project's extensions only | SurfacePHP 0.4.1 |
|---|---|---|---|
| Standalone file | 88 MB, an executable | 49 MB, an executable | 37 MB, an AppImage |
| Debian package | 34 MB | 20 MB | 28 MB |
| Installed, on disk | 116 MB: the executable, and the project it extracts at first launch | 77 MB | 142 MB: the directory `surface build` makes |
| Memory (PSS) | 260 MB | 255 MB | 245 MB |
| Memory (RSS) | 395 MB | 395 MB | 385 MB |
| Processes | 3 | 3 | 4: its shell, PHP's built-in server and WebKit's two |
| First page, after the first launch | 0.4 s | 0.4 s | 0.3 s |
| CPU at rest | 0.1% of a core | 0.1% of a core | 0.01% of a core |

SurfacePHP takes less memory. Both leave the webview to the system, and it is the same WebKitGTK, so the gap comes from the rest: SurfacePHP's shell and PHP's built-in server take 130 MB together, where Nativella's process, its shell with PHP inside, takes 145 MB. WebKit's processes take about 113 MB in both.

With every extension, half of the memory gap is Laravel's `migrate`, which Nativella's integration runs at each start. With `nativella.migrate_on_boot` off, the first column takes 250 MB.

The smaller PHP takes 38 MB less on disk, but only 3 MB less in Nativella's process. The system loads only the parts of an executable that run, so most of the extensions the project does not use stay out of memory.

SurfacePHP also shows its first page sooner and uses less CPU at rest.

With every extension, Nativella's packages are bigger than SurfacePHP's. SurfacePHP's AppImage is compressed and Nativella's executable is not: gzip brings Nativella's to 34 MB.

An application that keeps intl can also leave out the ICU data of the languages it does not use, with [`locales`](configuration.md#locales): about 19 MB less on Linux.

With only the project's extensions, Nativella's Debian package is the smaller one: 20 MB, against 28 MB. Its executable is still bigger than the AppImage, 49 MB against 37 MB, until you compress it: gzip brings it to 19 MB.

Installed, SurfacePHP takes more room than both columns of Nativella: it ships the shared libraries its PHP needs, and ICU's data alone take 29 MB.

SurfacePHP needed two changes to the project. `.env` does not ship, so Laravel's key went into `config/app.php`. `surface wrap` refuses a project with an npm `build` script and no built assets, which a new Laravel project is, so `surface.web.json` was written by hand.

The measures ran SurfacePHP's directory from a place it can write to. Its AppImage and its Debian package do not run this project, as Laravel cannot write where they put it (see [Web Mode](#web-mode)).

## Customizing PHP

| | Nativella | NativePHP Desktop | NativePHP Mobile | SurfacePHP | UX Native |
|---|---|---|---|---|---|
| Version | 8.6 | 8.3, 8.4 or 8.5, from the machine that builds | 8.3, 8.4 or 8.5, from the machine that builds or from `nativephp.lock` | 8.5, the version in its SDK: 8.5.12 for 0.4.1 | The one of your server |
| Extensions | [A fixed list](building.md#the-php-inside), which [`extensions`](configuration.md#extensions) shortens on Linux x86_64 | [A fixed list](https://github.com/NativePHP/php-bin/blob/main/php-extensions.txt), with gd, bz2 and sockets on top of Nativella's | [A fixed list](https://nativephp.com/docs/mobile/4/architecture/embedded-php), with intl optional on Android | A fixed list. On Linux, it has pcntl and posix on top of Nativella's | Any |
| Another PHP | [Build `nativella`](custom-php.md) from the repository | [Your own binaries](https://nativephp.com/docs/desktop/2/digging-deeper/php-binaries), through `NATIVEPHP_PHP_BINARY_PATH`, without support | None documented | [Build SurfacePHP](https://github.com/SurfacePHP/surface/blob/main/docs/wiki/Development.md) from its sources, with your PHP | The one of your server |
| Settings | `ini_set()`, and [`ini`](configuration.md#ini) in `composer.json` | `ini_set()`, and `phpIni()` in `NativeAppServiceProvider` | `ini_set()` | `ini_set()`. Web Mode starts PHP without a `php.ini` | Those of your server |

Both Nativella and NativePHP Desktop build PHP with static-php-cli, but they do not swap it the same way.

NativePHP runs PHP as an executable next to the application, so another PHP is another file. Nativella links PHP into its own executable, so another PHP takes a build of `nativella`, which then serves all your applications.

On Linux x86_64, [`extensions`](configuration.md#extensions) chooses the extensions at `nativella build`, and only leaves some out. On macOS and on phones, choosing them is on the [roadmap](limitations.md#roadmap). Until then, [Smaller executables](smaller-executables.md) shows how to build `nativella` with only the extensions an application uses.

## Which one?

- Pick NativePHP for a Laravel application that must ship now, on Windows, on macOS or in the stores, or for native views on a phone.
- Pick SurfacePHP for an interface written in PHP and drawn with native widgets rather than HTML, if a preview suits you. For a website in a window, its Web Mode does on Linux what Nativella does, with a local web server where Nativella keeps PHP in its process. In the [measures](#surfacephp-web-mode), it takes less memory and less CPU at rest, and shows its first page sooner.
- Pick UX Native for a Symfony website with accounts and shared data that wants an app on phones and stays online.
- Pick Nativella for a PHP application whose data lives on the user's machine, with any framework or none, when you want your pages as they are, an application lighter than Electron's, no port on the machine, and no Mac or Android Studio to build for phones. Read [Limitations and roadmap](limitations.md) first, because it is experimental and Linux is the only computer it is tested on.
