//! The templates of `nativella android` and `nativella ios`, when the command
//! is given none (`--template`): those of the release of its own version,
//! downloaded once into the user's cache directory. A release is immutable,
//! so the template of a version never changes: a cached one is used as it is,
//! offline too, and a new version of Nativella downloads its own. The link
//! kit of `nativella build` comes from the release the same way (see
//! link_kit.rs).
//!
//! A template becomes the application, so a download is checked before it
//! takes its place in the cache: against the attestation of the release,
//! which GitHub signs, with the GitHub command (`gh release verify`), when it
//! can; against the checksums of the release (`SHA256SUMS-<platform>`)
//! otherwise.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::notices;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// `https://github.com/lyrixx/nativella`, from the root Cargo.toml.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Far above the files of a release: about 80 MB for the template of
/// Android, 25 MB for those of iOS, 20 MB for the link kit.
const DOWNLOAD_LIMIT: u64 = 1024 * 1024 * 1024;
const CHECKSUMS_LIMIT: u64 = 64 * 1024;

/// A template of a release, named as .github/workflows/release.yml names it,
/// with its checksum in the file .castor/mobile.php writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    Android,
    IosSimulator,
    IosDevice,
}

/// A file of the release of this version, and what the messages call it.
pub(crate) struct Asset {
    /// As .github/workflows/release.yml names it.
    pub(crate) name: String,
    /// The file of the release that holds its checksum.
    pub(crate) checksums: String,
    /// What it is: "template".
    pub(crate) what: &'static str,
    /// The option that gives one instead of the release's: "--template".
    pub(crate) option: &'static str,
}

impl Template {
    fn asset(self) -> Asset {
        Asset {
            name: self.name().to_owned(),
            checksums: self.checksums().to_owned(),
            what: "template",
            option: "--template",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Android => "nativella-android-template-arm64.apk",
            Self::IosSimulator => "nativella-ios-template-iphonesimulator-arm64.zip",
            Self::IosDevice => "nativella-ios-template-iphoneos-arm64.zip",
        }
    }

    /// The file of the release that holds its checksum.
    fn checksums(self) -> &'static str {
        match self {
            Self::Android => "SHA256SUMS-android",
            Self::IosSimulator | Self::IosDevice => "SHA256SUMS-ios",
        }
    }
}

/// The template of this version of Nativella: the cached one, or the one of
/// its release, downloaded into the cache.
pub fn path(template: Template) -> io::Result<PathBuf> {
    if is_development_build()? {
        return Err(io::Error::other(format!(
            "--template is missing. This nativella is a development build, whose code may differ from the one of the release {VERSION}: give it a template built from the same code (castor mobile:android-template, castor mobile:ios-template)."
        )));
    }
    let cache = dirs::cache_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "The user has no cache directory."))?
        .join("nativella")
        .join("templates");
    let path = cache.join(VERSION).join(template.name());
    if path.is_file() {
        eprintln!("Using the template {}.", path.display());
        return Ok(path);
    }

    download(&template.asset(), &path)?;
    remove_earlier_versions(&cache);

    Ok(path)
}

/// Whether this nativella is a development build, whose code may differ from
/// the one of the release of its version: it has no notices.
pub(crate) fn is_development_build() -> io::Result<bool> {
    Ok(notices::text()?.is_none())
}

/// Downloads `asset` to `path`, once checked.
pub(crate) fn download(asset: &Asset, path: &Path) -> io::Result<()> {
    let tag = format!("v{VERSION}");
    let expected = expected_digest(asset, &tag)?;
    let what = asset.what;
    let name = asset.name.as_str();

    let dir = path.parent().expect("A file in a directory.");
    fs::create_dir_all(dir)?;
    // Written aside, then renamed in place once checked: a download cut
    // halfway, or one that does not match, never passes for the template.
    let staging = dir.join(format!(".{name}.{}.part", std::process::id()));
    let result = fetch_to(&url(&tag, name), &staging, asset).and_then(|digest| {
        if digest != expected.digest {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "The download of {name} does not match {}: its SHA-256 is {digest}, not {}.",
                    expected.source, expected.digest
                ),
            ));
        }

        fs::rename(&staging, path)
    });
    if result.is_err()
        && let Err(error) = fs::remove_file(&staging)
        && error.kind() != io::ErrorKind::NotFound
    {
        eprintln!(
            "Warning: cannot remove the download {}: {error}.",
            staging.display()
        );
    }
    result?;
    eprintln!(
        "Checked the {what} against {}: {}.",
        expected.source,
        path.display()
    );

    Ok(())
}

/// The SHA-256 a template must have, and where it comes from.
struct Expected {
    /// In lowercase hexadecimal.
    digest: String,
    source: String,
}

