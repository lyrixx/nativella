//! The PHP project to run, and how it describes itself: the `extra.nativella`
//! section of its `composer.json`.
//!
//! ```json
//! "extra": {
//!     "nativella": {
//!         "name": "Notes",
//!         "identifier": "dev.nativella.notes",
//!         "version": "1.2.0",
//!         "icon": "assets/icon.png",
//!         "window": { "title": "Notes", "width": 1000, "height": 700 },
//!         "deepLinks": ["notes"],
//!         "permissions": ["haptics"],
//!         "updates": { "endpoint": "https://notes.example/latest.json", "publicKey": "…" },
//!         "ini": { "post_max_size": "1G" },
//!         "locales": ["fr", "en"]
//!     }
//! }
//! ```
//!
//! Every key is optional. Keep in sync with the documentation in
//! docs/configuration.md.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A PHP project with a `public/index.php` front controller.
#[derive(Debug, Clone)]
pub struct Project {
    pub dir: PathBuf,
    pub manifest: Manifest,
}

/// What the desktop application is called, and how it starts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// The product name: window titles, menus, the autostart entry.
    pub name: String,
    /// A reverse domain name, unique to the application. It names the
    /// directories where the application keeps its data.
    pub identifier: String,
    /// A semantic version: `1.2.0`.
    pub version: String,
    /// A PNG file, relative to the project.
    pub icon: Option<PathBuf>,
    /// The options of the window opened when PHP opens none at boot, as for
    /// `window.open`.
    #[serde(default)]
    pub window: Map<String, Value>,
    /// URL schemes that open the application: `notes` for `notes://…`.
    #[serde(default)]
    pub deep_links: Vec<String>,
    /// The APIs of phones the application uses: mobile builds include them,
    /// and only them.
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// Where standalone executables find their updates.
    #[serde(default)]
    pub updates: Option<Updates>,
    /// php.ini settings, over Nativella's php.ini and the ones it sets at
    /// startup.
    #[serde(default)]
    pub ini: BTreeMap<String, String>,
    /// The languages whose ICU data the standalone executable carries, on
    /// Linux: all of them without it (see icu_data.rs).
    #[serde(default)]
    pub locales: Option<Vec<String>>,
    /// The PHP extensions the application ships with, linked by
    /// `nativella build` (see link_kit.rs). None: those of `nativella`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Vec<String>>,
}

/// Where the application publishes its releases, and the key that signs
/// them: see native/updater.rs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Updates {
    /// The URL of a JSON document in the format of Tauri's updater.
    pub endpoint: String,
    /// The minisign public key, as Tauri's signer prints it (base64), or
    /// as minisign writes it.
    pub public_key: String,
}

/// The enum of the APIs of phones, and the list of them all, from the same
/// names: none can be missing from the list.
macro_rules! permissions {
    ($(#[$attribute:meta])* $($permission:ident,)+) => {
        $(#[$attribute])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum Permission {
            $($permission,)+
        }

        impl Permission {
            /// Every API of phones.
            pub const ALL: &[Self] = &[$(Self::$permission,)+];
        }
    };
}

permissions! {
    /// An API of phones, or what the pages may use of the phone, which
    /// brings permissions to the Android manifest, the reason iOS gives the
    /// user to the Info.plist of iOS apps.
    ///
    /// Keep in sync with the features of Cargo.toml, PHONE_DOMAINS in
    /// native/mod.rs, android_permissions() in apk/mod.rs,
    /// usage_description() in ios/mod.rs and PHONE_APIS in
    /// .castor/mobile.php: `camera` and `microphone` are for the pages
    /// (see webview_permissions.rs), without a feature or a domain;
    /// `geolocation` is for both.
    BarcodeScanner,
    Biometrics,
    Camera,
    Geolocation,
    Haptics,
    Microphone,
    Nfc,
}

/// The `extra.nativella` section as written, before defaults apply.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Section {
    name: Option<String>,
    identifier: Option<String>,
    version: Option<String>,
    icon: Option<PathBuf>,
    #[serde(default)]
    window: Map<String, Value>,
    #[serde(default)]
    deep_links: Vec<String>,
    #[serde(default)]
    permissions: Vec<Permission>,
    updates: Option<Updates>,
    #[serde(default)]
    ini: Map<String, Value>,
    locales: Option<Vec<String>>,
    extensions: Option<Vec<String>>,
}

