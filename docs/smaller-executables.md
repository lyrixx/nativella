# Smaller executables

`nativella build` makes an 82.6 MB executable on Linux, because it copies the `nativella` command, which carries a PHP built for Symfony, Laravel and Doctrine. An application that needs less can ship much smaller.

On Linux x86_64, it lists the extensions it uses in [`extensions`](configuration.md#extensions), and a page of HTML and CSS with a little PHP fits in 21.2 MB, with nothing to build. A `nativella` [built for it](custom-php.md) is for the other platforms, and for going lower: with the steps below, the same page fits in 17.7 MB, or 5.0 MB compressed with xz.

This guide builds that page in one step, then adds two optional ones. The table gives the size of the executable after each:

| | Executable | gzip | xz |
|---|---|---|---|
| The repository's `nativella` | 82.6 MB | 29.2 MB | 20.0 MB |
| [1. Only the extensions the page uses](#1-only-the-extensions-the-page-uses) | 21.7 MB | 8.0 MB | 6.1 MB |
| [2. PHP compiled for size](#2-php-compiled-for-size), optional | 19.7 MB | 7.4 MB | 5.6 MB |
| [3. Without unwinding](#3-without-unwinding), optional | 17.7 MB | 6.5 MB | 5.0 MB |

The figures were measured on Linux x86_64, with the repository after Nativella 0.8.0 and PHP 8.5.13, which static-php-cli 3.0.1 builds. The sizes are in MB of 1,048,576 bytes, and the page itself adds less than 0.1 MB.

On Linux x86_64, the release `nativella` does the first step from `composer.json`, with [`extensions`](#without-building-nativella). If the application needs intl, [`locales`](configuration.md#locales) makes the executable about 19 MB smaller on Linux, and nothing is built either.

## Where the size goes

Nearly all of an executable is the `nativella` command it copies. This is how the repository's `nativella` splits:

| Part | Size |
|---|---|
| intl: the extension, ICU and its data, for every locale | 36.1 MB |
| The Rust shell around the webview (Tauri, the GTK and WebKitGTK bindings, the native APIs, the packaging commands), and the linker's tables | 15.2 MB |
| fileinfo, and its file-type database | 10.0 MB |
| PHP itself: the Zend engine, standard, date, pcre, lexbor, opcache… | 7.4 MB |
| OpenSSL, for openssl and curl | 5.2 MB |
| The other extensions, and their libraries | 7.6 MB |

These parts come from the linker's map of a `nativella` that links ICU's data, the file the linker writes to say what went into the executable. It counts the code and the data, not the whole file, so the parts add up to 81.5 MB.

The webview is the system's WebKitGTK: the executable does not carry it.

The repository already leaves out what no application uses. opcache comes without its JIT, about 2 MB: PHP has it off by default, and Nativella never turns it on.

Cargo, Rust's build tool, also compiles the Rust shell for size. The `[profile.release]` of the root `Cargo.toml` sets it:

```toml title="Cargo.toml"
[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
strip = true
```

- `lto` and `codegen-units = 1`: by default, the compiler splits each Rust library into pieces it builds in parallel, and optimizes each library on its own. These two settings make it build each library in one piece and optimize the whole program at once, so it drops the code nothing calls. That saves about 4 MB.
- `opt-level = "z"`: by default, Cargo compiles a release build for speed (`opt-level = 3`). Among other things, the compiler then copies code into the places that use it, whenever that runs faster. `"z"` makes it pick the smallest machine code instead. That saves about 8 MB.
- `strip = true`: leaves out the symbol tables, which only a debugger reads.

`lto` and `codegen-units = 1` have a price: `nativella` and the phone templates take longer to build. Your applications do not pay it, because `nativella build` compiles nothing.

`opt-level = "z"` makes the Rust code a little slower, but not enough to notice. On a project with 56 MB in `vendor/`, `nativella build`, the first launch, which extracts the project, and `nativella deb` took the same time as with `opt-level = 3`: about 1.5 s, 1 s and 2.7 s. PHP is C code that static-php-cli builds, so these settings leave it alone, and the pages run as fast.

## Without building `nativella`

On Linux x86_64, the release `nativella` leaves extensions out, and nothing is built. The application lists the ones it needs in [`extensions`](configuration.md#extensions), in its `composer.json`:

```json title="composer.json"
"extensions": ["mbstring", "pdo_sqlite"]
```

`nativella build` and `nativella deb` then build the executable with those extensions, the ones they require and the ones PHP always has. The first build downloads a [link kit](configuration.md#the-link-kit) of 20.6 MB, and each set of extensions is linked once, in 1.5 to 4 s.

The executable of a one-page application, on Linux x86_64:

| `extensions` | Executable |
|---|---|
| No key | 82.6 MB |
| `[]` | 21.2 MB |
| `["mbstring"]` | 22.1 MB |
| `["intl"]`, with `"locales": ["fr"]` | 39.2 MB |
| `["intl"]`, with every language | 58.3 MB |
| Every extension of the release | 83.0 MB |

Without the key, the executable is the release `nativella` itself, 82.6 MB, plus the page. [`locales`](configuration.md#locales) still applies on top of the key: it filters ICU's data when intl is listed.

32 MB of intl are ICU's data. With the release `nativella`, an application that needs intl keeps only the data of its languages: it lists them in `locales`, in its `composer.json`, and builds nothing.

On Linux, with `locales` alone, `["fr", "en"]` takes the executable from 82.6 MB to 63.8 MB, about 19 MB smaller. `["en"]` gives 63.6 MB and `[]` gives 63.3 MB.

The languages weigh little. The data that every language needs, about 12.7 MB, stays in any case.

Going further takes a `nativella` of your own, built as in the steps below: to add an extension the release lacks, to build for another platform, or to go lower than the key does.

## The page

Two files, in `hello/public/`:

```php title="hello/public/index.php"
<?php

$hour = (int) date('G');
?>
<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="utf-8">
    <title>Hello</title>
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <main>
        <h1><?= $hour < 12 ? 'Good morning' : 'Good afternoon' ?></h1>
        <p>PHP <?= PHP_VERSION ?> wrote this page at <?= date('H:i') ?>.</p>
    </main>
</body>
</html>
```

```css title="hello/public/style.css"
body {
    margin: 0;
    min-height: 100vh;
    display: grid;
    place-items: center;
    font-family: system-ui, sans-serif;
    background: #0f766e;
    color: #f0fdfa;
}
```

There is no `composer.json`: Nativella names the application after its directory, "Hello" (see [`name`](configuration.md#name)). `nativella run hello` opens it, and `nativella build hello` makes its executable: 82.6 MB with the repository's `nativella`.

The steps below build your own `nativella` from the repository, as [Your own PHP](custom-php.md#build-it) explains. On Linux, you need Docker and Castor. Clone the repository next to `hello/`:

```bash
git clone https://github.com/lyrixx/nativella.git
cd nativella
```

Stay on `main` until the release after 0.8.0, because 0.8.0 differs in four ways: PHP still has its JIT, an older static-php-cli builds it, `OPTIMIZE_FOR` does not exist yet, and `Cargo.toml` compiles the Rust shell for speed. The figures would not match.

## 1. Only the extensions the page uses

PHP 8.6 always has Core, date, hash, json, lexbor, opcache, pcre, random, Reflection, SPL, standard and uri. They cannot be left out, and the page needs nothing more. static-php-cli still needs at least one extension name, so give it opcache, which PHP has anyway:

```php title=".castor/static-php.php"
const EXTENSIONS = 'opcache';
```

Build PHP, then the `nativella` command, then the page with that command:

```bash
castor static-php:build
castor nativella:build vanilla
dist/nativella build ../hello
```

The page's executable is now 21.7 MB.

> [!NOTE]
> `nativella:build` builds the vanilla demo too, which does not run on this PHP: it needs SQLite. Only `dist/nativella` matters here.

Your application may need more. Each extension adds its size, and the extensions that share a library pay for it once:

| Extensions | Size |
|---|---|
| intl | 36.1 MB |
| fileinfo | 10.0 MB |
| openssl | 5.4 MB |
| pdo, pdo_sqlite, sqlite3 | 1.9 MB |
| dom, simplexml, xml, xmlreader, xmlwriter, with libxml2 | 1.5 MB |
| mbstring | 1.1 MB |
| iconv | 1.1 MB |
| curl, which needs openssl | 0.8 MB |
| sodium | 0.4 MB |
| phar, zip | 0.2 MB each |
| bcmath, ctype, filter, session, tokenizer, zlib | 0.1 MB or less each |

These sizes come from the same linker's map. The executable shrinks a little more than they say: without intl, it is 38.2 MB smaller, not 36.1 MB.

A Symfony or Laravel application keeps the extensions of the release `nativella`, minus intl (see [Choose the PHP](custom-php.md#choose-the-php)). Its executable is then about 38 MB smaller than with the repository's `nativella`.

On Linux x86_64, you can skip this step: [`extensions`](#without-building-nativella) chooses the extensions when you run `nativella build`, with no `nativella` of your own. It only leaves extensions out, and on macOS and for the phones it does nothing yet: that is on the [roadmap](limitations.md#roadmap).

## 2. PHP compiled for size

This step is optional. It saves 2 MB, at the price of a slower PHP.

The C compiler builds PHP and its libraries for speed, with its `-O3` option: the default of static-php-cli. `-Os` builds them for size instead: it keeps most optimizations, but not the ones that make the code bigger.

The `OPTIMIZE_FOR` constant picks one: `'speed'` (`-O3`), the default, or `'size'` (`-Os`). Set it to `'size'`:

```php title=".castor/static-php.php"
const OPTIMIZE_FOR = 'size';
```

Keep `EXTENSIONS` as in step 1, and run the same three commands again. `static-php:build` builds PHP again, because the constant changed:

```bash
castor static-php:build
castor nativella:build vanilla
dist/nativella build ../hello
```

The executable is now 19.7 MB, or 7.4 MB with gzip and 5.6 MB with xz. With the extensions of the releases, the same constant takes 6 MB off: 82.6 MB become 76.6 MB.

PHP runs about 15 % slower on code that keeps the processor busy. php-src's benchmark, `Zend/bench.php`, run 10 times in the application, took 1.47 s instead of 1.28 s.

By that 15 %, a page that spends 30 ms in PHP would take about 4 ms more. That is a calculation, not a measure.

## 3. Without unwinding

This step is optional. It saves 2 MB, at a price.

A panic is how Rust code fails on a bug: in Nativella, or in a library it uses. PHP errors are not panics. When a panic happens while Nativella serves a request, Nativella catches it: the request answers 500, and the application keeps running.

To catch it, the executable carries what it needs to unwind the stack. That is what an exception does in PHP: it travels up through the calls, here back to where Nativella waits for the panic.

`panic = "abort"` leaves that out, so nothing can catch a panic any more. Add it to the same `[profile.release]`:

```toml title="Cargo.toml"
[profile.release]
codegen-units = 1
lto = true
opt-level = "z"
panic = "abort"
strip = true
```

Run `castor nativella:build vanilla` and `dist/nativella build ../hello` again: the executable is now 17.7 MB, or 6.5 MB with gzip and 5.0 MB with xz.

> [!WARNING]
> With `panic = "abort"`, a panic quits the application at once. Panics are rare, but your users then lose the whole application instead of one page. A PHP fatal error still answers 500, and the application keeps running.

## What is left

After step 1, about 7 MB of the executable is PHP, by the linker's map of the repository's `nativella`. The rest is the Rust shell, which holds:

- Tauri
- the GTK and WebKitGTK bindings
- every native API
- the commands that make packages: `build`, `deb`, `android` and `ios`

Every executable carries them, because it carries the whole Rust part of `nativella`. Leaving them out would take changes in Nativella's code.

A smaller executable takes a little less memory. With the page open, the application process takes 81 MB after step 3, against 94 MB with the repository's `nativella`. Both are PSS (see [Size and memory](building.md#size-and-memory)).

The processes WebKit starts, about 113 MB, do not change, and neither does the time to the first page. These figures were measured on a virtual display, Xvfb.

## Downloads

Your users download what you publish:

- The executable, as it is or compressed. An archive with xz is the smallest: 6.1 MB after step 1.
- A [Debian package](building.md#debian-packages), which `nativella deb` compresses with gzip.
- An [update](updates.md). On Linux, it downloads the executable as it is: 21.7 MB after step 1.

## On other platforms

On macOS, [`extensions`](configuration.md#extensions) is ignored, so these steps are the way to leave extensions out. They run with the `host` context (see [Build it](custom-php.md#build-it)). Neither the sizes nor steps 2 and 3 have been tried there yet. `OPTIMIZE_FOR` has flags for macOS too, but they are untested.

On phones, the PHP comes from the same constants, except `OPTIMIZE_FOR` (see [On phones](custom-php.md#on-phones)), and `Cargo.toml` applies to the template too. The size of a template APK made this way is not measured yet.
