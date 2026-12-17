# Configuration

A Nativella application describes itself in the `extra.nativella` section of its `composer.json`. Every key is optional. A project without `composer.json` runs too, named after its directory.

```json title="composer.json"
{
    "name": "acme/notes",
    "extra": {
        "nativella": {
            "name": "Notes",
            "identifier": "com.acme.notes",
            "version": "1.2.0",
            "icon": "assets/icon.png",
            "window": {
                "title": "Notes",
                "width": 1000,
                "height": 700,
                "minWidth": 640,
                "minHeight": 420
            },
            "deepLinks": ["notes"],
            "permissions": ["haptics"],
            "ini": {
                "post_max_size": "1G",
                "upload_max_filesize": "1G"
            },
            "extensions": ["intl", "mbstring", "pdo_sqlite"],
            "locales": ["fr", "en"]
        }
    }
}
```

An unknown key, or a value of the wrong type, stops the application at startup with a message that names it.

## `name`

The name of the product. Nativella uses it for:

- the title of the windows that set none
- the "About" menu entry
- the autostart entry
- the file name of the [standalone executable](building.md)

It defaults to the package name of `composer.json`, title-cased: `acme/note-taker` becomes "Note Taker". Without a package name, Nativella title-cases the directory name the same way.

The name is one line of text, and cannot be empty.

## `identifier`

A reverse domain name, unique to the application: `com.acme.notes`. Use letters, digits and dashes, separated by dots.

The identifier names the application's directories, the [data directory](#the-data-directory) first. Choose it once: changing it moves the application to a new, empty data directory, and its users lose their data.

It defaults to `dev.nativella.` followed by the package name: `acme/note-taker` becomes `dev.nativella.note-taker`.