impl Project {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let dir = dir.canonicalize().map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "The project directory {} is not readable: {error}",
                    dir.display()
                ),
            )
        })?;

        let composer = dir.join("composer.json");
        let composer: Value = match fs::read(&composer) {
            Ok(content) => serde_json::from_slice(&content).map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is not valid JSON: {error}", composer.display()),
                )
            })?,
            // A plain site may have no composer.json at all.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Value::Null,
            Err(error) => return Err(error),
        };

        let section = match composer.pointer("/extra/nativella") {
            Some(section) => Section::deserialize(section).map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("The \"extra.nativella\" section of composer.json is invalid: {error}"),
                )
            })?,
            None => Section::default(),
        };

        let manifest = Manifest::from_section(section, &composer, &dir)?;

        Ok(Self { dir, manifest })
    }

    pub fn icon(&self) -> Option<PathBuf> {
        self.manifest.icon.as_ref().map(|icon| self.dir.join(icon))
    }
}

impl Manifest {
    fn from_section(section: Section, composer: &Value, dir: &Path) -> io::Result<Self> {
        // "acme/notes" in composer.json, or the directory name.
        let slug = composer
            .get("name")
            .and_then(Value::as_str)
            .and_then(|name| name.rsplit('/').next())
            .map(str::to_owned)
            .or_else(|| {
                dir.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "app".to_owned());

        let name = section.name.unwrap_or_else(|| title_case(&slug));
        validate_name(&name)?;
        let identifier = section
            .identifier
            .unwrap_or_else(|| format!("dev.nativella.{}", identifier_segment(&slug)));
        validate_identifier(&identifier)?;

        let version = semantic_version(
            &section
                .version
                .or_else(|| {
                    composer
                        .get("version")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "0.1.0".to_owned()),
        )?;

        for scheme in &section.deep_links {
            validate_scheme(scheme)?;
        }
        if let Some(updates) = &section.updates {
            validate_endpoint(&updates.endpoint)?;
        }
        let ini = section
            .ini
            .into_iter()
            .map(|(name, value)| ini_setting(name, &value))
            .collect::<io::Result<_>>()?;
        for language in section.locales.iter().flatten() {
            validate_language(language)?;
        }

        Ok(Self {
            name,
            identifier,
            version,
            icon: section.icon,
            window: section.window,
            deep_links: section.deep_links,
            permissions: section.permissions,
            updates: section.updates,
            ini,
            locales: section.locales,
            extensions: section.extensions,
        })
    }
}

/// The name goes under the icon of the application, and in one line of its
/// desktop entry and of the control file of its Debian package.
fn validate_name(name: &str) -> io::Result<()> {
    if !name.trim().is_empty() && !name.contains(char::is_control) {
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "{name:?} cannot name an application: set extra.nativella.name in composer.json to a name, on one line."
        ),
    ))
}

/// The identifier names directories: keep it to what a reverse domain name
/// may contain, so that it can never escape them.
fn validate_identifier(identifier: &str) -> io::Result<()> {
    let valid = !identifier.is_empty()
        && identifier.split('.').all(|segment| {
            !segment.is_empty()
                && segment
                    .chars()
                    .all(|char| char.is_ascii_alphanumeric() || char == '-')
        });

    if valid {
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "The identifier \"{identifier}\" is not a reverse domain name (letters, digits and dashes, separated by dots)."
        ),
    ))
}

/// `version` as a semantic version, which updates compare: `1.2` and `1`
/// stand for `1.2.0` and `1.0.0`, as Android and iOS number them (see
/// apk/mod.rs and ios/mod.rs).
fn semantic_version(version: &str) -> io::Result<String> {
    let (core, suffix) = version.split_at(version.find(['-', '+']).unwrap_or(version.len()));
    let padding = match core.split('.').count() {
        1 => ".0.0",
        2 => ".0",
        _ => "",
    };

    Version::parse(&format!("{core}{padding}{suffix}"))
        .map(|version| version.to_string())
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "The version \"{version}\" is not a semantic version, as 1.2.0: {error}. Set the version of extra.nativella in composer.json."
                ),
            )
        })
}

/// RFC 3986: a letter, then letters, digits, `+`, `-` and `.`. The web ones
/// would hand every link of the system to the application.
fn validate_scheme(scheme: &str) -> io::Result<()> {
    let valid = scheme.starts_with(|char: char| char.is_ascii_lowercase())
        && scheme
            .chars()
            .all(|char| char.is_ascii_lowercase() || char.is_ascii_digit() || "+-.".contains(char))
        && !matches!(scheme, "file" | "http" | "https" | "mailto");

    if valid {
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "\"{scheme}\" cannot be a deep link scheme: use lowercase letters, digits, \"+\", \"-\" and \".\", starting with a letter, and not a web scheme."
        ),
    ))
}

