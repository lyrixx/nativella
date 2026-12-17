# Developing Nativella

The repository comes with a Docker stack, driven by [Castor](https://castor.jolicode.com) and based on [jolicode/docker-starter](https://github.com/jolicode/docker-starter). It builds and tests everything without installing PHP, Composer or Rust on your machine, and serves the website and the demos in a browser. The CI runs the same tasks.

Only the desktop application itself runs on your machine by default, because a window needs your display. Without Docker, the [host context](#contexts) runs the tasks with your machine's tools, as the CI's macOS runners do.

None of this is needed to use Nativella, since the `nativella` command [builds a project](building.md) on its own.

## Prerequisites

- [Docker](https://docs.docker.com/engine/install/), with Compose v2.
- [Castor](https://castor.jolicode.com/getting-started/installation/) 1.9 or later.
- Optionally, [mkcert](https://github.com/FiloSottile/mkcert#installation), for HTTPS certificates that your browser trusts (run `mkcert -install` once). Without it, the certificates are self-signed.
- To run the desktop application on your machine: Rust and the [system packages](#on-your-machine). Without them, `--docker` runs it in a container (see [below](#the-desktop-application)).

Castor completes its tasks in bash, zsh and fish:

```bash
castor completion | sudo tee /etc/bash_completion.d/castor
```

## The stack

| Service | What |
|---|---|
| `builder` | PHP 8.6 and Composer. A second PHP, the `php8.5` command (CLI only, without libphp), with the extensions the test suites need: it runs the test suites that need a dependency PHP 8.6 is too new for, Laravel 12. `php` stays 8.6, and `php_previous_version` in `castor.php`, next to `php_version`, sets the version of the other one. The Rust toolchain, at the version its Dockerfile pins (`RUST_VERSION`), with Clippy and rustfmt. `libphp8.6-embed` and its headers, clang, WebKitGTK 4.1 and the other Tauri libraries. Every command runs there. |
| `android` | The builder, plus a JDK, the Android SDK with an NDK, Rust's Android target and the Tauri command at version `TAURI_CLI_VERSION` (`.castor/mobile.php`). It builds the template APK of `castor mobile:android`. It is a few gigabytes and x86_64 only, so `castor docker:build` leaves it out, and the Android build builds it. |
| `static` | Ubuntu 22.04, with Rust and the Tauri libraries but no PHP. It builds the [static PHP](#static-php) and the executables linked against it, for an old glibc. `castor docker:build` leaves it out, `castor static-php:build` builds it. |
| `frontend` | nginx and PHP-FPM, for the website and each demo in a browser. |
| `router` | Traefik, for the domains and HTTPS. |

The containers run with your user ID, on the repository mounted in `/var/www`. Their home directory is `.home/` (ignored by Git), where the Composer and cargo caches survive.

The builder compiles the crates into its own target directory, `target/docker/`. It links the image's libphp and the host links its own, so the two builds must not share one.

### Domains

Point the domains at your machine, once:

```bash
echo '127.0.0.1 nativella.test www.nativella.test symfony.nativella.test laravel.nativella.test vanilla.nativella.test' | sudo tee -a /etc/hosts
```

| URL | What |
|---|---|
| `https://nativella.test`, `https://www.nativella.test` | The website: `website/dist/`, built by `castor website:build`. |
| `https://<demo>.nativella.test` | `demos/<demo>/public`, through PHP-FPM. A new demo gets its domain without any configuration (add it to `/etc/hosts`). |

In a browser, the demos run without the native features, as there is no window to drive and no `app.booted` event. That is why `castor migrate` migrates their databases.

The router listens on ports 80, 443 and 8080 (the Traefik dashboard, without a password). It listens on `127.0.0.1` only, so the stack is not reachable from the network.

If another project uses these ports, set `PROJECT_HTTP_PORT`, `PROJECT_HTTPS_PORT` or `PROJECT_ADMIN_PORT`. Set them before `castor start`, and again for the tasks that reach the router (`castor about`, `castor docker:ports`, `castor qa:frontend`).

### Git worktrees

In a [git worktree](https://git-scm.com/docs/git-worktree), the stack is isolated from the others. Its project name, volumes and networks get the worktree's name, and its ports are derived from it. `castor docker:ports` shows them.

## Daily tasks

```bash
castor start        # builds the images, installs, builds the website, migrates, starts the stack
castor stop         # stops the stack
castor about        # the URLs
castor open         # the website, in your browser
castor ps           # the containers, and their state
castor logs         # the logs of the stack (--service=frontend, --profiles=…)
castor update       # composer update in every project (--with-tools: the QA tools too)
castor destroy      # removes the containers, the volumes and the networks (-f: without asking)
castor              # every task
```

`castor docker:generate-certificates` writes the router's certificates, with mkcert when it is there. `castor start` does it when they are missing, and `-f` writes them again. `castor docker:build --service=<service>` builds one image.

`REGISTRY` names a registry whose build cache the images build from, and that `castor docker:push` pushes the cache to. It is unset by default, and the CI sets it to `ghcr.io/lyrixx/nativella`.

`castor start` runs, in order:

1. `castor docker:build`: the images (the first build takes a while, because WebKitGTK and Rust are big).
2. `castor install`: `composer install` in every project, then the QA tools, and Zensical in `tools/zensical/.venv`. A Laravel project without a `.env` gets one from `.env.example`, with a key.
3. `castor website:build`: the landing page in `website/dist/`, and the documentation in `website/dist/docs/`.
4. `castor migrate`: the demo databases, for the frontend.
5. `castor docker:up`: the router and the frontend.

The projects are the directories of `packages/*` and `demos/*`, and `website/`, that have a `composer.json`. The tasks find them at each run. The demos are the directories of `demos/*` with a `public/index.php`.

### Commands in the builder

```bash
castor builder                                                  # a shell, in /var/www
castor builder -- composer require foo/bar -d demos/symfony
castor builder -- bash -c 'cd demos/symfony && bin/console about'
castor builder --service=static -- rustc --version              # in the static image
```

`castor builder` starts in `/var/www`, the repository root. Use `-d` with Composer, or `cd` in the shell, to work in a project.

## Quality

```bash
castor qa                    # everything but the frontend, fixing the coding standards
castor qa --dry-run          # the same, reporting only: what the CI checks
```

| Task | What |
|---|---|
| `castor qa:versions [--tag=vX.Y.Z]` | The version of the workspace, in the root `Cargo.toml`, against every file that repeats it: `Cargo.lock`, `crates/nativella/tauri.conf.json`, the constraints, branch aliases and path repositories of the packages' and demos' `composer.json`. With `--tag`, against a release tag too. It also checks that the Composer the workflows install is the builder's. |
| `castor qa:cs [--dry-run]` | [PHP CS Fixer](https://cs.symfony.com), Symfony style (`.php-cs-fixer.php`), on the `src/` and `tests/` of the packages and demos, the website and the Castor tasks. |
| `castor qa:twig-cs [--dry-run]` | [Twig CS Fixer](https://github.com/VincentLanglet/Twig-CS-Fixer) (`.twig-cs-fixer.php`), on each project's `templates/`. |
| `castor qa:phpstan [--project=demos/symfony]` | [PHPStan](https://phpstan.org), level 8, on the Castor tasks and on each project. |
| `castor qa:phpunit [--project=demos/symfony]` | Each project's test suite, with PHPUnit, or `php artisan test` for a Laravel application. |
| `castor qa:phpunit-lowest` | The packages' test suites, with the lowest versions of their dependencies that their constraints allow, in a copy of `packages/`, `target/lowest/packages/`, so their `vendor/` stays as it is. They run once, on the builder's PHP, 8.6, not the lowest one they allow. The Laravel package (`packages/laravel`, which allows Laravel 12 and 13) is the exception: it runs twice (`lowest_runs()` in `.castor/qa.php`), with Laravel 12 on PHP 8.5, and with Laravel 13 from 13.44, on PHP 8.6. Laravel 12 does not support PHP 8.6 (it calls `spl_object_hash()`, deprecated in 8.6, and the deprecation message fails the tests that run in a process of their own), and 13.44 is the first Laravel 13 that does. |
| `castor qa:rust` | `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked`, on the workspace. They fail on a `Cargo.lock` that does not match the manifests. |
| `castor qa:rust-audit` | The crates of `Cargo.lock` against the [RustSec](https://rustsec.org) advisories, with cargo-audit. A vulnerability fails it; a crate without a maintainer is only reported. `CARGO_AUDIT_IGNORED`, in `.castor/qa.php`, lists the advisories it ignores, and why. |
| `castor qa:security-audit` | `composer audit` in each project. |
| `castor qa:outdated` | The pinned PHP (`PHP_RELEASE`), Rust (`RUST_VERSION`), SQLite (`SQLITE_RELEASE`) and static-php-cli (`SPC_VERSION`) against the latest PHP 8.6, the latest stable Rust, the latest SQLite and the latest static-php-cli. `castor qa` does not run it, as it fails without any change to the repository. |
| `castor qa:frontend` | The website and each demo through the router, as a browser does, without the native features. Run `castor start` first. |

A task installs a project it checks, or a demo it runs, when it is not installed yet. It also builds the static PHP that `--static` links. So on a fresh clone, `castor qa` checks every project.

PHPStan runs from each project's directory, to find its classes through its own `vendor/`, because the projects share neither their dependencies nor their namespaces (each demo has an `App\`).

A project without a PHPStan configuration is analysed with `tools/phpstan/project.neon`, over its PSR-4 directories. One that needs more (an extension, a baseline) adds a `phpstan.dist.neon`:

```neon
includes:
    - ../../tools/phpstan/project.neon

parameters:
    paths:
        - src
        - tests
```

The QA tools live in `tools/<tool>/`, each with its own `composer.json`. `castor qa:install` installs them, and `castor qa:update` updates them. `castor qa:install` installs Zensical too, in `tools/zensical/.venv`, with the versions in `tools/zensical/requirements.txt`.

Each Zensical requirement is pinned with the SHA-256 of its files, which pip checks. Dependabot upgrades them, and the file tells how to do it by hand.

The tools that are not Composer packages are downloaded by the task that needs them, at a pinned version, and checked against a SHA-256 kept next to that version:

- cargo-audit, in `tools/cargo-audit/bin/` (`.castor/qa.php`);
- cargo-about, in `tools/cargo-about/bin/` (`.castor/notices.php`);
- the Tauri command, in `tools/tauri-cli/bin/`;
- the Gradle of the Android template.

For the last two, `TAURI_CLI_VERSION` and `GRADLE_SHA256` are in `.castor/mobile.php`.

## The desktop application

```bash
castor nativella:run symfony --static            # on your machine, with cargo
castor nativella:run symfony --static --docker   # in a container
```

`nativella:run` builds and runs the `nativella` command on a demo (`cargo run -p nativella -- run demos/<demo>`). It installs the demo first if needed.

`--static` links the [static PHP](#static-php), as the releases do. `castor static-php:build` builds it, and the task does so first if needed. Without `--static`, the tasks link [the system PHP](#the-php-of-the-system).

### On your machine

You need a stable Rust ([rustup](https://rustup.rs)), 1.95 or later, and the libraries Tauri builds against. The images have the Rust version their Dockerfile pins (`RUST_VERSION`), the one the CI builds with. On Ubuntu 26.04:

```bash
sudo apt install libclang-dev libwebkit2gtk-4.1-dev libxdo-dev librsvg2-dev libayatana-appindicator3-1
```

| Package | What for |
|---|---|
| `libclang-dev` | The PHP bindings are generated with clang (bindgen, through ext-php-rs). |
| `libwebkit2gtk-4.1-dev` | WebKitGTK, the windows' webview. |
| `libxdo-dev`, `librsvg2-dev` | Libraries Tauri needs on Linux. |
| `libayatana-appindicator3-1` | The Symfony demo's [tray](tray.md) icon. |

> [!TIP]
> Without `libclang-dev`, bindgen misses clang's builtin headers (`stddef.h` not found). Pointing it at an extracted `libclang-common-21-dev` works too:
> `BINDGEN_EXTRA_CLANG_ARGS="-isystem …/usr/lib/llvm-21/lib/clang/21/include"`.

### In a container

`--docker` runs it in a container on your display. The container is the builder, or the `static` image with `--static`.

The container gets the Wayland socket, the session D-Bus (notifications, tray) and the X11 socket, through your session's runtime directory (`XDG_RUNTIME_DIR`). It runs without Docker's AppArmor profile, which the session bus refuses (see `infrastructure/docker/docker-compose.desktop.yml`). The application's data directory is then in `.home/.local/share/`.

### Smoke tests

```bash
castor nativella:smoke [symfony] [--static]
```

This sends requests to each demo through the runtime, without any window (`cargo run -p nativella-runtime --example request`). The requests are the `app.booted` event, which migrates the database, then the home page.

Each demo gets an empty data directory (`NATIVELLA_DATA_DIR`), under `.home/.local/share/nativella-smoke/`.

### Standalone executables

```bash
castor nativella:build [symfony]
castor nativella:package
```

`nativella:build` builds `dist/nativella`, then each demo's standalone executable (`dist/symfony`…), or on macOS its app (`dist/symfony.app`), in release mode.

Each demo ships staged for production in `target/nativella/stage/`, without its dev dependencies and in the production environment. The builder stages it, as it has PHP and Composer.

cargo runs in the `static` image, and the executables link the static PHP below and carry it, as the releases do. With `--no-static`, cargo runs in the builder, and they link [the system PHP](#the-php-of-the-system) instead.

`nativella:package` copies the executables to `release/`, named after the platform, with their checksums, as the releases publish them. It copies the apps of macOS as the `.tar.gz` their [updates](updates.md#apps-of-macos) take.

On Linux, `nativella:package` refuses an executable that needs a glibc or a libstdc++ newer than Ubuntu 22.04's. That means one built with `--no-static` or outside the `static` image.

```bash
castor nativella:macos-app [symfony]            # on a Mac
```

`nativella:macos-app` makes the app of a demo (vanilla by default) into `target/nativella/<demo>.app`. It uses the workspace's `nativella`, in debug mode and against the static PHP.

The task checks the app's signature as macOS checks an app before it opens it (`codesign --verify --deep --strict`), opens it as Finder does, and waits for PHP to answer a page. Then it quits the app, and fails if PHP answered none. The app's output lands in `target/nativella/<demo>.log`.

Before building, `nativella:build` gathers the platform's [third-party notices](building.md#licenses) into `target/nativella/notices/` (`.castor/notices.php`). They hold:

- the licenses static-php-cli dumped when it built PHP;
- those of what php-src bundles;
- those of the target's Rust crates, read from their sources by [cargo-about](https://github.com/EmbarkStudios/cargo-about).

The task downloads cargo-about into `tools/cargo-about/bin/`, and checks it against the SHA-256 in `.castor/notices.php`. `tools/cargo-about/about.toml` lists the licenses a crate may have, and any other one fails the build.

`NATIVELLA_NOTICES` hands the notices to the crate's build, which compresses them into the executable. `nativella build` writes them to `dist/THIRD_PARTY_NOTICES.txt`, and `nativella:package` to `release/THIRD_PARTY_NOTICES-<platform>.txt`.

`mobile:android-template` does the same for the template APK, with the Java libraries Gradle resolves, and puts the notices in its assets.

### Static PHP

```bash
castor static-php:build
```

This builds PHP as a static library with [static-php-cli](https://github.com/crazywhalecc/static-php-cli), with the embed SAPI and the extensions listed in `.castor/static-php.php`, into `static-php/buildroot/` (ignored by Git).

The build takes about 5 minutes. After that, it does nothing until one of these changes: the PHP version, the SQLite version or its options, the extensions, the options of the build (`BUILD_OPTIONS`, `OPTIMIZE_FOR`), static-php-cli or the glibc. `--force` builds it again anyway.

The task downloads static-php-cli from its release, and checks it against the SHA-256 in `SPC_SHA256`, next to its version.

On Linux, it builds in the `static` image, which the task builds first: Ubuntu 22.04, with Rust and the Tauri libraries but no PHP.

An executable needs the glibc it was built with, or a newer one. Built on Debian 13, like the builder, it would need glibc 2.41, which not even Ubuntu 24.04 has. Built in that image, it runs on Ubuntu 22.04 and later, Debian 12 and later.

static-php-cli builds PHP there with gcc rather than zig, its default. gcc builds PHP against that glibc, as WebKitGTK is linked against it too, and for the architecture's baseline. Built for the build machine's processor, PHP would stop with an illegal instruction on an older one.

gcc also builds intl and ICU, which are C++, against the libstdc++ that WebKitGTK loads too. zig would build them against a libc++ of its own, which cargo's linker does not have.

On Linux, with intl in `EXTENSIONS`, `static-php:build` also copies ICU's data file (32 MB) into `static-php/buildroot/icu/`, with the empty stub library that ICU builds in place of `libicudata.a`.

`nativella:build` links that stub (`NATIVELLA_ICU_STUB_DIR`), so the `nativella` command links ICU without its data. It then appends the data file to `dist/nativella` with `nativella attach-icu-data`, an internal command that only this task uses, and that the usage leaves out.

`nativella build` and `nativella deb` copy that executable, then the data, whole or with only the languages of [`locales`](configuration.md#locales), then the project. At startup, the application maps the data in memory and hands it to ICU before PHP starts: it never extracts it to disk. The application's process takes as much memory as with the data linked: on a page that uses intl, 117 MiB against 116 MiB.

The other builds link `libicudata.a`, as macOS and the phone templates do.

`nativella:build` links the static PHP, and so does `--static` on `nativella:run`, `nativella:smoke` and `qa:rust`, in the `static` image too, in a target directory of its own (`target/docker-static/`, `target/static/` on the host). The executables then need no PHP on the machine. That is how macOS gets a PHP, which Homebrew does not ship as a library.

The static PHP reads only Nativella's php.ini, `crates/runtime/php.ini`, compiled into the runtime. It does not read the `/usr/local/etc/php/php.ini` that static-php-cli builds it to look for, which on users' machines belongs to another PHP.

An embed-only PHP has no `php` binary for ext-php-rs to ask `php -i`, so the stand-in `mobile/php/php` describes it from its headers, as it does for the phones' PHP.

The tasks give cargo that PHP through its environment. A cargo command run by hand, in the `static` image, needs the same (`static_php\environment()`, in `.castor/static-php.php`):

| Variable | Value |
|---|---|
| `NATIVELLA_PHP_DIR` | The buildroot, `static-php/buildroot`, which the stand-in reads. |
| `NATIVELLA_PHP_LIB_DIR` | Its `lib/`: the runtime links every static library there. |
| `PHP` | `mobile/php/php`, the stand-in. |
| `PHP_CONFIG` | The buildroot's `bin/php-config`. |
| `CARGO_TARGET_DIR` | `target/docker-static`, or `target/static` on the host, apart from the builds that link the system PHP. |

#### The libraries PHP links

`PHP_RELEASE` pins PHP, `SPC_VERSION` pins static-php-cli and `SQLITE_RELEASE` pins [SQLite](#the-version-of-sqlite). static-php-cli downloads the latest release of the other libraries PHP links (OpenSSL, curl, ICU, libxml2…) into `static-php/downloads/`, and keeps what it downloaded.

The stamp of a build, `buildroot/.nativella-build`, records the archive of each library and its hash. The [third-party notices](building.md#licenses) name them.

A build never downloads a library again by itself, so a `static-php/downloads/` kept for months builds old ones. `--update-libraries` downloads them again, and builds PHP again only if one changed. These tasks take it:

- `static-php:build`
- `static-php:android`
- `static-php:ios`
- `mobile:android-template`
- `mobile:ios-template`

The CI passes it on `main` and for a release, never on a pull request, which builds with what the cache of `main` holds.

#### The version of PHP

`PHP_RELEASE`, in `.castor/static-php.php`, pins the PHP version, to its patch release, for the desktop and the phones, on every machine and in every CI job. `PHP_RELEASE_SHA256`, next to it, is the SHA-256 of its archive, `php-<version>.tar.xz`, which the download is checked against.

Each buildroot's stamp holds the version. When it changes, each platform builds the new PHP, whatever its [cache](#caches) holds.

Moving to a new PHP release, security releases above all, is a change of these two lines, in a pull request of its own. Its workflows build the new PHP on Linux, macOS, Android and iOS.

php.net gives the latest release of a branch and the SHA-256 of its archives: `https://www.php.net/releases/index.php?json&version=8.6`. static-php-cli downloads the release from there, into `static-php/downloads/`, and again when the version changes.

`castor qa:outdated` fails when php.net has a newer 8.6 release, and `php.yml` runs it every week.

#### The version of SQLite

static-php-cli takes SQLite in its latest release, as the other libraries. `SQLITE_RELEASE`, in `.castor/static-php.php`, pins it instead, for the desktop and the phones.

The tasks hand static-php-cli the URL of that version's archive on sqlite.org, `sqlite-autoconf-<version>.tar.gz`, in the directory of `SQLITE_RELEASE_YEAR`. They check the download against `SQLITE_RELEASE_SHA3_256`.

Each buildroot's stamp holds the version. When it changes, each platform builds PHP again.

Moving to a new SQLite release is a change of these three constants, in a pull request of its own. <https://www.sqlite.org/download.html> gives the version, the year and the SHA3-256 of the archive. `castor qa:outdated` fails when sqlite.org has a newer release.

Since SQLite 3.49, the `configure` script of that archive no longer enables FTS4, FTS5, R-Tree and Geopoly by itself, and static-php-cli does not ask for them.

`static-php:build` extracts the source before static-php-cli builds it, and makes the script enable those extensions (`SQLITE_OPTIONS`). The phones have a recipe of their own, with the same options.

### PHP for the phones

```bash
castor static-php:android [--abi=x86_64]
castor static-php:ios                           # on a Mac
```

This builds the same PHP for phones: PHP 8.6, embed SAPI, without thread safety, with the extensions of `EXTENSIONS` in `.castor/static-php.php`, the same list as the desktop.

static-php-cli has no support for Android or iOS. It downloads the sources into `static-php/downloads/` (the desktop's sources when both build on the same machine), and `.castor/static-php-mobile.php` cross compiles them with recipes of its own, which build each library with the features static-php-cli gives it on the desktop. One exception: on the desktop, libxml2 and libzip link liblzma, for xz compression, and the phones do without it.

An extension added to `EXTENSIONS` needs its `configure` options in `CONFIGURE`, in `.castor/static-php-mobile.php`, or the build stops and says so. A new library needs a recipe in `build_library()`, in the same file.

The licenses of PHP and its libraries land in the buildroot's `license/`, which static-php-cli dumps from their sources, as for the desktop. The template's [third-party notices](building.md#licenses) come from there.

`static-php:android` builds in the `android` image, which it builds first. It uses the NDK's clang, for the template's API level (the `minSdkVersion` of `crates/nativella/tauri.android.conf.json`). The output goes into `static-php/android-arm64/buildroot/`, or `android-x86_64/` for emulators on x86_64 computers. It takes a few minutes, starting with ICU and OpenSSL.

`static-php:ios` builds on the Mac itself, with Xcode, CMake and pkg-config, for Tauri's default iOS version (15.0). The output goes into `static-php/ios-arm64/` and `static-php/ios-simulator-arm64/`.

`mobile:android-template` and `mobile:ios` build what they need first.

Each buildroot has a stamp, like the desktop's. The build starts again only when one of these changes:

- static-php-cli
- the PHP version
- the SQLite version or its options
- the extensions
- the NDK or Xcode
- `.castor/static-php-mobile.php`

`--force` starts it again anyway, and `--update-libraries` when [a library](#the-libraries-php-links) has a newer release. The sources are extracted in the `source/` next to the buildroot, which a successful build removes.

### The PHP of the system

Without `--static`, `nativella:run`, `nativella:smoke` and `qa:rust` link the system PHP dynamically, and so does `nativella:build` with `--no-static`. In the builder, that is the `libphp` of its image (Debian 13). On your machine, it is your distribution's.

There is nothing to build first, which suits the checks: the CI's Linux jobs run `qa:rust` and `nativella:smoke` this way, and the static PHP in a job of its own.

The executables need that PHP on the machine that runs them (`libphp`, its extensions and its `php.ini`), and a glibc as recent as the one they were built with, so they are for development only. On your machine, the tasks first check that the system PHP is there, and say what is missing.

On your machine, on Ubuntu 26.04, besides the [Tauri packages](#on-your-machine):

```bash
sudo apt install libphp8.5-embed php8.5-dev php8.5-cli php8.5-sqlite3
```

| Package | What for |
|---|---|
| `libphp8.5-embed` | PHP as a shared library (`libphp.so`), with the embed SAPI. |
| `php8.5-dev` | The PHP headers, to compile the runtime against them. |
| `php8.5-cli` | `php -i`, which ext-php-rs reads to generate its bindings. Keep it on the same version as the embedded PHP. |
| `php8.5-sqlite3` | SQLite and `pdo_sqlite`, for the [database](database.md). |

Add the extensions an application needs: `php8.5-mbstring`, `php8.5-xml`, `php8.5-intl`… Debian enables an extension for every SAPI, including the embedded one, so they show up in `/etc/php/8.5/embed/conf.d/`, next to its `php.ini`.

`cargo install --locked --path crates/nativella` then installs a `nativella` command linked against this PHP, in `~/.cargo/bin`.

### Android and iOS

```bash
castor mobile:android-template [--release]       # target/nativella/android-template-*.apk
castor mobile:android symfony [--release]        # the template, then the APK of the demo
castor mobile:android-emulator symfony           # after mobile:android, with adb
castor mobile:android symfony --abi=x86_64       # the same for x86_64, which emulators run natively
castor mobile:android-emulator symfony --abi=x86_64
castor mobile:ios-template [--device]            # on a Mac: target/nativella/ios-template-*.zip
castor mobile:ios symfony [--template=<zip>]     # the template, then the app of the demo
castor mobile:ios-simulator symfony              # on a Mac, after mobile:ios
```

`mobile:android-template` builds the `android` image, then [PHP for Android](#php-for-the-phones) and, in that image, the template APK that `nativella android` makes applications from. It lands in `target/nativella/`.

`mobile:android` builds the template, then makes the demo's APK from it in the builder, in `target/nativella/android/`. With `--abi=x86_64`, both build for x86_64 instead of arm64, for emulators on x86_64 computers, which then run them without ARM translation. Their files end with `-x86_64`.

`mobile:android-emulator` installs the APK on the emulator, or the phone, that `adb` sees, on your machine.

`mobile:ios-template` builds PHP for iOS, then a template app that `nativella ios` makes apps from, for the simulator or for devices (`--device`), debug or release (`--release`). It runs on the Mac itself, and needs Xcode and XcodeGen. The template lands in `target/nativella/`.

`mobile:ios` builds the simulator template, then makes the demo's app from it in the builder, in `target/nativella/ios/`. With `--template`, it takes a template built beforehand, and runs anywhere.

`mobile:ios-simulator` checks the app's signature, then opens it in a simulator, which it boots first if needed.

`mobile:android-emulator` and `mobile:ios-simulator` both open the app and wait for PHP to answer a page, and fail if it does not. The screenshot and the app's output land in `target/nativella/`. See [Mobile](mobile.md#what-is-tested).

| Option | Of | What |
|---|---|---|
| `--output=<path>` | `mobile:android-template`, `mobile:ios-template` | Copies the template there, with its third-party notices and their checksums next to it, as the Release workflow does. |
| `--screenshot=<path>` | `mobile:android-emulator`, `mobile:ios-simulator` | Where the screenshot goes. |
| `--wait=<seconds>` | `mobile:android-emulator`, `mobile:ios-simulator` | The time PHP has to answer a page, 120 by default. |
| `--apk=<path>`, `--app=<path>` | `mobile:android-emulator`, `mobile:ios-simulator` | An APK, or an app, made beforehand, instead of the last one `mobile:android` or `mobile:ios` made. |

When `adb` sees several devices, `ANDROID_SERIAL` picks the one `mobile:android-emulator` installs on.

The templates build with the Tauri command at version `TAURI_CLI_VERSION`, in `.castor/mobile.php`, which also holds the SHA-256 of the command's archives. The `android` image installs it, and `castor mobile:tauri-cli` installs it on your machine, into `tools/tauri-cli/bin/`.

The command goes with the `tauri` crate of the same minor version. When Dependabot moves the crate to a newer minor version, `mobile:android-template` and `mobile:ios-template` stop and say so, until `TAURI_CLI_VERSION` follows.

## Contexts

The tasks run in the `default` context. The workflows use `--context=ci` (through `CASTOR_CONTEXT=ci`), which is the same stack without colors in the Compose output.

```bash
castor --context=ci qa --dry-run
```

The `host` context runs on your machine what the others run in the builder (Composer, PHP, cargo, static-php-cli), with your machine's tools. The CI's macOS runners, which have no Docker, use it. So can you, without Docker:

```bash
castor --context=host install
castor --context=host static-php:build
castor --context=host qa:rust --static
```

The paths the commands see are then those of the repository on your machine, not `/var/www`. Tasks get them from `builder_path()` (`.castor/docker.php`).

There is no `test` context: each test suite sets its own environment (`phpunit.xml`).

## Documentation

The documents of `docs/` read on GitHub as they are, and `castor website:build` turns them into the website's documentation, with [Zensical](https://zensical.org).

A new document goes in the list of `docs/README.md`, which is the navigation. The build fails on a document left out of it, and on a link to a page, a section or a file that does not exist.

[`website/README.md`](../website/README.md) tells what Zensical understands on top of Markdown.

## Split repositories

Each package of `packages/` has a read-only repository of its own, which Composer can install it from. The `gitsplit.yml` workflow pushes each one's history there with [docker-gitsplit](https://github.com/jderusse/docker-gitsplit), on each push to `main` and each `v*` tag. It splits `main` and the release tags: `vX.Y.Z`, with an optional `-alphaN`, `-betaN` or `-rcN`.

Changes, issues and pull requests go to this repository.

A tag starts `gitsplit.yml` and `release.yml` together, and the split is the faster one. So Packagist has the packages of a release before the release has its executables, and keeps them if the Release workflow fails: run that workflow again on the tag until the release is published.

| Directory | Package | Repository |
|---|---|---|
| `packages/nativella` | `nativella/nativella` | [lyrixx/nativella-php](https://github.com/lyrixx/nativella-php) |
| `packages/symfony` | `nativella/symfony-bundle` | [lyrixx/nativella-symfony-bundle](https://github.com/lyrixx/nativella-symfony-bundle) |
| `packages/laravel` | `nativella/laravel` | [lyrixx/nativella-laravel](https://github.com/lyrixx/nativella-laravel) |

A new package needs:

- its entry in `.gitsplit.yml`;
- a `LICENSE`, a `README.md` and a `.gitattributes`, like the others;
- its repository, created empty, without issues, pull requests, projects, wiki or Actions.

Then run the workflow by hand. The workflow pushes with the `GH_TOKEN_SUBSPLIT` secret, a fine-grained token with read and write access to the contents of these repositories only.

A split is the package's directory as it is here. So the `composer.json` of the bundle and of the Laravel package keep what they need in this repository: a path repository to `../nativella`, for the tests to run against the `nativella/nativella` of the same commit, and `"minimum-stability": "dev"`.

Composer reads both in the project it installs only, never in its dependencies. An application that requires a package gets `nativella/nativella` from Packagist, at a stable version.

Only someone who clones a split and runs `composer install` in it meets them: Composer looks for `../nativella`, which is not there. Work on the packages in this repository.

## Continuous integration

The workflows in `.github/workflows/` run Castor tasks in the same stack. On a pull request, each one runs only on the changes that can break it, listed in the `paths` of its `pull_request` trigger. A new directory, or a new file at the repository root, goes in the `paths` of the workflows it can break, or they skip it.

No check is required to merge into `main`, so a skipped workflow blocks nothing.

On `main`, they all run on every push, whatever the paths, except `cache.yml`, which keeps its paths, and `release.yml`. That way `main` catches a path missing from a filter, and pull requests that break only together, before a release is tagged from it.

One exception: a push to `main` that changes only the website (`website/**`), the documentation (`docs/**`) or Markdown (`**.md`) does not start these workflows:

- `rust.yml`
- `static.yml`
- `macos.yml`
- `mobile.yml`
- `ios.yml`

Such a push cannot break them, and they already ran on the previous push of code. The website's Composer files (`website/composer.*`) are not content: a change to them still starts `rust.yml`, `static.yml` and `macos.yml`, because `castor install` installs the website too.

`main` also saves the [caches](#caches) every run restores. The weekly runs ignore the `paths` too.

| Workflow | When | What |
|---|---|---|
| `php.yml` | Changes to the projects (`demos/`, `packages/`, `website/`), `tools/`, the check configurations, the Castor tasks or the Docker stack, but not to the documentation alone (Markdown, `website/zensical.yml`, `website/docs-theme/`, `tools/zensical/`); weekly, for the new advisories and the new releases of PHP, Rust, SQLite and static-php-cli; manually | `castor start`, the PHP checks and tests, the frontend over HTTPS (`castor qa:frontend`). Weekly only, `castor qa:outdated`, which fails when the pinned PHP, Rust, SQLite or static-php-cli is behind. |
| `rust.yml` | Changes to the crates (`crates/`, `Cargo.*`), `demos/`, `packages/`, the Castor tasks or the Docker stack, but not to the documentation or the projects' tests alone; weekly; manually | `castor qa:versions` first, then `castor qa:rust` and `castor nativella:smoke`, in the builder. Weekly and by hand, `castor qa:rust-audit`, once the build is saved: a new advisory is no fault of a pull request. |
| `static.yml` | The same changes as `rust.yml`, and `mobile/php/php`; weekly; manually | The static PHP on Linux, in the `static` image: `castor nativella:smoke --static`, then, except on a pull request, `castor nativella:build` and `castor nativella:package`, as the release does (see below). |
| `macos.yml` | Changes to the crates (`crates/`, `Cargo.*`), `mobile/php/php` or the Castor tasks, but not to Markdown alone; weekly; manually | `castor qa:rust --static`, `castor nativella:smoke --static` and `castor nativella:macos-app vanilla` on macOS (arm64, the host context, with the static PHP): the app's output is an artifact. |
| `dockerfile.yml` | Changes to `infrastructure/docker/` | hadolint on the Dockerfile. |
| `website.yml` | Changes to `website/`, `docs/`, `tools/zensical/`, the Castor tasks, the root `Cargo.toml`, whose version the landing page shows, or the repository files the documentation links to; manually | `castor website:build`, in the host context, with the runner's PHP and Python, so there is no image to build. It fails on a broken link. From `main` only, it deploys `website/dist/` to GitHub Pages: the landing page, and the documentation under `docs/`. A new run of a pull request cancels the one before it; a deployment is never cancelled halfway. Pages must be set to "GitHub Actions" in the repository settings. |
| `mobile.yml` | Changes to the crates (`crates/`, `Cargo.*`), `mobile/`, `packages/`, `demos/symfony/`, `tools/cargo-about/`, the Castor tasks or the Docker stack, but not to Markdown alone; manually | `castor mobile:android symfony`: PHP for Android, cached, the template APK, then the demo's APK, as an artifact. Then `castor mobile:android-emulator symfony`, in an Android 16 emulator (x86_64, with KVM). The screenshot and the app's output are artifacts too. |
| `ios.yml` | The same changes as `mobile.yml`; manually | Experimental, in three jobs. First, `castor static-php:ios`, cached, and `castor mobile:ios-template` on macOS, for the simulator template app. Then `castor mobile:ios symfony --template=…` on Linux, which makes the demo's app from it, as an artifact. Then `castor mobile:ios-simulator symfony` on macOS again. The screenshot and the app's output are artifacts too. Each job has `continue-on-error`, so a failing job does not fail the run. A job that never gets a runner still does, and macOS runners are often short. In a workflow of their own, the iOS jobs no longer turn `mobile.yml`, the Android workflow, red when that happens. |
| `release.yml` | `v*` tags, manually | `castor qa:versions` first, with `--tag` for a tag, which must be the version of the workspace. Then `castor qa:security-audit`. Then the builds. `castor nativella:build` and `castor nativella:package` make the Linux x86_64 executables, in the `static` image, and the macOS arm64 ones. `castor mobile:android-template --release` makes PHP for Android and the template APK, in the `android` image. `castor mobile:ios-template --release`, with and without `--device`, makes PHP for iOS and the template apps, on macOS. The files go to artifacts and, for a `v*` tag only, to the GitHub release, with their checksums, their third-party notices and an [attestation](installation.md#checking-the-download) of their provenance. The release is a pre-release when the tag has a suffix (`-alphaN`, `-betaN`, `-rcN`). It is immutable once published, so the workflow creates it as a draft, uploads the files, then publishes it. Run again on the tag after a failure, it finishes the draft, and fails on a published release. |
| `cache.yml` | Changes to `infrastructure/docker/`, `castor.php`, `.castor/docker.php` or `.castor/mobile.php`, which give the images' build arguments, on `main`; manually | `castor docker:push`: pushes the images' build cache to `ghcr.io/lyrixx/nativella`, which the other workflows build from. One run at a time: a new one cancels the one before it, so the latest cache stays. |
| `gitsplit.yml` | `main`, `v*` tags, manually | This is not a Castor task. [docker-gitsplit](https://github.com/jderusse/docker-gitsplit) pushes each package of `packages/` to its [repository](#split-repositories). Each run splits `main` and the release tags as they are when it starts. |

A pull request does not build the release executables, which take 3 minutes of `static.yml`. `main` builds them once it is merged, and so does the release, while `castor nativella:smoke --static` already links the runtime against the static PHP.

Only `main` catches what those builds alone break:

- an executable that needs a glibc or a libstdc++ newer than Ubuntu 22.04's (`nativella:package`);
- the release build of the `nativella` command, linked against the static PHP and WebKitGTK;
- a demo that fails to stage for production (`mobile.yml` stages the Symfony one);
- a desktop crate under a license that `tools/cargo-about/about.toml` does not list.

Run by hand on a pull request's branch, `static.yml` builds the release executables before the merge.

The jobs name their runner, `ubuntu-26.04` and `macos-26` (arm64), not `ubuntu-latest` or `macos-latest`. A runner changes only when a pull request of its own moves it, with its CI.

Most jobs run in the stack's images, whatever the runner. Two depend on the runner: Website, with the runner's Python, and the Android emulator, with its KVM and its Android SDK.

The steps the jobs share are composite actions, in `.github/actions/`:

- `castor`: Castor in the version the workflows run, checked against the SHA-256 of its release;
- `stack`: Buildx, the login to the registry and Castor, for the jobs that run in the images;
- `ios-tools`: what builds the iOS template apps;
- `delete-replaced-caches`: see [Caches](#caches).

A local action needs the checkout first, which keeps `persist-credentials: false`. A workflow lists the local actions it uses in its `paths`.

The jobs that build the iOS template apps, in `ios.yml` and `release.yml`, install XcodeGen from its release, pinned, rather than with Homebrew as `cargo tauri ios init` would. They install the Tauri command with `castor mobile:tauri-cli`.

That command also looks for libimobiledevice (`idevicesyslog`), for a phone's logs, and CocoaPods (`pod`), for the pods of an application that has some. The templates use neither, so the jobs put stand-ins, which fail if run, in place of the tools the runner lacks.

### Caches

Only `main` saves caches, on its pushes and its weekly runs; pull requests and tags restore them, and save none.

A cache belongs to the branch that saves it. A pull request's caches would serve that pull request only, and would fill the 10 GB that GitHub gives a repository, evicting those of `main`, the only ones every run can restore.

GitHub evicts a cache unused for 7 days too. `mobile.yml` and `ios.yml` have no weekly run, so after 7 days of pushes to `main` that change only content, with no pull request to restore their caches, GitHub evicts them. The next run builds PHP for the phones again.

The images build from the cache that `cache.yml` pushes on each change of the Dockerfiles. Their base images are pinned by their digest, which Dependabot updates; until then, every job builds the same images, from that cache.

The images pin their Rust too (`RUST_VERSION` in the Dockerfile, in the builder and in the `static` image), and the rustup that installs it (`RUSTUP_VERSION`, with its SHA-256 for each architecture). No Dependabot ecosystem follows these pins: `castor qa:outdated` fails every week when a newer stable Rust is out.

The Rust builds are keyed on that Rust's version, as they are on the runner's Rust on macOS.

| Cache | Saved by | What | Keyed on |
|---|---|---|---|
| `cargo-debug-…` | `rust.yml` | The cargo registry and `target/docker/`; the iOS job of `ios.yml`, which makes the demo's app with `nativella ios`, restores it too | The builder's Rust and the Dockerfile, then `Cargo.lock` |
| `cargo-static-…` | `static.yml` | The cargo registry and `target/docker-static/` | The `static` image's Rust and the Dockerfile, then `Cargo.lock` |
| `static-php-<os>-<arch>-…` | `static.yml`, `macos.yml` | `static-php/buildroot/`; `release.yml` restores it too | The buildroot's stamp |
| `cargo-macOS-ARM64-…` | `macos.yml` | The cargo registry and `target/static/` | The runner's Rust, then `Cargo.lock` |
| `static-php-android-arm64-…` | `mobile.yml` | `static-php/android-arm64/buildroot/`, [PHP for Android](#php-for-the-phones) | The buildroot's stamp |
| `android-…` | `mobile.yml` | The cargo registry, Gradle's dependencies (`.home/.gradle/caches/`, not its distribution, downloaded as fast) and `target/docker/` | The `android` image's Rust and the Dockerfile, then `Cargo.lock` and `.castor/mobile.php` |
| `static-php-ios-…` | `ios.yml` | `static-php/ios-arm64/buildroot/` and `static-php/ios-simulator-arm64/buildroot/`, PHP for iOS; `release.yml` restores it too | The two buildroots' stamps |
| `ios-…` | `ios.yml` | The cargo registry and `target/`, except `target/nativella/`, of the job that builds the simulator template app; `release.yml` restores it too, for the downloads | The runner's Rust, then `Cargo.lock` and `.castor/mobile.php` |

A job restores the cache for its key, or else the latest one from `main` with the same first part. For the Rust builds, that means the same Rust, and the same image on Linux.

A pull request then falls back to the latest one, whatever its Rust, for the downloads at least, while `main` starts afresh, so that its caches never carry the build of a Rust no longer used. `release.yml` restores the caches of `main` too, and falls back as a pull request does.

The static PHP caches work the other way round. A job restores the latest one, whatever its key, and the task builds PHP again only if its stamp says so. That means another PHP, other extensions, another toolchain or, on `main`, a newer [library](#the-libraries-php-links). The key is the hash of the stamp, so `main` saves a new cache when the stamp it ends with is not the one it restored.

`main` saves a cache only when its key changed, and only from a job that succeeded. A saved cache stays as it is until its key changes, so a broken build would stay with it.

`main` then deletes the `main` caches that the new one replaces, with the same first part (`.github/actions/delete-replaced-caches`, with that job's `actions: write` permission). Otherwise GitHub would keep them until the 10 GB are full, then evict the least recently used ones, whatever they are.

The static PHP, and PHP for the phones, are saved as soon as they are built again, whatever fails next.

Before it saves the crates' build, `castor nativella:prune-target` removes from `target/` what cargo built of the workspace crates. A checkout makes their sources newer than their build, so cargo builds them again anyway. Only their dependencies stay.

The CI's cargo commands build without incremental compilation and without debug info: `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0`, in the workflows' `env`, which `infrastructure/docker/docker-compose.yml` passes to the containers when they are set.

Neither incremental compilation nor debug info helps a build from a fresh checkout, and they made up most of the caches. Without these settings, the `rust.yml` build weighs a third of what it did, and takes less time. A panic still gives its file and its line; a backtrace, with `RUST_BACKTRACE=1`, only its functions.

The job that builds the simulator template app keeps the line tables (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`). Without debug info, cargo tells build scripts that the build is not a debug one (`DEBUG=false`). swift-rs then builds Tauri's Swift in release, and only a debug build of it sends what the app writes to the system log, where `mobile:ios-simulator` reads that PHP answered.
