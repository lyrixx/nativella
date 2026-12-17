//! The `nativella` command, and the entry point of standalone applications.

use std::env;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nativella_lib::apk::{self, Key};
use nativella_lib::embedded::{self, LeftOut};
use nativella_lib::ios::{self, Identity};
use nativella_lib::link_kit::{self, Runtime};
use nativella_lib::prepare::{self, Prepared};
use nativella_lib::private_key::KEY_PASSWORD;
use nativella_lib::serve;
use nativella_lib::templates::{self, Template};
use nativella_lib::{Project, notices, output};

const USAGE: &str = "Usage:
  nativella run [<project-dir>]                    Run a PHP project as a desktop application
  nativella build [<project-dir>] [-o <output>] [--no-prepare] [--link-kit <kit>]
                                                   Build a standalone executable of the project,
                                                   an app (.app) on macOS
  nativella deb [<project-dir>] [-o <output>] [--no-prepare] [--link-kit <kit>]
                                                   Build a Debian package of the project (Linux)
  nativella android [<project-dir>] [--key <pem>] [-o <output>] [--template <apk>] [--no-prepare] [--qr]
                                                   Make an Android application (APK) of the project,
                                                   signed with the key, whose password, if it is
                                                   encrypted, is NATIVELLA_KEY_PASSWORD; --qr serves
                                                   it on the local network, behind a QR code to scan
                                                   with the phone
  nativella ios [<project-dir>] [--certificate <cer> --key <pem> --profile <mobileprovision>] [-o <output>] [--template <zip>] [--no-prepare]
                                                   Make an iOS app of the project, for the simulator,
                                                   or for devices (IPA), signed with the certificate
                                                   and its key, whose password, if it is encrypted, is
                                                   NATIVELLA_KEY_PASSWORD; or with a PKCS #12 file
                                                   (--certificate <p12>, without --key), whose
                                                   password is NATIVELLA_CERTIFICATE_PASSWORD
  nativella ios-csr --name <name> --email <email>  Make a private key, ios-key.pem, encrypted with
                                                   NATIVELLA_KEY_PASSWORD if it is set, and its
                                                   certificate signing request, ios.csr, for the
                                                   Apple Developer website
  nativella licenses                               Print the licenses of the software nativella contains
  nativella --version                              Print the version

The project directory defaults to the current one. build, deb, android and ios
package a copy of it, prepared with Composer: the dependencies without the
development ones, and the production environment of Symfony or Laravel.
--no-prepare packages the directory as it is. android and ios download the
template of the release of this version, once, into the cache directory,
unless --template gives one. On Linux, build and deb link a project that
names its PHP extensions (extra.nativella.extensions) with only them, of the
link kit of the release, downloaded the same way, unless --link-kit gives
one, its directory or its archive.
Documentation: https://nativella.dev/docs/";

/// The variable that holds the password of the certificate of `nativella
/// ios`, rather than an argument, which other users of the computer see.
const CERTIFICATE_PASSWORD: &str = "NATIVELLA_CERTIFICATE_PASSWORD";

/// What `nativella ios-csr` writes, in the current directory.
const IOS_KEY: &str = "ios-key.pem";
const IOS_REQUEST: &str = "ios.csr";

fn main() -> ExitCode {
    // A standalone application runs its own project, whatever its arguments:
    // they belong to the application (a second instance forwards them).
    match embedded::find() {
        Ok(Some(project)) => return run(project),
        Ok(None) => {}
        Err(error) => return fail(&format!("The embedded application cannot start: {error}")),
    }

    let mut args = env::args().skip(1);
    let command = args.next();

    match command.as_deref() {
        Some("run") => load(args.next()).map_or_else(|error| fail(&error), run),
        Some("build") => package(args, Package::Executable),
        Some("deb") => package(args, Package::Deb),
        Some("android") => package(args, Package::Android),
        Some("ios") => package(args, Package::Ios),
        Some("ios-csr") => ios_csr(args),
        Some("licenses") => licenses(),
        // Not in the usage: for castor nativella:build, which makes the
        // nativella command of the releases (see icu_data.rs).
        Some("attach-icu-data") => attach_icu_data(args),
        Some("-V" | "--version") => {
            println!("nativella {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        None | Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => fail(&format!("Unknown command \"{other}\".\n\n{USAGE}")),
    }
}

/// `nativella attach-icu-data <icudt.dat> -o <output>`.
fn attach_icu_data(mut args: impl Iterator<Item = String>) -> ExitCode {
    let (Some(data_file), Some("-o" | "--output"), Some(output), None) = (
        args.next(),
        args.next().as_deref(),
        args.next(),
        args.next(),
    ) else {
        return fail("Usage: nativella attach-icu-data <icudt.dat> -o <output>");
    };

    match nativella_lib::icu_data::attach(Path::new(&data_file), Path::new(&output)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("Cannot attach ICU's data: {error}")),
    }
}