/// A setting of `ini`: a name as php.ini writes them, and a string, a number
/// or a boolean, as PHP reads `1` and `0`. The runtime quotes the value; the
/// name goes as it is, so it must not end the line or hold an `=`.
fn ini_setting(name: String, value: &Value) -> io::Result<(String, String)> {
    let valid_name = !name.is_empty()
        && name
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || "_.-".contains(char));
    if !valid_name {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "\"{name}\" cannot name a php.ini setting in extra.nativella.ini: use letters, digits, \"_\", \".\" and \"-\"."
            ),
        ));
    }

    let value = match value {
        Value::String(value) => value.clone(),
        Value::Number(value) => value.to_string(),
        Value::Bool(value) => if *value { "1" } else { "0" }.to_owned(),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "The php.ini setting \"{name}\" in extra.nativella.ini is {value}: give a string, a number or a boolean."
                ),
            ));
        }
    };

    Ok((name, value))
}

/// A language of `locales`, as ICU names them: two or three lowercase
/// letters, `fr`, `fil`. Its regions and scripts come with it.
fn validate_language(language: &str) -> io::Result<()> {
    if (2..=3).contains(&language.len()) && language.bytes().all(|byte| byte.is_ascii_lowercase()) {
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "\"{language}\" in extra.nativella.locales is not a language: give its code, as \"fr\" or \"en\", which keeps every French or English locale."
        ),
    ))
}

/// Releases come over HTTPS: the signature proves who made them, not that
/// they are the latest. Plain HTTP is for testing, on this machine.
fn validate_endpoint(endpoint: &str) -> io::Result<()> {
    let local = [
        "http://localhost:",
        "http://localhost/",
        "http://127.0.0.1:",
        "http://127.0.0.1/",
    ];
    if endpoint.starts_with("https://") || local.iter().any(|prefix| endpoint.starts_with(prefix)) {
        return Ok(());
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("The updates endpoint \"{endpoint}\" must be an HTTPS URL."),
    ))
}

