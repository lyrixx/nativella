# Your own PHP

The `nativella` command in the [releases](https://github.com/lyrixx/nativella/releases) carries one PHP: PHP 8.6, with the extensions a Symfony, Laravel or Doctrine application needs (see [The PHP inside](building.md#the-php-inside)).

With the release `nativella`, an application changes some of that PHP in its `composer.json`. Anything else takes a `nativella` of your own, built from the Nativella repository:

| To | How | Needs a `nativella` of your own |
|---|---|---|
| Set a php.ini setting that `ini_set()` cannot change, like the upload limits or opcache's memory size | [`ini`](configuration.md#ini), in `composer.json` | No |
| Keep only some of ICU's languages, for an executable about 19 MB smaller (Linux only) | [`locales`](configuration.md#locales), in `composer.json` | No |
| Leave out an extension, like intl, for a [smaller executable](smaller-executables.md) (Linux x86_64) | [`extensions`](configuration.md#extensions), in `composer.json` | No |
| Add an extension, like gd or pdo_pgsql | [`EXTENSIONS`](#choose-the-php) | Yes |
| Leave out an extension on macOS or on phones | [`EXTENSIONS`](#choose-the-php) | Yes |
| Run another PHP version, like 8.4 | [`PHP_RELEASE`](#choose-the-php) | Yes |
| Compile PHP for size rather than speed | [`OPTIMIZE_FOR`](#choose-the-php) | Yes |
| Change the php.ini defaults of every application | [`crates/runtime/php.ini`](#settings) | Yes |

Any other setting needs no build and no `ini` key: the application changes it with `ini_set()`, at the top of its front controller.

On Linux x86_64, `extensions` chooses the extensions when you run `nativella build`, with no `nativella` of your own. It only leaves extensions out: adding one the release lacks takes a `nativella` of your own. On macOS and on phones, the key does nothing yet: it is on the [roadmap](limitations.md#roadmap).

The rest of this page is for the rows marked Yes: it builds that `nativella`. The executables it builds carry its PHP.

## Why a whole `nativella`

PHP is not a file next to the executable, which an application could swap. It is linked statically into the `nativella` command, and `nativella build` makes a copy of that command with the project appended. With [`extensions`](configuration.md#extensions) on Linux x86_64, it links an executable with fewer extensions instead, from the release's [link kit](configuration.md#the-link-kit), and appends the project to that one.

The extensions are compiled into PHP itself. The runtime's bindings are generated, when it compiles, from the headers of one PHP version. Another PHP means building the command again, with no code to change, because the build links whatever the PHP build contains.

## Choose the PHP

Four constants in `.castor/static-php.php` describe it:

| Constant | In the releases | |
|---|---|---|
| `PHP_RELEASE` | `8.6.0` | The PHP version, to its patch release (see [The version of PHP](development.md#the-version-of-php)). Nativella's PHP packages need 8.4 or later. |
| `PHP_RELEASE_SHA256` | The hash of `php-8.6.0.tar.xz` | The SHA-256 of the `tar.xz` archive of that version, as php.net gives it (`https://www.php.net/releases/index.php?json&version=<PHP_RELEASE>`). The build stops when the archive it downloaded has another one. |
| `EXTENSIONS` | `bcmath,ctype,…,zlib` | The extensions, separated by commas, by their names in [static-php-cli](https://static-php.dev/en/guide/extensions.html), which builds PHP and the libraries they need. |
| `OPTIMIZE_FOR` | `speed` | What the C compiler optimizes PHP and its libraries for: `speed` (`-O3`) or `size` (`-Os`, which skips the optimizations that make the code bigger). With the extensions of the releases, `size` makes the executable 6 MB smaller and PHP about 15 % slower on code that keeps the processor busy (see [Smaller executables](smaller-executables.md#2-php-compiled-for-size)). On the desktop only: the phones' PHP keeps its own flags. |

For PHP 8.4, with gd and without intl:

```php
const EXTENSIONS = 'bcmath,ctype,curl,dom,fileinfo,filter,gd,iconv,mbstring,opcache,openssl,pdo,pdo_sqlite,phar,session,simplexml,sodium,sqlite3,tokenizer,xml,xmlreader,xmlwriter,zip,zlib';

const PHP_RELEASE = '8.4.27';

const PHP_RELEASE_SHA256 = '…'; // the sha256 of php-8.4.27.tar.xz, from php.net
```

Keep what the application needs. `composer check-platform-reqs --lock --no-dev`, in its directory, lists the extensions its packages require. Then add the ones nobody declares: session, if the application has sessions; pdo_sqlite, for the [database](database.md) in the data directory.

Without intl, the executable is about 38 MB smaller, because intl carries ICU and its data, for every locale. Formatting by locale goes with it: Symfony's polyfills know English only, and Laravel's `Number` helper needs intl. [Smaller executables](smaller-executables.md#1-only-the-extensions-the-page-uses) gives the size of each extension.

If the application needs intl, you can still save about 19 MB on Linux, without building `nativella`: list its languages in [`locales`](configuration.md#locales).

## Settings

An application sets its own php.ini settings with [`ini`](configuration.md#ini), in its `composer.json`. They apply over Nativella's [`php.ini`](configuration.md#phpini), and need no `nativella` of your own.

PHP reads that file, `crates/runtime/php.ini`, compiled into the command. To change its defaults for every application your `nativella` builds, edit it before [the build](#build-it).

## Build it

On Linux, the build runs in the repository's Docker stack, which needs Docker and Castor, as in [Developing Nativella](development.md#prerequisites).

```bash
git clone https://github.com/lyrixx/nativella.git
cd nativella
git checkout v0.8.0              # the version of nativella/nativella in your composer.lock
# change the constants of .castor/static-php.php
castor static-php:build
castor nativella:build vanilla
```

`static-php:build` builds PHP as a static library, in the `static` image, Ubuntu 22.04, as for the releases, so the executables run on the same distributions, with glibc 2.35 or later. The task then does nothing until the constants change.

static-php-cli downloads the sources first, and asks the GitHub API where some are. Without a token, the API may turn it down (`403`). Give it one with `GITHUB_TOKEN=<token> castor static-php:build`. Use a [fine-grained token](https://github.com/settings/personal-access-tokens/new) with no permission, which reads public repositories only, rather than the one from `gh auth token`, which can do everything you can. Only the download gets it.

`nativella:build` builds `dist/nativella`, gathers the [third-party notices](#licenses) of what it links, then builds the standalone executable of each demo it is given into `dist/`. The vanilla demo, the smallest, checks that the new PHP starts.

On a computer with 24 threads, the first `static-php:build` takes about 7 minutes, downloads included, and the first `nativella:build` 4.

On a Mac, without Docker, the `host` context runs the same tasks with the machine's tools, as the CI's macOS runners do. It needs:

- Rust
- the Xcode command line tools
- Homebrew, which static-php-cli installs its build tools with
- PHP and Composer, which prepare the demo

```bash
castor --context=host static-php:build
castor --context=host nativella:build vanilla
```

## Use it

`dist/nativella` is a `nativella` command like the release one, with your PHP. Put it in your `PATH`, or call it by its path.

```bash
path/to/nativella/dist/nativella build notes
```

To check what a `nativella` carries, run `nativella licenses`: it starts with the PHP version, then lists the libraries it links. In the application, `PHP_VERSION` and `get_loaded_extensions()` say the same, and `phpinfo()` says everything, library versions included.

With that `nativella`, an application can use [`extensions`](configuration.md#extensions) too, on Linux x86_64, but only with the link kit of your build. `nativella build` refuses the release's kit, which matches the release's code only. `castor nativella:build` writes yours to `dist/nativella-link-kit-linux-x86_64/`, next to `dist/nativella`, and `--link-kit` gives it, as a directory or as a `.tar.xz`:

```bash
path/to/nativella/dist/nativella build notes --link-kit path/to/nativella/dist/nativella-link-kit-linux-x86_64
```

`nativella deb` takes the same option.

## Licenses

The third-party notices follow the build. `nativella:build` gathers the licenses static-php-cli writes for PHP and for each library it builds. `nativella build` writes them next to the executable, as for the releases (see [Licenses](building.md#licenses)).

An extension may bring a library under another license, which you then distribute, so check the licenses of what you add, like GMP, under the LGPL 3, for gmp. The paragraph of the notices about LGPL code knows the release libraries only: GNU libiconv, libbcmath and libmbfl.

## On phones

The phones' PHP comes from the same constants, except `OPTIMIZE_FOR`. static-php-cli builds for computers only, so Nativella builds PHP for Android and iOS itself, with options and recipes of its own, in `.castor/static-php-mobile.php` (see [PHP for the phones](development.md#php-for-the-phones)). An extension outside the release list needs its `configure` options there. Each library it brings needs a recipe, or the build stops and says which.

`castor mobile:android-template` then builds a template APK with that PHP, into `target/nativella/`. `castor mobile:ios-template` builds the iOS template apps, on a Mac. Give them to `nativella android` and `nativella ios` with `--template`. See [Mobile](mobile.md).

## What does not work

- Adding an extension at runtime does not work, neither with `extension=` in a `php.ini` nor with `dl()`. The executable exports no PHP symbol for an extension to link against, because everything is compiled in.
- There is no PHP per application. Each `nativella` command builds with its own PHP only. On Linux x86_64, an application leaves some of its extensions out with [`extensions`](configuration.md#extensions), but cannot add one. On macOS and on phones, letting an application pick its extensions is on the [roadmap](limitations.md#roadmap).