fn load(dir: Option<String>) -> Result<Project, String> {
    let dir = dir.map_or_else(|| PathBuf::from("."), PathBuf::from);

    Project::load(&dir).map_err(|error| error.to_string())
}

fn run(project: Project) -> ExitCode {
    match nativella_lib::run(project, |builder| builder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

enum Package {
    /// A standalone executable: this one, with the project appended.
    Executable,
    /// A Debian package of the standalone executable.
    Deb,
    /// An Android application: the template APK, with the project.
    Android,
    /// An iOS app: a template app, with the project.
    Ios,
}

fn package(mut args: impl Iterator<Item = String>, package: Package) -> ExitCode {
    let mut dir = None;
    let mut output = None;
    let mut template = None;
    let mut kit = None;
    let mut key = None;
    let mut certificate = None;
    let mut profile = None;
    let mut as_is = false;
    let mut qr = false;
    while let Some(arg) = args.next() {
        let path = match arg.as_str() {
            "--no-prepare" => {
                as_is = true;
                continue;
            }
            "--qr" if matches!(package, Package::Android) => {
                qr = true;
                continue;
            }
            "-o" | "--output" => &mut output,
            "--template" if matches!(package, Package::Android | Package::Ios) => &mut template,
            "--link-kit" if matches!(package, Package::Executable | Package::Deb) => &mut kit,
            "--key" if matches!(package, Package::Android | Package::Ios) => &mut key,
            "--certificate" if matches!(package, Package::Ios) => &mut certificate,
            "--profile" if matches!(package, Package::Ios) => &mut profile,
            _ if dir.is_none() && !arg.starts_with('-') => {
                dir = Some(arg);
                continue;
            }
            _ => return fail(&format!("Unexpected argument \"{arg}\".\n\n{USAGE}")),
        };
        match args.next() {
            Some(value) => *path = Some(PathBuf::from(value)),
            None => return fail(&format!("{arg} takes a path.\n\n{USAGE}")),
        }
    }

    let project = match load(dir) {
        Ok(project) => project,
        Err(error) => return fail(&error),
    };
    let output = output.unwrap_or_else(|| {
        let name = output::package_name(&project.manifest);
        PathBuf::from("dist").join(match package {
            Package::Executable if cfg!(windows) => format!("{name}.exe"),
            #[cfg(target_os = "macos")]
            Package::Executable => {
                format!("{}.app", nativella_lib::macos::app_name(&project.manifest))
            }
            #[cfg(not(target_os = "macos"))]
            Package::Executable => name,
            Package::Deb => deb_name(&project),
            Package::Android => format!("{name}.apk"),
            // Signed for devices, or for the simulator.
            Package::Ios if certificate.is_some() => format!("{name}.ipa"),
            Package::Ios => format!("{name}.app"),
        })
    });

    eprintln!(
        "Packaging {} {} into {}…",
        project.manifest.name,
        project.manifest.version,
        output.display()
    );
    // Only the Linux nativella carries ICU's data apart (see icu_data.rs):
    // macOS and the templates of the phones link it.
    if project.manifest.locales.is_some()
        && (cfg!(not(target_os = "linux")) || matches!(package, Package::Android | Package::Ios))
    {
        eprintln!(
            "extra.nativella.locales applies to the executables and Debian packages of Linux only: this one carries every language."
        );
    }
    // Only the Linux nativella has a link kit (see link_kit.rs), which
    // link_kit::runtime() says elsewhere
    if project.manifest.extensions.is_some() && matches!(package, Package::Android | Package::Ios) {
        eprintln!("{}", link_kit::UNSUPPORTED);
    }
    let result = match package {
        // The notices first: they refuse to replace a file of the project.
        Package::Executable => link_kit::runtime(&project, kit.as_deref()).and_then(|runtime| {
            write_notices(&output, &runtime)?;
            Ok(Target::Executable(runtime))
        }),
        Package::Deb => link_kit::runtime(&project, kit.as_deref()).and_then(deb),
        Package::Android => android(template.as_deref(), key.as_deref()),
        Package::Ios => ios(
            template.as_deref(),
            certificate.as_deref(),
            key.as_deref(),
            profile.as_deref(),
        ),
    }
    // After what may be refused, before the work.
    .and_then(|target| {
        let prepared = if as_is {
            None
        } else {
            prepare::prepare(&project, &output)?
        };
        let mut left_out = make(
            prepared.as_ref().map_or(&project, Prepared::project),
            target,
            &output,
        )?;
        if let Some(prepared) = &prepared {
            left_out
                .local_overrides
                .extend(prepared.local_overrides.iter().cloned());
        }

        Ok(left_out)
    });

    match result {
        Ok(left_out) => {
            report(&left_out);
            eprintln!("Done: {}", output.display());
            if qr && let Err(error) = serve::serve(&output) {
                return fail(&format!("Cannot serve the APK: {error}"));
            }
            ExitCode::SUCCESS
        }
        Err(error) => fail(&format!("The packaging failed: {error}")),
    }
}

/// What to make, and what it is made of, once checked.
enum Target {
    Executable(Runtime),
    #[cfg(target_os = "linux")]
    Deb(Runtime),
    Android {
        template: PathBuf,
        key: Key,
    },
    Ios {
        template: PathBuf,
        identity: Option<Box<Identity>>,
    },
}

/// Makes `target` of `project`. Returns what it left out of the project.
fn make(project: &Project, target: Target, output: &Path) -> io::Result<LeftOut> {
    match target {
        Target::Executable(runtime) => executable(project, &runtime, output),
        #[cfg(target_os = "linux")]
        Target::Deb(runtime) => nativella_lib::deb::build(project, &runtime, output),
        Target::Android { template, key } => apk::package(project, &template, output, &key),
        Target::Ios { template, identity } => {
            ios::package(project, &template, output, identity.as_deref())
        }
    }
}

/// Lists what the packaging left out of the project, and why.
fn report(left_out: &LeftOut) {
    if !left_out.local_overrides.is_empty() {
        eprintln!(
            "Left out {}: local overrides never ship. The production environment goes in a file that does, like the .env.local.php that `composer dump-env prod` writes for Symfony, as the preparation of the project does.",
            left_out.local_overrides.join(", ")
        );
    }
    if !left_out.credentials.is_empty() {
        eprintln!(
            "Left out {}: private keys and credentials never ship, as anyone who has the application could read them.",
            left_out.credentials.join(", ")
        );
    }
    if !left_out.databases.is_empty() {
        eprintln!(
            "Left out {}: SQLite databases never ship. The application makes its own, in its data directory.",
            left_out.databases.join(", ")
        );
    }
    if !left_out.broken_links.is_empty() {
        eprintln!(
            "Left out {}: symbolic links to a file or a directory that does not exist.",
            left_out.broken_links.join(", ")
        );
    }
}

/// `notes_1.2.0_amd64.deb`, as Debian names its packages.
#[cfg(target_os = "linux")]
fn deb_name(project: &Project) -> String {
    let architecture = nativella_lib::deb::architecture().unwrap_or("unknown");

    format!(
        "{}_{}_{architecture}.deb",
        output::package_name(&project.manifest),
        nativella_lib::deb::version(&project.manifest)
    )
}

#[cfg(not(target_os = "linux"))]
fn deb_name(_project: &Project) -> String {
    String::new()
}

/// A Debian package.
#[cfg(target_os = "linux")]
fn deb(runtime: Runtime) -> io::Result<Target> {
    if notices::text()?.is_none() {
        eprintln!(
            "Warning: this nativella is a development build, linked to the PHP of this machine: the package will not run elsewhere. Build the packages you distribute with a release, or with castor nativella:build."
        );
    }

    Ok(Target::Deb(runtime))
}

/// The executable is a copy of this one: a package of Linux holds a
/// nativella of Linux.
#[cfg(not(target_os = "linux"))]
fn deb(_runtime: Runtime) -> io::Result<Target> {
    Err(io::Error::other(
        "Debian packages are built on Linux, with the nativella of Linux.",
    ))
}

/// Prints the third-party notices this executable carries.
fn licenses() -> ExitCode {
    match notices::text() {
        Ok(Some(text)) => match io::stdout().write_all(text.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            // `nativella licenses | head` closes the pipe before the end.
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(error) => fail(&format!("The notices cannot be printed: {error}")),
        },
        Ok(None) => fail(
            "This nativella is a development build, without the notices of the software it contains: the releases have them, and so does castor nativella:build.",
        ),
        Err(error) => fail(&format!("The notices cannot be read: {error}")),
    }
}

/// Writes the third-party notices next to the standalone executable
/// `output`, which carries the same software as this one: they ship with
/// it.
fn write_notices(output: &Path, runtime: &Runtime) -> io::Result<()> {
    let Some(text) = runtime.notices()? else {
        eprintln!(
            "Warning: this nativella is a development build, without the notices of the software it contains: build the applications you distribute with a release, or with castor nativella:build."
        );
        return Ok(());
    };

    let path = notices::write_next_to(output, &text)?;
    eprintln!(
        "Wrote the licenses of the software the application contains to {}: distribute them with it.",
        path.display()
    );

    Ok(())
}

/// The standalone executable of `project`, of `runtime`.
#[cfg(not(target_os = "macos"))]
fn executable(project: &Project, runtime: &Runtime, output: &Path) -> io::Result<LeftOut> {
    embedded::build(project, runtime, output)
}

/// The standalone application of `project`: an app, on macOS.
#[cfg(target_os = "macos")]
fn executable(project: &Project, _runtime: &Runtime, output: &Path) -> io::Result<LeftOut> {
    nativella_lib::macos::package(project, output)
}

/// An APK, made from `template`, or the template of the release, and signed
/// with the key in `key`, or the debug key.
fn android(template: Option<&Path>, key: Option<&Path>) -> io::Result<Target> {
    let key = match key {
        Some(key) => Key::load(key, env::var(KEY_PASSWORD).ok().as_deref())?,
        None => {
            let key = Key::debug()?;
            eprintln!(
                "Signing with the debug key of this computer, {}: to publish the application, sign it with a key of your own (--key).",
                key.path().display()
            );
            key
        }
    };
    // After the key, which may be refused: before a download.
    let template = match template {
        Some(template) => template.to_owned(),
        None => templates::path(Template::Android)?,
    };

    Ok(Target::Android { template, key })
}

/// An iOS app, made from `template`, or the template of the release: for
/// the simulator, or for devices, signed with `certificate`, and its key in
/// `key` unless it is a PKCS #12 file, and `profile`.
fn ios(
    template: Option<&Path>,
    certificate: Option<&Path>,
    key: Option<&Path>,
    profile: Option<&Path>,
) -> io::Result<Target> {
    let identity = match (certificate, profile) {
        (None, None) if key.is_some() => {
            return Err(io::Error::other(
                "--key goes with --certificate and --profile: it is the private key of the certificate.",
            ));
        }
        (None, None) => None,
        (Some(certificate), Some(profile)) => Some(match key {
            Some(key) => Identity::load_with_key(
                certificate,
                key,
                env::var(KEY_PASSWORD).ok().as_deref(),
                profile,
            )?,
            None => Identity::load(
                certificate,
                &env::var(CERTIFICATE_PASSWORD).unwrap_or_default(),
                profile,
            )?,
        }),
        _ => {
            return Err(io::Error::other(
                "--certificate and --profile go together: the certificate signs the app, the provisioning profile lets it run on devices.",
            ));
        }
    };
    // After the identity, which may be refused: before a download.
    let template = match (template, &identity) {
        (Some(template), _) => template.to_owned(),
        (None, None) => templates::path(Template::IosSimulator)?,
        (None, Some(_)) => templates::path(Template::IosDevice)?,
    };

    Ok(Target::Ios {
        template,
        identity: identity.map(Box::new),
    })
}

/// Writes a private key and its certificate signing request, for the Apple
/// Developer website to issue a certificate of developer for.
fn ios_csr(mut args: impl Iterator<Item = String>) -> ExitCode {
    let mut name = None;
    let mut email = None;
    while let Some(arg) = args.next() {
        let value = match arg.as_str() {
            "--name" => &mut name,
            "--email" => &mut email,
            _ => return fail(&format!("Unexpected argument \"{arg}\".\n\n{USAGE}")),
        };
        match args.next() {
            Some(next) => *value = Some(next),
            None => return fail(&format!("{arg} takes a value.\n\n{USAGE}")),
        }
    }
    let (Some(name), Some(email)) = (name, email) else {
        return fail(&format!(
            "ios-csr takes --name and --email, which the signing request carries, as Keychain Access asks for them.\n\n{USAGE}"
        ));
    };
    let password = env::var(KEY_PASSWORD)
        .ok()
        .filter(|password| !password.is_empty());

    if let Err(error) = ios::signing_request::write(
        Path::new(IOS_KEY),
        Path::new(IOS_REQUEST),
        &name,
        &email,
        password.as_deref(),
    ) {
        return fail(&format!("The signing request failed: {error}"));
    }
    let encryption = match password {
        Some(_) => format!("encrypted with {KEY_PASSWORD}"),
        None => format!("not encrypted, readable by you only (set {KEY_PASSWORD} to encrypt it)"),
    };
    eprintln!(
        "Wrote {IOS_KEY}, the private key, {encryption}: keep it, as the certificate is of no use without it."
    );
    eprintln!(
        "Wrote {IOS_REQUEST}, the certificate signing request. On the Apple Developer website, in Certificates, add an Apple Development certificate (Apple Distribution for the App Store) for {IOS_REQUEST}, and download it. Then:
  nativella ios <project-dir> --certificate development.cer --key {IOS_KEY} --profile <profile>.mobileprovision"
    );

    ExitCode::SUCCESS
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");

    ExitCode::FAILURE
}