fn identifier_segment(slug: &str) -> String {
    let segment: String = slug
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() {
                char.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let segment = segment.trim_matches('-');

    if segment.is_empty() {
        "app".to_owned()
    } else {
        segment.to_owned()
    }
}

fn title_case(slug: &str) -> String {
    slug.split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest(composer: Value) -> io::Result<Manifest> {
        let section = match composer.pointer("/extra/nativella") {
            Some(section) => Section::deserialize(section).unwrap(),
            None => Section::default(),
        };

        Manifest::from_section(section, &composer, Path::new("/projects/my-site"))
    }

    #[test]
    fn defaults_come_from_the_package_name() {
        let manifest = manifest(json!({ "name": "acme/note-taker" })).unwrap();

        assert_eq!(manifest.name, "Note Taker");
        assert_eq!(manifest.identifier, "dev.nativella.note-taker");
        assert_eq!(manifest.version, "0.1.0");
    }

    #[test]
    fn defaults_come_from_the_directory_without_composer_json() {
        let manifest = manifest(Value::Null).unwrap();

        assert_eq!(manifest.name, "My Site");
        assert_eq!(manifest.identifier, "dev.nativella.my-site");
    }

    #[test]
    fn the_section_wins() {
        let manifest = manifest(json!({
            "name": "acme/notes",
            "version": "2.0.0",
            "extra": { "nativella": {
                "name": "Acme Notes",
                "identifier": "com.acme.notes",
                "window": { "width": 400 },
            } },
        }))
        .unwrap();

        assert_eq!(manifest.name, "Acme Notes");
        assert_eq!(manifest.identifier, "com.acme.notes");
        assert_eq!(manifest.version, "2.0.0");
        assert_eq!(manifest.window.get("width"), Some(&json!(400)));
    }

    #[test]
    fn rejects_a_name_that_is_empty_or_not_on_one_line() {
        for name in ["", "  ", "Notes\nPro", "Notes\tPro"] {
            let error =
                manifest(json!({ "extra": { "nativella": { "name": name } } })).unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{name:?}");
            assert!(error.to_string().contains("extra.nativella.name"));
        }
        // A package name that title case makes nothing of.
        assert!(manifest(json!({ "name": "acme/_" })).is_err());
    }

    #[test]
    fn versions_are_semantic() {
        let version = |version: &str| {
            manifest(json!({ "extra": { "nativella": { "version": version } } }))
                .map(|manifest| manifest.version)
        };

        assert_eq!(version("1.2.0").unwrap(), "1.2.0");
        assert_eq!(version("2.3.4-beta.1+abc").unwrap(), "2.3.4-beta.1+abc");
        assert_eq!(version("1.2").unwrap(), "1.2.0");
        assert_eq!(version("3").unwrap(), "3.0.0");
        assert_eq!(version("3-rc.1").unwrap(), "3.0.0-rc.1");
        for invalid in ["v1.2.0", "1.x", "1.2.3.4", "", "dev-main"] {
            assert_eq!(
                version(invalid).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{invalid}"
            );
        }
        assert_eq!(
            manifest(json!({ "version": "dev-main" }))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn deep_link_schemes_are_checked() {
        let parsed = manifest(
            json!({ "extra": { "nativella": { "deepLinks": ["notes", "acme.notes+v2"] } } }),
        )
        .unwrap();
        assert_eq!(parsed.deep_links, ["notes", "acme.notes+v2"]);

        for scheme in ["https", "Notes", "2notes", "no tes", ""] {
            let error = manifest(json!({ "extra": { "nativella": { "deepLinks": [scheme] } } }))
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{scheme}");
        }
    }

    #[test]
    fn ini_settings_are_strings() {
        let parsed = manifest(json!({ "extra": { "nativella": { "ini": {
            "post_max_size": "1G",
            "opcache.memory_consumption": 256,
            "opcache.enable": false,
            "session.cookie_samesite": "Strict",
        } } } }))
        .unwrap();
        assert_eq!(
            parsed.ini,
            BTreeMap::from(
                [
                    ("opcache.enable", "0"),
                    ("opcache.memory_consumption", "256"),
                    ("post_max_size", "1G"),
                    ("session.cookie_samesite", "Strict"),
                ]
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
            )
        );

        for name in ["", "memory_limit=1G\nmemory_limit", "a b", "[PHP]"] {
            let error = manifest(json!({ "extra": { "nativella": { "ini": { name: "1" } } } }))
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{name}");
        }
        for value in [json!(null), json!(["1G"]), json!({ "size": "1G" })] {
            let error = manifest(
                json!({ "extra": { "nativella": { "ini": { "post_max_size": value } } } }),
            )
            .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{value}");
        }
    }

    #[test]
    fn locales_are_languages() {
        assert_eq!(manifest(json!({})).unwrap().locales, None);
        assert_eq!(
            manifest(json!({ "extra": { "nativella": { "locales": ["fr", "fil"] } } }))
                .unwrap()
                .locales,
            Some(vec!["fr".to_owned(), "fil".to_owned()])
        );
        assert_eq!(
            manifest(json!({ "extra": { "nativella": { "locales": [] } } }))
                .unwrap()
                .locales,
            Some(Vec::new())
        );

        for language in ["en_GB", "FR", "f", "fran", ""] {
            let error = manifest(json!({ "extra": { "nativella": { "locales": [language] } } }))
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{language}");
        }
    }

    #[test]
    fn updates_come_over_https() {
        let updates = |endpoint: &str| {
            manifest(json!({ "extra": { "nativella": { "updates": {
                "endpoint": endpoint,
                "publicKey": "RWRaYr1+H4hOAQ",
            } } } }))
        };

        assert_eq!(
            updates("https://notes.example/latest.json")
                .unwrap()
                .updates,
            Some(Updates {
                endpoint: "https://notes.example/latest.json".to_owned(),
                public_key: "RWRaYr1+H4hOAQ".to_owned(),
            })
        );
        assert!(updates("http://127.0.0.1:8000/latest.json").is_ok());
        for endpoint in [
            "http://notes.example/latest.json",
            "http://localhost.example/",
            "ftp://notes",
        ] {
            assert_eq!(
                updates(endpoint).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{endpoint}"
            );
        }
    }

    #[test]
    fn rejects_an_identifier_that_is_not_a_domain_name() {
        for identifier in ["", "com..acme", "../../etc", "com/acme", "com.acme."] {
            let error = manifest(json!({ "extra": { "nativella": { "identifier": identifier } } }))
                .unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{identifier}");
        }
    }
}