On Android, the application ID is what Android knows the application by. It is the identifier with its dashes as underscores, because Android accepts no dash: `dev.nativella.note_taker`. It needs at least two segments, each starting with a letter, so `com.acme.2048` cannot make one. See [Mobile](mobile.md#building-an-apk).

On iOS, the bundle ID is the identifier as it is, because Apple accepts letters, digits, dashes and dots there. The provisioning profile of an app for devices must be for that ID, or for a wildcard App ID that matches it, such as `com.acme.*`. See [Mobile](mobile.md#building-an-ios-app).

## `version`

The application's version, as [`App::info()`](app.md) reports it. It defaults to the `version` of `composer.json`, then to `0.1.0`.

It is a semantic version, `1.2.0`, which [updates](updates.md) compare. `1.2` and `1` stand for `1.2.0` and `1.0.0`. Nativella refuses to start with anything else, like `v1.2.0` or `dev-main`.

## `icon`

A PNG file, relative to the project. Nativella uses it as:

- the icon of the windows
- the icon of the [tray](tray.md), unless the tray sets its own
- the Dock icon on macOS with `nativella run`
- the [macOS app](building.md#macos-apps)'s icon in Finder and the Dock
- the launcher icon of the [Android application](mobile.md#building-an-apk)

Without an icon, the application uses the Nativella icon.

The windows of a [standalone executable](building.md) take the icon from the project the executable carries. The build refuses an icon that does not [ship](building.md#what-ships), such as one under `tests/`. An icon that cannot be read leaves the windows with the Nativella icon, and a warning.

Make it square, 512 or 1024 pixels. A [Debian package](building.md#debian-packages) draws it at up to 512 pixels and Android at up to 192. `nativella deb` and `nativella android` warn about an image under 512 pixels, and refuse one whose longest side is over 4096 pixels. A rectangle is centered on a transparent square.

## `window`

The options of the main window, the one Nativella opens when PHP opens none while handling [`AppBooted`](lifecycle.md#booting). The keys are those of [`WindowOptions`](windows.md#window-options), in camelCase: `url`, `title`, `width`, `height`, `minWidth`, `resizable`, `decorations`…

```json
"window": { "url": "/inbox", "width": 1200, "height": 800, "center": true }
```

Without `window`, the main window opens on `/`, 1024 by 768 pixels, titled after the application.

The size and the position apply the first time the window opens. After that, a window opens where the user left it, at the size they gave it. See [What a window remembers](windows.md#what-a-window-remembers).

## `deepLinks`

URL schemes that open the application. With `"deepLinks": ["notes"]`, a `notes://42` link in a browser, a mail or a terminal (`xdg-open notes://42`) starts the application, or wakes it up if it runs. PHP gets the URL as an [`AppUrlsOpened`](lifecycle.md#native-events) event. With Symfony:

```php
use Nativella\Event\AppUrlsOpened;
use Symfony\Component\EventDispatcher\Attribute\AsEventListener;

#[AsEventListener]
public function __invoke(AppUrlsOpened $event): void
{
    foreach ($event->urls as $url) {
        // "notes://42": 42 is the host of the URL.
        $this->window->navigate('/notes/'.parse_url($url, PHP_URL_HOST));
    }
}
```

A scheme is made of lowercase letters, digits, `+`, `-` and `.`, and starts with a letter. Web schemes (`http`, `https`…) are refused.

On Linux and Windows, a [standalone executable](building.md) registers its schemes with the system when it starts. `nativella run` does not, as it is not what the system should launch.

On macOS, the [app](building.md#macos-apps) declares its schemes, and macOS registers them once it has seen the app: opened, or moved by Finder. A link opens the app, or reaches it if it runs.

Deep links are not available on mobile yet.

## `permissions`

What the application uses:

- the [phone APIs](phone-apis.md): `barcodeScanner`, `biometrics`, `geolocation`, `haptics`, `nfc`
- what its pages may use of the device: `camera`, `microphone`, and the location, with `geolocation` too

A mobile application has the phone APIs it lists, and only those. On Android, they come with the permissions they declare. Computers ignore the phone APIs, but not what the pages may use.

## `updates`

Where a standalone executable finds its updates: the `endpoint` of a document that describes the latest release, and the `publicKey` its executables are signed with. See [Updates](updates.md).

## `ini`

php.ini settings, by name. A value is a string, a number or a boolean: `true` and `false` become `1` and `0`.

```json title="composer.json"
"ini": {
    "post_max_size": "1G",
    "upload_max_filesize": "1G",
    "opcache.memory_consumption": 256
}
```

Use them for what `ini_set()` cannot change: the settings PHP reads before the script runs, like the upload limits, and the ones it reads only when it starts, like opcache's memory size. They need no rebuild of `nativella`.

They apply when PHP starts, on computers and on phones. They win over [Nativella's php.ini](#phpini) and over the settings Nativella sets at startup, the time zone for one. A path you set for `session.save_path` or `sys_temp_dir` has to exist on every machine the application runs on.

A name uses letters, digits, `_`, `.` and `-`. A name that does not, or a value that is `null`, an array or an object, stops the application at startup with a message.

## `extensions`

The PHP extensions the application needs, by their lowercase names. On Linux x86_64, `nativella build` and `nativella deb` build the executable with only the extensions you list and what they need, which makes it much smaller: a one-page application goes from 82.6 MB to 22.1 MB with `["mbstring"]` (see [Smaller executables](smaller-executables.md#without-building-nativella)).

```json title="composer.json"
"extensions": ["mbstring", "pdo_sqlite", "intl"]
```

Without the key, nothing changes: the executable carries every extension of the release. With it, the build needs no C compiler, no Rust and no PHP sources (see [The link kit](#the-link-kit)).

The list takes only the extensions the release `nativella` has: bcmath, ctype, curl, dom, fileinfo, filter, iconv, intl, libxml, mbstring, openssl, pdo, pdo_sqlite, phar, session, simplexml, sodium, sqlite3, tokenizer, xml, xmlreader, xmlwriter, zip and zlib. An unknown name stops the build, and its message lists the names it accepts.

The executable then carries:

- the extensions you list
- the extensions they require
- the extensions PHP always has, which you need not list: Core, date, hash, json, lexbor, opcache, pcre, random, Reflection, SPL, standard and uri

The build adds the extensions the listed ones require, and names them. `pdo_sqlite` brings `pdo`, for example, and the build prints "The extensions of extra.nativella.extensions require pdo too."

A Composer package of the project may require an extension that the list leaves out, through an `ext-*` requirement in `composer.json` or in a package of `composer.lock`. The build then stops and names the extension and the package: add the extension to the list.

That check sees only what the packages declare. An extension that no package declares has to be on the list too: `session`, if the application has sessions, and `pdo_sqlite`, for the [database](database.md) in the data directory. [Choose the PHP](custom-php.md#choose-the-php) shows how to find what the packages require.

`nativella run` ignores the key and keeps every extension, so a missing name only shows in the built executable: check the application on the built executable.

With intl in the list, [`locales`](#locales) still filters ICU's data.

The third-party notices embedded in the executable, and `THIRD_PARTY_NOTICES.txt` written next to it, list only what it links (see [Licenses](building.md#licenses)). Without mbstring, libmbfl is not listed, and without intl, ICU is not.

The key only removes extensions. It cannot add one the release lacks, like gd or pdo_pgsql: that takes a [`nativella` of your own](custom-php.md), through `EXTENSIONS` in `.castor/static-php.php`.

Anywhere but Linux x86_64, the key is ignored, with a warning: on macOS, and with `nativella android` and `nativella ios`, as [`locales`](#locales) is. The executable or app carries every extension.

### The link kit

Each release publishes `nativella-link-kit-linux-x86_64.tar.xz`, 20.6 MB: the release's PHP and the Rust part of `nativella`, both compiled, and a linker with everything the link needs. The kit is why the build needs nothing installed.

`nativella build` downloads it once, and checks it the way it checks the [phone templates](mobile.md#building-an-apk): against the release's attestation, or the release's checksums. It then extracts it into the cache directory, `~/.cache/nativella/link-kits/`, where it takes about 137 MB.

The extraction takes about 1 s, and a link 1.5 to 4 s. Each set of extensions is linked once, then reused from `~/.cache/nativella/runtimes/`.

The executable runs wherever the release executables run: glibc 2.35 or later. The machine that links it makes no difference, as two different Linux machines link the same bytes.

`--link-kit <dir or .tar.xz>`, an option of `nativella build` and `nativella deb`, gives a kit of your own. A `nativella` built from the repository needs it, because it refuses the release's kit, which matches the release's code only. `castor nativella:build` writes one to `dist/nativella-link-kit-linux-x86_64/`, next to `dist/nativella` (see [Use it](custom-php.md#use-it)).

## `locales`

The languages the application formats in, by their code: `fr`, `en`. On Linux, `nativella build` and `nativella deb` keep only the data of these languages, which makes the executable about 19 MB smaller (see [Smaller executables](smaller-executables.md)).

```json title="composer.json"
"locales": ["fr", "en"]
```

intl relies on ICU, which comes with a 32 MB data file. It says how each language writes numbers, dates and currencies, sorts words and names countries. Without the key, the executable carries all of it, for every language.

A language keeps all its locales: `fr` keeps `fr_FR`, `fr_CA`, `fr_BE`…, and `zh` keeps `zh_Hant_TW`. It also keeps the languages ICU takes some of its locales from: `nb` keeps `no`, and `hi` keeps `en`, for `hi_Latn`. A code is two or three lowercase letters, and `fr_FR` is refused. A language ICU has no data for stops the build.

An empty list keeps no language, only root: ICU's plain formats.

A locale whose language is not listed gives no error. ICU falls back to the default locale if that locale's language is listed, and to root if not.

With `["fr", "en"]` and `en_US` as the default locale, a `de_DE` currency reads `€1,234.50` and a `ja_JP` date is in English. With `["zh"]`, a `fr_FR` currency reads `€ 1,234.50` and a date `1970 M01 1, Thu`: the formats of root.

List every language the application formats in, and the languages of its users if it follows their locale. With Symfony, start from `enabled_locales`, keeping the language of each: `pt` for `pt_BR`.

Only the data of the locales goes. About 12.7 MB of the data stay, as every language needs them:

- the properties of the characters
- normalization
- transliteration
- the time zones
- the character sets of `UConverter`
- the dictionaries that split Chinese, Japanese or Thai text into words

Leaving intl out altogether takes about 38 MB off. On Linux x86_64, an application does it by leaving intl out of [`extensions`](#extensions). Elsewhere, it needs a [`nativella` of your own](custom-php.md), not the release `nativella`.

`ResourceBundle::getLocales('')` still lists every locale, the removed ones too. `nativella run` uses the whole data, so check the languages on the built executable.

On macOS, `nativella` links ICU's data, and so do the phone templates, with every language: `locales` changes nothing there. `nativella build` on macOS, `nativella android` and `nativella ios` print a warning when the key is set.

## The data directory

Each application gets a directory for its data, unique to the application and the user, named after its identifier:

| Platform | Data directory |
|---|---|
| Linux | `~/.local/share/<identifier>` (or `$XDG_DATA_HOME/<identifier>`) |
| macOS | `~/Library/Application Support/<identifier>` |
| Windows | `%APPDATA%\<identifier>` |

Nativella creates it at startup and prints it on the standard error output. PHP finds it in `$_SERVER['NATIVELLA_DATA_DIR']`, or with `Nativella\Runtime::dataDir()`.

The [database](database.md) and the [settings](settings.md) live there, and so do two files of Nativella's own:

| File | |
|---|---|
| `.nativella-secret` | The installation's secret, [`NATIVELLA_SECRET`](#what-php-sees). Back it up with the database: what the framework encrypted with it is unreadable without it. If a restore gone wrong leaves a file that holds no secret, Nativella sets it aside as `.nativella-secret.corrupted-<time>`, never overwrites it, and replaces it with a new secret. |
| `.nativella-cookies` | The cookies with an expiry date, which outlive the application as in a browser. Session cookies end with it. |

## Environment variables

| Variable | Effect |
|---|---|
| `NATIVELLA_DATA_DIR` | Moves the data directory, which is handy to start from a clean state while developing, or to run two copies side by side. |
| `NATIVELLA_RELOAD` | `0` stops `nativella run` from [reloading the windows](getting-started.md#reloading) when a file of the project changes. |
| `NO_AT_BRIDGE` | Nativella sets it to `1` on Linux unless it is already set, to work around a WebKitGTK crash in the accessibility bridge. It sets it for itself only, with `NATIVELLA_NO_AT_BRIDGE` to remember that it did. It gives neither variable to the [child processes](child-processes.md) and the browser it starts. See [Limitations](limitations.md#linux). |

Like PHP-FPM without `clear_env`, PHP gets the process environment in `$_SERVER`, so `APP_ENV=prod nativella run .` works as you would expect. Two variables are left out, `NATIVELLA_INTERNAL` and `NATIVELLA_WINDOW`, because only the runtime says who sent a request.

## What PHP sees

On top of the usual CGI variables, the runtime sets these in `$_SERVER`. A request from a page cannot forge them, because its headers only ever become `HTTP_*` variables. Neither can the environment the application starts with.

| Variable | Value |
|---|---|
| `NATIVELLA_DATA_DIR` | The [data directory](#the-data-directory). |
| `NATIVELLA_SECRET` | A random secret, unique to the installation, of 64 hexadecimal characters. It is created on the first launch and kept in the data directory. Sign and encrypt with it, rather than with a secret in `.env` that every user would share. |
| `NATIVELLA_PLATFORM` | `linux`, `macos`, `windows`, `android` or `ios`. |
| `NATIVELLA_VERSION` | The version of Nativella. |
| `NATIVELLA_WINDOW` | The label of the window whose page made the request. Absent for internal requests. |
| `NATIVELLA_INTERNAL` | `1` when the runtime itself sent the request, to deliver a [native event](lifecycle.md#native-events). |
| `SERVER_SOFTWARE` | `nativella` |
| `REMOTE_ADDR` | `127.0.0.1` |
| `HTTP_HOST` | `localhost`, or `php.localhost` on Windows and Android, where pages are served from `http://php.localhost/`. |

`Nativella\Runtime` reads them for you:

| Method | |
|---|---|
| `Runtime::isAvailable(): bool` | Whether PHP runs in Nativella, meaning `nativella_call()` exists. False under the [fake client](testing.md) of the tests, so guard native features with `Nativella::isNative()`, which asks the client. |
| `Runtime::dataDir(): ?string` | The data directory. |
| `Runtime::secret(): ?string` | The installation's secret. |
| `Runtime::platform(): ?string` | The platform. |
| `Runtime::isMobile(): bool` | Whether the platform is `android` or `ios`. |
| `Runtime::window(): ?string` | The label of the request's window. |
| `Runtime::isInternalRequest(): bool` | Whether the runtime sent the request. |
| `Runtime::version(): ?string` | The version of Nativella. |

Each one returns null, or false, outside Nativella.

## `php.ini`

PHP reads Nativella's php.ini, [`crates/runtime/php.ini`](../crates/runtime/php.ini), compiled into the `nativella` command, and no other. It ignores the php.ini of the machine, which belongs to another PHP, and the files `PHPRC` and `PHP_INI_SCAN_DIR` point to.

It keeps PHP's defaults, except for these:

| Setting | Value |
|---|---|
| `display_errors` | `Off`: errors go to the standard error output, the terminal of `nativella run` (logcat on Android), not into the page. A fatal error answers a 500, which PHP only does when it does not display the error. |
| `log_errors` | `On`, to that output. |
| `zend.assertions` | `-1`, as in production. |
| `output_buffering` | `4096`, as in `php.ini-production`. A `header()`, a `setcookie()` or a `session_start()` after a short output still works, and an error after it answers a 500, not a 200 with half a page. |
| `short_open_tag` | `Off`, so that `<?xml` at the top of a template is not PHP. |
| `post_max_size`, `upload_max_filesize` | `512M`, because PHP's default 2 MB is less than a phone photo. |
| `hard_timeout` | `0`, see below. |

An application changes the settings it needs with `ini_set()`, at the top of its front controller: `memory_limit`, `max_execution_time`…

`ini_set()` cannot change the settings PHP reads before the script runs, like `post_max_size` and `upload_max_filesize`. Nor can it change the ones PHP reads only when it starts, like opcache's memory size. Set both kinds in [`ini`](#ini).

To change the defaults of this table for every application, you need a [`nativella` of your own](custom-php.md#settings).

At startup, Nativella sets a few more, which depend on the machine:

| Setting | Value |
|---|---|
| `date.timezone` | The user's time zone, so that dates are local. |
| `session.save_path` | `sessions/` in the application's cache directory. |
| `opcache.revalidate_freq` | `0` under `nativella run`, so that a reloaded page runs the code that changed. |
| `sys_temp_dir`, `upload_tmp_dir`, `opcache.lockfile_path` | The application's cache directory, on phones, which have no `/tmp`. |
| `opcache.file_cache`, `opcache.file_cache_only`, `opcache.error_log` | On iOS, `.nativella-opcache/` in the directory of the [extracted](building.md#at-startup) build, which an update removes with it, `1`, and `opcache.log` in the application's cache directory, emptied at each start: opcache does not start with shared memory on an iPhone, so it keeps the compiled scripts in files. |

`max_execution_time` applies as usual, with one exception. A native call that waited more than a second for the user starts its count again, so a user may leave a [dialog](dialogs.md) open as long as they like, as `sleep()` does not count on Linux either. Quick native calls do not restart it, so a loop of them still times out.

The hard timeout is off, `hard_timeout = 0`, because PHP counts the time of the whole process and would kill it, and the application with it, two seconds after the limit.

A `nativella` linked with [the system PHP](development.md#the-php-of-the-system), in development, first reads that PHP's php.ini, which loads its extensions: `/etc/php/8.5/embed/php.ini` and `/etc/php/8.5/embed/conf.d/` on Ubuntu. Nativella's php.ini applies over it.