/// The SHA-256 of `asset` that the attestation of the release `tag` says,
/// or, when gh cannot check it, the one of its checksums.
fn expected_digest(asset: &Asset, tag: &str) -> io::Result<Expected> {
    let checksums = asset.checksums.as_str();
    let what = asset.what;
    let name = asset.name.as_str();
    match attested_digest(name, tag) {
        Ok(Some(digest)) => {
            return Ok(Expected {
                digest,
                source: format!("the attestation of the release {tag}, with gh"),
            });
        }
        Ok(None) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("The attestation of the release {tag} does not list {name}."),
            ));
        }
        Err(reason) => eprintln!(
            "gh cannot check the attestation of the release {tag} ({reason}): checking the {what} against {checksums} instead."
        ),
    }

    let text = fetch_text(&url(tag, checksums), asset)?;
    let digest = checksum(&text, name).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{checksums} of the release {tag} has no checksum for {name}."),
        )
    })?;

    Ok(Expected {
        digest,
        source: format!("{checksums} of the release {tag}"),
    })
}

/// The SHA-256 of `asset` in the attestation of the release `tag`, which gh
/// verifies: `None` when the attestation does not list the asset. Errs with
/// the reason gh cannot tell: not installed, not logged in, too old to know
/// the attestations of releases, offline…
fn attested_digest(asset: &str, tag: &str) -> Result<Option<String>, String> {
    // The host too: gh may be set up for another one (GH_HOST).
    let repository = REPOSITORY.trim_start_matches("https://");
    let output = Command::new("gh")
        .args([
            "release", "verify", tag, "--repo", repository, "--format", "json",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => "it is not installed".to_owned(),
            _ => error.to_string(),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("it failed")
            .to_owned());
    }
    let verification: Verification = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("its answer is not the one expected: {error}"))?;

    Ok(attested(&verification, asset))
}

/// What `gh release verify --format json` prints, as far as it matters here:
/// the statement of the attestation it verified, whose subjects are the
/// assets of the release.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Verification {
    verification_result: VerificationResult,
}

#[derive(Deserialize)]
struct VerificationResult {
    statement: Statement,
}

#[derive(Deserialize)]
struct Statement {
    subject: Vec<Subject>,
}

/// An asset, or the tag, which has a URI rather than a name.
#[derive(Deserialize)]
struct Subject {
    name: Option<String>,
    digest: SubjectDigest,
}

#[derive(Deserialize)]
struct SubjectDigest {
    sha256: Option<String>,
}

fn attested(verification: &Verification, asset: &str) -> Option<String> {
    verification
        .verification_result
        .statement
        .subject
        .iter()
        .find(|subject| subject.name.as_deref() == Some(asset))
        .and_then(|subject| subject.digest.sha256.as_deref())
        .map(str::to_ascii_lowercase)
}

/// The checksum of `asset` in `checksums`, as `sha256sum` writes them:
/// `<digest>  <name>`, or `<digest> *<name>` in binary mode.
fn checksum(checksums: &str, asset: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let (digest, name) = line.split_once(' ')?;
        (name.trim_start_matches([' ', '*']) == asset).then(|| digest.to_ascii_lowercase())
    })
}

fn url(tag: &str, asset: &str) -> String {
    format!("{REPOSITORY}/releases/download/{tag}/{asset}")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .https_only(true)
        .build()
        .into()
}

/// Downloads `url`, `asset`, to `path`. Returns the SHA-256 of what it
/// wrote, in lowercase hexadecimal.
fn fetch_to(url: &str, path: &Path, asset: &Asset) -> io::Result<String> {
    let mut response = agent()
        .get(url)
        .call()
        .map_err(|error| download_error(url, asset, error))?;
    let size = response
        .body()
        .content_length()
        .map(|length| format!(" ({} MB)", length.div_ceil(1_000_000)))
        .unwrap_or_default();
    eprintln!("Downloading {url}{size}…");

    let failed = |error: io::Error| {
        io::Error::new(
            error.kind(),
            format!("The download of {url} failed: {error}."),
        )
    };
    let mut body = response
        .body_mut()
        .with_config()
        .limit(DOWNLOAD_LIMIT)
        .reader();
    let mut file = File::create(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let read = body.read(&mut buffer).map_err(failed)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
    }
    file.sync_all()?;

    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Downloads `url`, which the download of `asset` needs.
fn fetch_text(url: &str, asset: &Asset) -> io::Result<String> {
    agent()
        .get(url)
        .call()
        .map_err(|error| download_error(url, asset, error))?
        .body_mut()
        .with_config()
        .limit(CHECKSUMS_LIMIT)
        .read_to_string()
        .map_err(|error| download_error(url, asset, error))
}

fn download_error(url: &str, asset: &Asset, error: ureq::Error) -> io::Error {
    let (what, option) = (asset.what, asset.option);
    match error {
        ureq::Error::StatusCode(404) => io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{url} does not exist: the release of Nativella {VERSION} has no such {what}. Give one with {option}."
            ),
        ),
        error => io::Error::other(format!(
            "The download of {url} failed: {error}. Without a connection, download the {what} from the release elsewhere, and give it with {option}."
        )),
    }
}

