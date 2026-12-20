# Installation

The `nativella` command opens a PHP project in a window, and builds it into a standalone executable. It carries its own PHP, so there is nothing else to install, apart from the system webview on Linux.

The [releases](https://github.com/lyrixx/nativella/releases) have it for Linux x86_64 and macOS arm64.

## Download

### Linux x86_64

The executable needs glibc 2.35 or later, which the distributions below have. It also needs the system webview, WebKitGTK 4.1, which it loads when it starts. That library is needed to run it, not to build anything. The standalone executables it builds need both as well.

Many desktops have the webview already, as the table says. Elsewhere (Ubuntu 22.04, a KDE desktop, a server), install your distribution's webview. Running the command where it is already installed does no harm:

| Distribution | The webview | For a [tray](tray.md) icon |
|---|---|---|
| Ubuntu 22.04 and later, Debian 12 and later | `sudo apt install libwebkit2gtk-4.1-0`, already installed on the desktop of Ubuntu 24.04 and later, and on Debian with GNOME | `libayatana-appindicator3-1`, already installed on the desktop of Ubuntu, and on Debian 12 with GNOME |
| Fedora | `sudo dnf install webkit2gtk4.1`, already installed on Fedora Workstation 43 | `libayatana-appindicator-gtk3` |
| RHEL, AlmaLinux, Rocky Linux 10 | `sudo dnf install webkit2gtk4.1`, from [EPEL](https://docs.fedoraproject.org/en-US/epel/) | |
| Arch Linux | `sudo pacman -S webkit2gtk-4.1` | `libayatana-appindicator` |

On other distributions, install their WebKitGTK 4.1 package. RHEL, AlmaLinux and Rocky Linux 9 have glibc 2.34, so the releases do not run there.

Without the tray library, an application stops when it shows its tray icon.

Then the command:

```bash
curl -fLo nativella https://github.com/lyrixx/nativella/releases/latest/download/nativella-linux-x86_64
chmod +x nativella
sudo mv nativella /usr/local/bin/
```

### macOS arm64

```bash
curl -fLo nativella https://github.com/lyrixx/nativella/releases/latest/download/nativella-macos-aarch64
chmod +x nativella
sudo mv nativella /usr/local/bin/
```

The linker signs the executable ad hoc, without a developer certificate, and nothing else signs it. Downloaded with a browser, it is quarantined, and `xattr -d com.apple.quarantine nativella` lets it run.

### Where to put it

`/usr/local/bin/` puts it on the PATH, for every project, but nothing needs it there. `~/.local/bin/` needs no `sudo`, and `./nativella run path/to/app` works from wherever you downloaded it.

The applications it builds do not need it at all: see [Building a standalone app](building.md).

### Checking the download

Each file of a release has a provenance attestation, signed by GitHub, which says that the repository's Release workflow built it from the release tag. The [GitHub CLI](https://cli.github.com) checks it, before or after you move the file:

```bash
gh attestation verify /usr/local/bin/nativella --repo lyrixx/nativella
```

The same goes for the Android and iOS templates, which `nativella android` and `nativella ios` download and check themselves (see [Mobile](mobile.md#building-an-apk)). `SHA256SUMS-<platform>`, next to each platform's files, holds their checksums.

### What is inside

The executable carries PHP 8.6, linked statically and built with [static-php-cli](https://github.com/crazywhalecc/static-php-cli). It has the extensions a Symfony, Laravel or Doctrine application needs (see [Building](building.md#the-php-inside) for the list). An application sets PHP's settings in its `composer.json` (see [`ini`](configuration.md#ini)). Other extensions or another PHP version take a `nativella` of your own (see [Your own PHP](custom-php.md)).

The machine's PHP, if any, is only for your project: Composer, the console, and the [preparation](building.md#preparing-the-project) of the project when `nativella build` packages it. Check that the command runs:

```bash
nativella --version
```

`nativella -V` is the short form. `nativella --help` lists the commands:

- `run` opens a project in a window.
- `build` makes a [standalone executable](building.md) of it.
- `deb` makes a [Debian package](building.md#debian-packages) of it, on Linux.
- `android` and `ios` make an [Android or iOS application](mobile.md) of it.
- `licenses` prints the [licenses](building.md#licenses) of the software the executable contains, PHP and its libraries included.

`nativella help <command>` or `nativella <command> --help` prints the options of a command and what they do.

## The PHP package

The native APIs are a Composer package, `nativella/nativella`. The Symfony bundle and the Laravel package require it, so add the one your application needs.

The packages need PHP 8.4 or later on the machine that runs Composer. The bundle is for Symfony 7.4 and 8, and the Laravel package for Laravel 12 and 13.

```bash
composer require nativella/symfony-bundle   # Symfony
composer require nativella/laravel          # Laravel
composer require nativella/nativella        # plain PHP, or another framework
```

[Symfony](symfony.md), [Laravel](laravel.md) and [Plain PHP](plain-php.md) go on from there.

Composer writes a constraint such as `^0.8`, which stays on 0.8.x, because a minor version can break things before 1.0.

The packages and the `nativella` command are released together, with the same version number, so upgrade them together. When they are not on the same release line, the first native call throws a `Nativella\Exception\VersionMismatchException`, which says which one to upgrade. The release line is 0.8.x with 0.8.x before 1.0, and the same major version after. See [Errors](plain-php.md#errors).

To work on Nativella itself, the repository's demos take the packages from `packages/` through a [path repository](https://getcomposer.org/doc/05-repositories.md#path). See [Developing Nativella](development.md).

## Try it without the package

`nativella run` serves any PHP application, package or not. Without the package you get a window, but no native API. It is a good first check:

```bash
nativella run path/to/your/app
```

## Build from source

The releases are built from the repository, with its Docker stack. `castor static-php:build` builds the static PHP, and `castor nativella:build` links `dist/nativella` against it. See [Developing Nativella](development.md#static-php).

## Other platforms

On macOS, the CI builds Nativella, runs its tests and the demos, and opens the app of a demo, which `nativella build` makes there (see [macOS apps](building.md#macos-apps)). Every native API was tried on a Mac with macOS 14, and most of those that need no click were tried again with macOS 27.

Windows is untested. The code has the platform switches Tauri needs (pages are served from `http://php.localhost/` instead of `php://localhost/`), but nobody has built Nativella there yet. It would need PHP for Windows, static or as a library, and WebView2, which ships with Windows 11. Reports and patches are welcome.

On Android, `nativella android` makes a project's APK from the template APK of its release. On iOS, `nativella ios` makes an app for the simulator, or for devices, from the template app of its release. Both commands download the template they need. See [Mobile](mobile.md).
