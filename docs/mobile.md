# Mobile

Nativella builds Android and iOS applications from the same PHP project as the desktop one, with PHP inside, without the platforms' own tools.

The three demos ([Symfony](../demos/symfony), [Laravel](../demos/laravel) and [plain PHP](../demos/vanilla)) run on Android, with:

- forms, sessions and CSRF tokens
- the SQLite database and its migrations
- native dialogs
- the file picker
- the clipboard

On iOS, the Symfony demo runs in the simulator, and an app has run on an iPhone, with iOS 27.

![The Notes demo in the iOS simulator: the list of notes with the “Launch checklist” note open, then the native confirmation to delete it](images/mobile-ios.webp)

> [!WARNING]
> Mobile support is experimental. Android (arm64, and x86_64 for emulators, API level 28 or later) is tested on an emulator and iOS in the simulator. Apps have also run on an Android phone and on an iPhone, but most of the testing was done on the emulator and in the simulator. See [what is tested](#what-is-tested).

## How it differs from the desktop

On a phone there is no `nativella` executable to append the project to, because the application is a library that Android or iOS loads. So:

- Nativella builds the library once per release, without any project, into templates: a template APK for Android, template apps for iOS. `nativella android` and `nativella ios` add the project to one, packed the same way `nativella build` does, as an asset in the APK or a file in the app. The application extracts it once per build, in its cache directory, at first launch.
- PHP is linked statically, since phones have no PHP to share. The library build links the desktop PHP, built for the phone as a static `libphp.a`, with its libraries and its headers (see [PHP for the phone](#php-for-the-phone)).
- Pages are served from `http://php.localhost/`, as Tauri does for custom schemes on Android. PHP sees that origin too.
- Android's WebView drops the body of the requests it hands to the application. So Nativella injects a script that first sends the body of forms, `fetch()` and `XMLHttpRequest` to the runtime, through Tauri's IPC.

    That covers `form.submit()` and `navigator.sendBeacon()`. A beacon goes as a `fetch()` with `keepalive` and returns `true`, and one sent while the page unloads may be lost. Synchronous `XMLHttpRequest` bodies cannot be captured.

    When the IPC fails, the request fails as on a network error (`fetch()` rejects with a `TypeError`, `XMLHttpRequest` fires `error`), and a form is not submitted, rather than reach PHP empty. The page console says why.

- What PHP writes to stderr goes to logcat, under the `nativella` tag.

## In PHP

`Nativella\Runtime::isMobile()` tells a phone from a computer. `Runtime::platform()` returns `"android"` or `"ios"`. The Symfony bundle has the same in Twig: `nativella_is_mobile()` and `nativella_platform()`.

A phone has no menu bar, tray icon, global shortcut, autostart or badge. `Menu`, `Tray`, `GlobalShortcut`, `App::setBadgeCount()` and the autostart methods of `App` throw a `NativeCallException` there, so check first:

```php
use Nativella\Runtime;

if (!Runtime::isMobile()) {
    $menu->set(/* … */);
    $tray->set(/* … */);
}
$window->open('main');
```

Windows fill the screen, so their size, position and decoration options are ignored. These calls throw on a phone:

- `Window::center()`, `minimize()`, `maximize()`, `unmaximize()`, `setAlwaysOnTop()`, `setFullscreen()`, `setProgress()`, `print()` and `printToPdf()`
- `Dialog::openDirectory()` and `Dialog::saveFile()`
- `Shell::trash()` and `Shell::showInFolder()`
- `Secrets`, `ChildProcess` and `Power`
- `App::path(Directory::Desktop)`

`Dialog::openFile()` and `openFiles()` open the system file picker. The picker answers with `content://` URIs, which PHP cannot read. So Nativella copies the picked files into the application's cache directory and hands PHP their path there.

The copies last until the application starts again, so move or copy a file you want to keep.

These work as on the desktop:

- message dialogs
- notifications
- the clipboard
- settings
- timers
- the shell
- the system information
- the page events

Phones have APIs of their own: [haptics, geolocation, biometrics, a barcode scanner, NFC tags and the share sheet](phone-apis.md). An application asks for the first five in its `permissions`, as it does for the camera and the microphone of its pages.

Pages are drawn under the status and navigation bars, so add `viewport-fit=cover` to the viewport and pad the page with `env(safe-area-inset-*)`, as the Symfony demo does.

## Building an APK

`nativella android` makes a project's APK from the template APK of its release, without a JDK, the Android SDK or Rust. It [prepares the project](building.md#preparing-the-project) as `nativella build` does.

Make the APK, then install it:

```bash
nativella android path/to/project -o dist/notes.apk
adb install dist/notes.apk
```

Without a cable or `adb`, `--qr` serves the APK on the local network once it is made, behind a QR code that it prints in the terminal. Scan it with the phone's camera and open the link, for the phone to download the APK, then open the download to install it.

Android asks you to allow the browser to install applications, the first time. The browser may warn about a download over plain HTTP.

```bash
nativella android path/to/project --qr
```

The phone must be on the same network as the computer, at the address the computer reaches the Internet from. Behind a VPN, that may be an address the phone cannot reach, and in a container, it is the container's. Run the command on the computer itself.

A firewall on the computer may keep the phone out: let it in on the port the command prints. The command serves the APK until you stop it with Ctrl-C, and says each time a phone downloads it.

Only the URL in the QR code answers, because its path holds a random token. It is still plain HTTP, so keep it to a network you trust.

The first time, `nativella android` downloads the template, `nativella-android-template-arm64.apk`, from the [release](https://github.com/lyrixx/nativella/releases) of its own version, into the user's cache directory: `~/.cache/nativella/templates/<version>/` on Linux, `~/Library/Caches/nativella/templates/<version>/` on macOS. Afterwards it takes the template from there, offline too: a release cannot change, so neither can its template.

A new version of `nativella` downloads its own template, and removes those of the earlier versions.

The template becomes your application, so `nativella android` checks the download first. It uses the attestation of the release, which GitHub signs, with the [GitHub CLI](https://cli.github.com) (`gh release verify`) when it is installed and logged in. Otherwise it uses the release checksums, `SHA256SUMS-android`. It says which.

`--template` gives it a template instead: one downloaded beforehand, for a computer without a connection, or one built from the repository. `nativella android` does not check that one. Check a template of a release with `gh release verify-asset v<version> nativella-android-template-arm64.apk --repo lyrixx/nativella`, or with `sha256sum --check --ignore-missing SHA256SUMS-android`.

> [!NOTE]
> The command and the template must come from the same version of Nativella, and `nativella android` warns when a template given with `--template` does not. The `nativella` of 0.7.1 and earlier does not download the template: give it with `--template`. A development build, made with Cargo, does not download it either, as its code may differ from the release's.

The APK is the template, with:

- the project bundle, as the asset `nativella.bundle`, which the application reads in place at startup. It is what [ships](building.md#what-ships) in a standalone executable, with the local overrides, credentials and SQLite databases left out and listed.
- the project's identity, from the `extra.nativella` section of its `composer.json`, in the manifest:
    - the application ID, which is what Android knows the application by, made from the `identifier`
    - the `name` under the icon
    - the `version`, as the version name, and as the version code: `major × 1,000,000 + minor × 1,000 + patch`. Android compares version codes to accept an update.
- the Android permissions of the [phone APIs](phone-apis.md) the application asks for (`permissions`), and only those. The template has them all, and the application only registers the ones it asks for.
- the project's [`icon`](configuration.md#icon) as its launcher icon, or the Nativella icon without one. Nativella draws it for each screen density, from 48 to 192 pixels, inside a margin, with rounded corners, as `tauri icon` draws Android launcher icons.

The pre-release and build suffixes do not count in the version code. So `1.2.0-beta.1` and `1.2.0` have the same version code, and Android does not take one as an update of the other.

`nativella android` refuses a minor version or a patch of 1000 or more. It also refuses a major version above 2100, the most Google Play accepts.

`nativella android` aligns the APK, then signs it with APK Signature Scheme v2, which Android checks from API level 24. The key comes from `--key`: an EC P-256 private key in PKCS #8 PEM, encrypted or not.

```bash
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -aes256 -out notes-key.pem
export NATIVELLA_KEY_PASSWORD='the password of notes-key.pem'
nativella android path/to/project --key notes-key.pem
```

With `-aes256`, OpenSSL asks for a password, which encrypts the key. `nativella android` takes it from the variable `NATIVELLA_KEY_PASSWORD`, not from an argument, because other users of the computer can see arguments.

It warns when other users can read the key. Make it yours only, with `chmod 600 notes-key.pem`.

Without `--key`, `nativella` signs with the computer's debug key, which it makes at its first use, in the user's configuration directory (`~/.config/nativella/android-debug-key.pem` on Linux). That is enough to try the application, not to publish it. Android installs an update only if it is signed with the same key as the installed application, so keep yours.

The application ID is the `identifier` with its dashes as underscores, as Android accepts no dash: `dev.nativella.note-taker` becomes `dev.nativella.note_taker`. Android also wants at least two segments, each starting with a letter. `nativella android` refuses an identifier that cannot make one, such as `com.acme.2048`, and says what to put in `extra.nativella.identifier`.

The template's classes keep their package, `dev.nativella.runtime`, which the library names in its JNI functions. Only the application ID changes, as when the `applicationId` of a Gradle build differs from its `namespace`.

### Licenses

Like a [standalone executable](building.md#licenses), an APK contains other people's software, under their licenses:

- the phone's PHP and its libraries
- the library's Rust crates
- the Java and Kotlin libraries of Tauri's Android project: AndroidX, Kotlin, and, under Google's terms, Google Play services for geolocation and ML Kit for the barcode scanner, with the Google libraries ML Kit depends on

The template is built with every phone API, so these libraries are in every APK, whatever its `permissions`.

The template carries their third-party notices, and so does every APK made from it, in the asset `THIRD_PARTY_NOTICES.txt`. [`App::thirdPartyNotices()`](app.md#methods) returns it, for an "about" page, since an application has no other place to show them. The releases attach the notices too, as `THIRD_PARTY_NOTICES-android.txt`. Add the licenses of what your project ships, as on the desktop.

The Rust crates and the Java libraries come from the template build, through cargo-about and the dependencies Gradle resolves, with the license their POM declares. PHP and its libraries come from [the build of PHP for the phone](#php-for-the-phone), where static-php-cli dumps the licenses of their sources, as for the desktop, and those of what php-src bundles.

Like the desktop PHP, the phone's PHP links [LGPL](building.md#licenses) code statically: libbcmath and libmbfl, inside php-src, and GNU libiconv. The notices give the version of each and the URL of its source archive, and `nativella android` can package an application again.

### From the repository

`castor mobile:android symfony` does the same for a demo, with a template built from the repository. It runs in Docker, in the `android` image of [the stack](development.md): the builder, plus a JDK, the Android SDK with an NDK, Rust's Android target and the Tauri command. Docker is all it needs on your machine.

The image is x86_64 only, as Google ships no NDK for Linux on ARM, so Docker has to emulate it on an ARM machine.

```bash
castor mobile:android symfony
```

The task builds the `android` image first, a few gigabytes, once. Then it:

1. builds the template, as `castor mobile:android-template` does. It generates the Android project of `crates/nativella/tauri.conf.json` in `crates/nativella/gen/android`, runs `cargo tauri android build` with every phone API, and copies the APK to `target/nativella/android-template-debug.apk`;
2. copies the demo to `target/nativella/stage/`, without `vendor/`, `var/`, `tests/` and the local `.env` files. It prepares the copy for production there: Composer without the dev dependencies, and the production environment (`composer dump-env prod` for Symfony, `APP_ENV=production` and `APP_DEBUG=false` for Laravel);
3. makes the demo's APK with `nativella android --no-prepare`, in the builder (which has no Android tool): `target/nativella/android/symfony.apk`.

`--release` makes the APK from a release template instead, `target/nativella/android-template-release.apk`, whose library has no debug symbols. A release publishes that template (`castor mobile:android-template --release`).

To install and open the APK:

```bash
castor mobile:android-emulator symfony
```

`castor mobile:android-emulator` installs the APK afresh, without the data of a previous install, on the emulator or phone that `adb` sees (from `ANDROID_HOME`, or `PATH`). It opens the app, and waits for PHP to answer a page.

It fails if PHP answers none within 2 minutes, or if the app stops. The screenshot and what the app wrote to logcat land in `target/nativella/`.

Without Docker, `castor --context=host mobile:android symfony` runs the same build on your machine. It needs:

- what the desktop build needs, from [Developing Nativella](development.md#on-your-machine)
- PHP and Composer
- the Android SDK with an NDK (`ANDROID_HOME`, the most recent NDK unless `NDK_HOME` says otherwise)
- a JDK 17 or later (`JAVA_HOME`)
- `rustup target add aarch64-linux-android` (`x86_64-linux-android` for `--abi=x86_64`)
- the Tauri command of the templates, which `castor --context=host mobile:tauri-cli` installs into `tools/tauri-cli/bin/`, to add to your `PATH`
- for PHP, a C and C++ compiler for your machine (it builds ICU's tools), CMake, make, Perl and pkg-config

The task says what is missing before it starts.

## Building an iOS app

`nativella ios` makes a project's iOS app from a template app of its release, without Xcode or a Mac. A release has two templates, both for arm64:

- `nativella-ios-template-iphonesimulator-arm64.zip`, for the iOS simulator on a Mac with Apple silicon;
- `nativella-ios-template-iphoneos-arm64.zip`, for iPhones and iPads.

`nativella ios` downloads the template it needs from the [release](https://github.com/lyrixx/nativella/releases) of its version: the device one when you pass `--certificate`. It checks the download as [`nativella android`](#building-an-apk) does, against the attestation of the release or `SHA256SUMS-ios`.

`--template` gives it one instead. It [prepares the project](building.md#preparing-the-project) as `nativella build` does.

> [!WARNING]
> iOS support is experimental. The CI makes the Symfony demo app for the simulator and opens it there. An app made for devices has run on an iPhone, with iOS 27. See [what is tested](#what-is-tested).

> [!NOTE]
> The command and the template must come from the same version of Nativella, and `nativella ios` warns when a template given with `--template` does not. The `nativella` of 0.7.1 and earlier does not download the template: give it with `--template`.

### For the simulator

```bash
nativella ios path/to/project -o dist/notes.app
xcrun simctl install booted dist/notes.app
xcrun simctl launch booted dev.nativella.notes
```

The app is the template app, with:

- the project bundle, as the file `nativella.bundle`, next to its executable, which the app reads in place at startup. It is what [ships](building.md#what-ships) in a standalone executable, with the local overrides, credentials and SQLite databases left out and listed.
- the project's identity, from the `extra.nativella` section of its `composer.json`, in its `Info.plist`:
    - the `identifier` as the bundle ID, unchanged, since Apple allows letters, digits, dashes and dots there
    - the `name` under the icon
    - the `version`, which iOS compares to accept an update, as three integers, without its pre-release or build suffix (`1.2.0-beta.1` becomes `1.2.0`)
- the reasons iOS gives the user when the app uses a [phone API](phone-apis.md) it asks for (`permissions`), and only for those:
    - Face ID for `biometrics`
    - the location for `geolocation`
    - the camera for `barcodeScanner` and `camera`
    - the microphone for `microphone`
    - NFC for `nfc`

    The template has all the plugins, and the app only registers the ones it asks for.

The app is signed ad hoc, because the simulator on a Mac with Apple silicon runs only signed code. The signature binds the app's files, as Xcode's "Sign to Run Locally" does. The [iOS workflow](development.md#continuous-integration) checks it with `codesign --verify` before it opens the app in a simulator.

### For devices

An iPhone runs the apps signed by a developer that Apple knows, with a provisioning profile that lets them run. It takes an [Apple Developer Program](https://developer.apple.com/programs/) membership, and on its website:

1. a certificate: Apple Development, to run the app on your devices, Apple Distribution for the App Store. Make its private key and its signing request with `nativella ios-csr`, upload the request, and download the certificate:

    ```bash
    export NATIVELLA_KEY_PASSWORD='a password for the key'
    nativella ios-csr --name "Jane Doe" --email jane@example.com
    # Certificates, +, Apple Development: upload ios.csr, download development.cer
    ```

    `nativella ios-csr` writes two files in the current directory, as Keychain Access makes them:

    - the key, `ios-key.pem`: an RSA key of 2048 bits, readable by you only and encrypted with `NATIVELLA_KEY_PASSWORD` when it is set
    - the request, `ios.csr`, for the name and the email address

    `nativella ios-csr` replaces neither file. Keep `ios-key.pem` somewhere safe, because the certificate is of no use without it.

    On a Mac, export the certificate with its key from Keychain Access, as a `.p12` file, instead;

    > [!NOTE]
    > The `nativella` of 0.7.1 and earlier has neither `ios-csr` nor `--key`. Make the key and the request with `openssl req -new -newkey rsa:2048 -nodes -keyout ios-key.pem -out ios.csr -subj "/CN=Jane Doe/emailAddress=jane@example.com"`, then, with the certificate, a `.p12` file: `openssl x509 -inform DER -in development.cer -out development.pem`, `openssl pkcs12 -export -inkey ios-key.pem -in development.pem -out ios.p12`.

2. an App ID: the project's `identifier`, or a wildcard one, such as `dev.nativella.*`;

3. for development, the devices, by their UDID;

4. a provisioning profile for the App ID, with the certificate and, for development, the devices, as a `.mobileprovision` file.

```bash
nativella ios path/to/project --certificate development.cer --key ios-key.pem --profile notes.mobileprovision -o dist/notes.ipa
```

The password of the key comes from the variable `NATIVELLA_KEY_PASSWORD`, as for [Android keys](#building-an-apk), not from an argument, because other users of the computer can see arguments. `--certificate` also takes the certificate in PEM, with its chain or not, and `--key` a key that OpenSSL wrote, in PKCS #8 PEM.

With a `.p12` file, `--certificate` takes it without `--key`, and its password comes from the variable `NATIVELLA_CERTIFICATE_PASSWORD`. The file may be encrypted as OpenSSL 3 does (AES), or as Keychain Access and `openssl pkcs12 -legacy` do (3DES and RC2):

```bash
export NATIVELLA_CERTIFICATE_PASSWORD='the password of ios.p12'
nativella ios path/to/project --certificate ios.p12 --profile notes.mobileprovision -o dist/notes.ipa
```

The template, the signature and the output go together. `nativella ios` refuses:

- `--certificate` and `--profile` with a simulator template given with `--template`
- a device template without them
- an output that does not end with `.app` for the simulator or `.ipa` for devices

`nativella ios` checks first that the profile:

- is for iOS
- has not expired
- lists the certificate
- is for the app's bundle ID

The IPA is the app, as for the simulator, with:

- the profile, as `embedded.mobileprovision`;
- a signature as Xcode makes it: by the certificate, with the chain of Apple certificates that issued it (which `nativella` carries), and with the profile's entitlements. When the profile gives a wildcard, the application identifier and the keychain access groups are made for the app's bundle ID (`<team>.*` becomes `<team>.<identifier>`).

Install it on a device of the profile with Xcode's Devices and Simulators window, Apple Configurator or, on Linux, `ideviceinstaller` from [libimobiledevice](https://libimobiledevice.org/).

Upload it, signed for distribution, to App Store Connect, for TestFlight and the App Store, with Transporter.

> [!WARNING]
> An IPA made by `nativella ios` from the 0.7.1 template has run on an iPhone, with iOS 27. No request of `nativella ios-csr` has gone to the Apple Developer website yet, though OpenSSL checks it. TestFlight and the App Store are untested: report what App Store Connect or the Apple Developer website says in an [issue](https://github.com/lyrixx/nativella/issues).

### Licenses of iOS apps

Like an APK, an iOS app contains other people's software, under their licenses:

- the phone's PHP and its libraries
- the library's Rust crates
- the Swift code of Tauri and its plugins, which comes with their crates

The template's library carries their third-party notices, as the `nativella` command carries its own, and so does every app made from it. [`App::thirdPartyNotices()`](app.md#methods) returns them, for an "about" page. The releases attach them too, as `THIRD_PARTY_NOTICES-ios-iphonesimulator.txt` and `THIRD_PARTY_NOTICES-ios-iphoneos.txt`.

As on Android, the notices give the version and the source of the [LGPL](building.md#licenses) code that PHP links, and `nativella ios` can package an app again. Add the licenses of what your project ships.

### From the repository, on a Mac

`castor mobile:ios symfony` does the same for a demo, for the simulator, with a template built from the repository. It needs a Mac with:

- Xcode
- [XcodeGen](https://github.com/yonaskolb/XcodeGen)
- `rustup target add aarch64-apple-ios-sim`
- the Tauri command of the templates, which `castor --context=host mobile:tauri-cli` installs into `tools/tauri-cli/bin/`, to add to your `PATH`

The task then:

1. builds the template, as `castor mobile:ios-template` does. It builds [PHP for the simulator](#php-for-the-phone) first, gathers the third-party notices, generates the Xcode project of `crates/nativella/tauri.conf.json` in `crates/nativella/gen/apple`, runs `cargo tauri ios build --no-sign` with every phone API, and zips the app in `target/nativella/ios-template-iphonesimulator-debug.zip`. `mobile:ios-template --device` builds the device template instead, with `rustup target add aarch64-apple-ios`. `--release` builds a template without debug symbols, as a release does;
2. stages the demo, as `castor mobile:android` does;
3. makes the demo's app with `nativella ios --no-prepare`, in the builder: `target/nativella/ios/symfony.app`.

`--template` takes a simulator template built beforehand, by a Mac, a release or the CI. The task then runs wherever Docker does, as the [iOS workflow](development.md#continuous-integration) does on Linux, from the template its macOS runner built.

To install and open the app:

```bash
castor mobile:ios-simulator symfony
```

`castor mobile:ios-simulator` checks the app's signature with `codesign --verify`, installs the app in a simulator, opens it, and waits for PHP to answer a page, as `mobile:android-emulator` does.

The simulator is the newest iPhone on Xcode's newest iOS. The task leaves out the runtimes made for a single device: Xcode 27 has one for the iPhone Duo, which has two screens, and `simctl io screenshot` refuses to choose between them.

It fails if PHP answers none within 2 minutes, or if the app stops, and leaves the screenshot and the app's output in `target/nativella/`. Tauri sends what the app writes to the system log, in debug builds only, and the task reads it with `log show`.

## What is tested

| | The CI | By hand |
|---|---|---|
| Android | On every change to the crates, the packages, the Symfony demo or the Docker stack, builds the template APK (arm64) and makes the Symfony demo APK from it with `nativella android`. Then opens it in an Android 16 emulator, where PHP must answer a page. The run keeps the APK, the screenshot and the logcat output as artifacts. | The three demos, on an Android 16 emulator (x86_64, which runs arm64 through its ARM translation): pages, forms, the database, dialogs, the file picker, the clipboard and the [phone APIs](phone-apis.md). The barcode scanner shows the emulator's camera behind the page, and cancels, but no barcode was read, as there was none in the emulator's virtual scene. Their three APKs, made from one template, were installed side by side. The Symfony demo was also built for x86_64, which the emulator runs natively. An APK made by `nativella android` has also run on an Android phone. The QR code of `--qr` was decoded from the terminal's output, and the APK downloaded from another machine, but no phone has scanned it yet. |
| iOS | On a macOS runner, builds PHP for iOS and its simulator, then the template app for the simulator (arm64). On Linux, makes the Symfony demo app from it with `nativella ios`. Then, on a macOS runner, checks its ad hoc signature with `codesign --verify` and opens it in a simulator, where PHP must answer a page. The run keeps the app, the screenshot and the app's output as artifacts. Unit tests check signing for devices, with certificates and a profile made for them, which Apple did not issue. They check the keys and the signing requests of `nativella ios-csr` too. | An app made by `nativella ios` from the 0.7.1 template, signed for devices, on an iPhone with iOS 27. With templates built from the repository since, notifications show once the user allows them, and opcache keeps its compiled scripts in files. No phone API was tried on the iPhone itself. In the iOS 27.2 simulator, with Xcode 27, an app made by `nativella ios` from the 0.7.1 simulator template ran the phone APIs, with these results. The haptics calls returned (nothing vibrates in a simulator). Geolocation returned the position set with `xcrun simctl location`, and null once refused. Face ID returned true when it matched, and false when it did not match and the user cancelled. The share sheet opened with a text. The barcode scanner asked for the camera with the reason in the `Info.plist`: it returned null once refused, threw after 60 seconds unanswered, and threw once allowed, because the simulator has no camera. NFC is not available there. `Share::file()`, reading a tag and reading a code were not tried. The signature for devices was also checked against an app Xcode signed, with OpenSSL and rcodesign. OpenSSL checked the keys and the signing requests of `nativella ios-csr`, which have not gone to the Apple Developer website yet. |

PHP answers a page when the runtime writes `[php] GET <url> 200`, which means the framework booted, migrated its database and rendered the page. The [Mobile and iOS workflows](development.md#continuous-integration) run these jobs.

## PHP for the phone

A phone's PHP is the same as on [the desktop](building.md#the-php-inside), built for the phone by Nativella, with the same sources, libraries and extensions, from the same list. Only liblzma stays on the desktop: there, libxml2 and libzip read and write xz compression too. Building the template builds it first, once (`castor static-php:android`, see [Developing Nativella](development.md#php-for-the-phones)).

The build has these properties:

- PHP 8.5, without thread safety, as on the desktop: it runs on a thread of its own, one request at a time (see [How it works](how-it-works.md#one-php-thread));
- the extensions a Symfony, Laravel or Doctrine application needs, intl included: bcmath, ctype, curl, dom, fileinfo, filter, iconv, intl, mbstring, opcache, openssl, pdo, pdo_sqlite, phar, session, simplexml, sodium, sqlite3, tokenizer, xml, xmlreader, xmlwriter, zip, zlib;
- for Android 9 (API level 28) and later, arm64. It also builds for x86_64, for emulators on x86_64 computers, which then run it without their ARM translation: `castor mobile:android symfony --abi=x86_64`. The releases publish the arm64 template only;
- with opcache, which keeps the compiled scripts in files on iOS, as it does not start with shared memory on an iPhone ([the settings](configuration.md#phpini));
- without PCRE's JIT. iOS runs no code it did not sign, and on Android, that JIT needs a function from clang's runtime that Rust does not link. PCRE interprets the regular expressions instead. opcache has no JIT either, as on the desktop;
- intl carries ICU and its data, for every locale. That is about 36 MB of the library, which the APK stores uncompressed, as Android loads the library from there. A release template weighs about 80 MB and its library 71 MB, twice the 37 MB it weighed with NativePHP's PHP, which had no intl.

The application's [`ini`](configuration.md#ini) settings apply on phones too, but [`locales`](configuration.md#locales) does not: the template links ICU's data, with every language. Another PHP version or other extensions take a template of your own (see [On phones](custom-php.md#on-phones)).

ICU is C++, so the application library carries the NDK's C++ library (`c++_static`), as no other code in the application needs one to share.

ext-php-rs reads `php -i` and `php-config` to generate its bindings, which the computer's PHP cannot answer for the phone. So the PHP build has its own `php-config`, and `mobile/php/php` stands in for `php -i`, from its headers.

On iOS, `castor static-php:ios` builds the same PHP on a Mac, with Xcode, for iOS 15 and later, for the device and the simulator. `castor mobile:ios-template` links it into the template apps.

The iOS workflow builds both on a macOS runner, as well as the simulator template, then opens an app made from it in the simulator. This PHP has run on an iPhone too, in an app made from the device template.

## Limitations

- First launch is slow. The project is extracted, then the framework builds its cache on the phone (about 5 seconds for the Symfony demo on an emulator). When the system purges part of the cache, as Android does when storage runs low, the application extracts its project again at its next start. The following requests take a few hundred milliseconds in a debug build.
- Debug templates are big (about 290 MB), and so are the APKs made from them, because the library is not stripped. A release template weighs about 80 MB, and the Symfony demo APK made from it 84 MB. ICU and its data, for intl, are close to half of it (see [PHP for the phone](#php-for-the-phone)). The barcode scanner adds the ML Kit model and its library, about 6 MB per ABI. They ship in every APK, with or without `barcodeScanner` in its `permissions`, so that the scanner works on phones without Google Play services, and offline.
- A page gets 25 seconds. Android's webview, through wry, gives up on a page after 30 seconds and shows an error in its place. So when PHP takes longer, because the user left a dialog, the file picker or a fingerprint prompt open, Nativella answers first with a page that waits. Once PHP is done, that page loads the same page again for a `GET`, or the form's page for a `POST`. The response PHP finally gives is dropped, so a redirect after a form is lost, but not the form's work. A `fetch()` or an XHR gets a 504 instead, even one that asks for HTML, as Turbo does.
- There is no adaptive icon. The launcher icon is a plain one, which launchers that shape icons, such as the Pixel one, shrink onto a white shape. There is no round icon either, nor a monochrome one for themed icons.
- iOS apps have the template's icon. The `icon` of `extra.nativella` does not reach the iOS app yet.
- There is no Google Play bundle. `nativella android` writes APKs, to install with `adb` or to open on the phone. Google Play asks for an Android App Bundle (AAB), which a Gradle build, in a Docker image, will make. Signing keys are EC P-256 keys in PEM files, and Java keystores are not supported yet.
- Phone APIs are few: [haptics, geolocation, biometrics, a barcode scanner, NFC tags and the share sheet](phone-apis.md). There is no photo, video or microphone API and no push notifications yet, but the pages have the camera and the microphone with `getUserMedia()`.
- iOS is experimental. What the app writes reaches the system log in debug builds only. An [app for devices](#for-devices) has run on an iPhone, but no phone API has been tried.
- iOS apps get every entitlement of their profile (those of the capabilities of their App ID, as the Apple Developer website lists them), as re-signing tools give them, not the ones the app needs. So the entitlement an API needs, such as NFC Tag Reading for [`Nfc`](phone-apis.md#nfc), comes from the profile: turn the capability on for an explicit App ID. This is untested.
- iOS apps link every phone API. App Store Connect may refuse an app whose code can use the location or Face ID without the reason in its `Info.plist` (ITMS-90683), which only the APIs it asks for have.
- iOS apps have no nested code. `nativella ios` signs the executable and seals the other files. Frameworks and app extensions, which the template has none of, would need signing of their own.