/// Removes what the earlier versions of Nativella downloaded into `cache`,
/// in a directory named after their version: a template, or a link kit,
/// only goes with the nativella of its version.
pub(crate) fn remove_earlier_versions(cache: &Path) {
    let current = Version::parse(VERSION).expect("The version of the crate is a semantic one.");
    let entries = match fs::read_dir(cache) {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("Warning: cannot list {}: {error}.", cache.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let Some(version) = entry
            .file_name()
            .to_str()
            .and_then(|name| Version::parse(name).ok())
        else {
            continue;
        };
        if version < current
            && let Err(error) = fs::remove_dir_all(entry.path())
        {
            eprintln!(
                "Warning: cannot remove what Nativella {version} downloaded, in {}: {error}.",
                entry.path().display()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATES: [Template; 3] = [
        Template::Android,
        Template::IosSimulator,
        Template::IosDevice,
    ];

    #[test]
    fn the_templates_of_the_release() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let workflow = fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();
        // The tasks that build the templates write their checksums.
        let tasks = fs::read_to_string(root.join(".castor/mobile.php")).unwrap();

        for template in TEMPLATES {
            assert!(
                workflow.contains(&format!("--output=release/{}", template.name())),
                "release.yml does not publish {}",
                template.name()
            );
            assert!(
                tasks.contains(template.checksums()),
                ".castor/mobile.php does not write {}",
                template.checksums()
            );
        }
    }

    #[test]
    fn the_url_of_a_template() {
        assert_eq!(
            url("v0.7.1", Template::Android.name()),
            "https://github.com/lyrixx/nativella/releases/download/v0.7.1/nativella-android-template-arm64.apk"
        );
    }

    #[test]
    fn the_checksum_of_a_template() {
        // SHA256SUMS-ios of the release 0.7.1, one line in binary mode.
        let checksums = "\
0cc240dd1bada8c3771dd12e58948af8fbeb1668e251096cca9467f03b0f883b  THIRD_PARTY_NOTICES-ios-iphoneos.txt
3b0459db4922f6c861203184b034506f0c8996ac60568b49c46be2f2843d2485  nativella-ios-template-iphonesimulator-arm64.zip
9A61C3974A05F7D7A77D5121684197167408064BFE22964A5B850F6A355EDA2B *nativella-ios-template-iphoneos-arm64.zip
";

        assert_eq!(
            checksum(checksums, Template::IosSimulator.name()).as_deref(),
            Some("3b0459db4922f6c861203184b034506f0c8996ac60568b49c46be2f2843d2485")
        );
        assert_eq!(
            checksum(checksums, Template::IosDevice.name()).as_deref(),
            Some("9a61c3974a05f7d7a77d5121684197167408064bfe22964a5b850f6a355eda2b")
        );
        assert_eq!(checksum(checksums, Template::Android.name()), None);
        assert_eq!(checksum(checksums, "arm64.zip"), None);
    }

    #[test]
    fn the_digest_an_attestation_gives() {
        // What gh release verify v0.7.1 --format json printed, cut down.
        let output = r#"{
            "attestation": {"bundle": {"mediaType": "application/vnd.dev.sigstore.bundle.v0.3+json"}},
            "verificationResult": {
                "mediaType": "application/vnd.dev.sigstore.verificationresult+json;version=0.1",
                "statement": {
                    "_type": "https://in-toto.io/Statement/v1",
                    "subject": [
                        {"uri": "pkg:github/lyrixx/nativella@v0.7.1", "digest": {"sha1": "bb793953d1e9b62c0a37cc64ca3462f54fa65826"}},
                        {"name": "nativella-android-template-arm64.apk", "digest": {"sha256": "acfef862a256c06d36befcb85276e0a38edbbf16e2d7c7d171516b7fcbe61b8d"}}
                    ],
                    "predicateType": "https://in-toto.io/attestation/release/v0.1"
                }
            }
        }"#;
        let verification: Verification = serde_json::from_str(output).unwrap();

        assert_eq!(
            attested(&verification, Template::Android.name()).as_deref(),
            Some("acfef862a256c06d36befcb85276e0a38edbbf16e2d7c7d171516b7fcbe61b8d")
        );
        assert_eq!(attested(&verification, Template::IosDevice.name()), None);
    }

    #[test]
    fn the_templates_of_earlier_versions_go() {
        let cache = Path::new(env!("OUT_DIR")).join(format!("templates-{}", std::process::id()));
        let current = Version::parse(VERSION).unwrap();
        let earlier = Version::new(0, 1, 0);
        let later = Version::new(current.major + 1, 0, 0);
        for dir in [
            current.to_string(),
            earlier.to_string(),
            later.to_string(),
            "notes".to_owned(),
        ] {
            fs::create_dir_all(cache.join(dir)).unwrap();
        }

        remove_earlier_versions(&cache);

        let mut left: Vec<_> = fs::read_dir(&cache)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = vec![current.to_string(), later.to_string(), "notes".to_owned()];
        expected.sort();
        assert_eq!(left, expected);
        fs::remove_dir_all(&cache).unwrap();
    }
}
