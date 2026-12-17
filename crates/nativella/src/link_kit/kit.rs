//! The link kit, and the executables `nativella build` links of it (see
//! link_kit.rs). `castor nativella:build` writes the kit
//! (.castor/link-kit.php).

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use flate2::Compression;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Linked, Runtime};
use crate::project::Project;
use crate::templates::{self, Asset};

/// Keep in sync with FORMAT in .castor/link-kit.php
const FORMAT: u32 = 1;
const DESCRIPTION: &str = "link-kit.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What a runtime of the cache records of its link, next to it.
const RECORD: &str = "runtime.json";

/// The runtime of `project`, linked with the extensions it names,
/// `requested`, from the link kit `kit`, or else from the one of the release.
pub(super) fn runtime(
    project: &Project,
    requested: &[String],
    kit: Option<&Path>,
) -> io::Result<Runtime> {
    let kit = match kit {
        Some(path) => Kit::local(path)?,
        None => Kit::release()?,
    };
    let extensions = kit.select(requested, &composer_requirements(&project.dir)?)?;

    kit.runtime(&extensions).map(Runtime::Linked)
}

/// What `castor nativella:build` writes: link-kit.json.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Description {
    format: u32,
    nativella_version: String,
    php_version: String,
    platform: String,
    /// GNU ld, by its path in the kit, `bin/ld`, with the libraries it
    /// loads in `lib/`, next to it.
    linker: String,
    /// The name of the data of its ICU, `icudt79l`, which the `nativella`
    /// command carries.
    icu_data: Option<String>,
    /// In the order PHP registers them.
    extensions: Vec<Extension>,
    /// What PHP always has.
    mandatory: Vec<String>,
    /// The arguments of the linker, with `{kit}`, `{objects}` and
    /// `{output}`.
    link: Vec<String>,
    /// The source of each static library, by its path in the kit: `sqlite`
    /// for `php/lib/libsqlite3.a`.
    archives: BTreeMap<String, String>,
    notices: Notices,
    /// The SHA-256 of each file of the kit, by its path in the kit.
    files: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Extension {
    name: String,
    /// Its `zend_module_entry`: `mbstring_module_entry`,
    /// `basic_functions_module` for standard.
    symbol: String,
    /// The member of libphp.a that defines it: `mbstring.o`.
    object: String,
    requires: Vec<String>,
}

/// The third-party notices of the executables of the kit, in parts: an
/// executable keeps those of what it links. Laid out as write() does in
/// .castor/notices.php.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notices {
    /// The title, and what the notices are about.
    head: String,
    /// The code under the GNU LGPL.
    lgpl: Option<Lgpl>,
    sections: Vec<Section>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lgpl {
    intro: String,
    components: Vec<Part>,
    outro: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    title: String,
    parts: Vec<Part>,
}

/// A piece of the notices: of an extension, of the source of a library, or
/// of every executable.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    text: String,
    extension: Option<String>,
    source: Option<String>,
}

/// What a runtime of the cache records of its link.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    extensions: Vec<String>,
    icu_data: Option<String>,
}

struct Kit {
    dir: PathBuf,
    /// link-kit.json as it is: what the cache key digests.
    raw: Vec<u8>,
    description: Description,
}

impl Kit {
    /// The kit of the release of this nativella: the cached one, or the one
    /// of the release, downloaded into the cache.
    fn release() -> io::Result<Self> {
        if templates::is_development_build()? {
            return Err(io::Error::other(format!(
                "extra.nativella.extensions needs a link kit. This nativella is a development build, whose code may differ from the one of the release {VERSION}: give it the link kit built with it, with --link-kit (castor nativella:build writes it into dist/)."
            )));
        }

        let platform = platform();
        let name = format!("nativella-link-kit-{platform}");
        let cache = cache_dir()?.join("link-kits");
        let dir = cache.join(VERSION).join(&name);
        if dir.join(DESCRIPTION).is_file() {
            eprintln!("Using the link kit {}.", dir.display());
            return Self::open(&dir);
        }

        let archive = cache.join(VERSION).join(format!("{name}.tar.xz"));
        templates::download(
            &Asset {
                name: format!("{name}.tar.xz"),
                checksums: format!("SHA256SUMS-{platform}"),
                what: "link kit",
                option: "--link-kit",
            },
            &archive,
        )?;
        let extracted = extract(&archive, &dir);
        if let Err(error) = fs::remove_file(&archive) {
            eprintln!("Warning: cannot remove {}: {error}.", archive.display());
        }
        extracted?;
        templates::remove_earlier_versions(&cache);

        Self::open(&dir)
    }

    /// The kit `path`: its directory, or its archive, extracted once into
    /// the cache.
    fn local(path: &Path) -> io::Result<Self> {
        if path.is_dir() {
            return Self::open(path);
        }

        let digest = sha256(path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "--link-kit takes the directory of a link kit, or its archive: {}: {error}",
                    path.display()
                ),
            )
        })?;
        let dir = cache_dir()?
            .join("link-kits")
            .join(VERSION)
            .join(format!("local-{}", &digest[..16]));
        if !dir.join(DESCRIPTION).is_file() {
            extract(path, &dir)?;
        }

        Self::open(&dir)
    }

    fn open(dir: &Path) -> io::Result<Self> {
        // As the linker names its files in the map (see sources())
        let dir = dir.canonicalize().map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{} is not a link kit: {error}", dir.display()),
            )
        })?;
        let path = dir.join(DESCRIPTION);
        let raw = fs::read(&path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{} is not a link kit: {error}", dir.display()),
            )
        })?;
        let description: Description = serde_json::from_slice(&raw).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} is not the link kit of this nativella: {error}",
                    path.display()
                ),
            )
        })?;
        check(&description)?;

        Ok(Self {
            dir,
            raw,
            description,
        })
    }

    /// The extensions to link, in the order PHP registers them: `requested`,
    /// what they require, and what PHP always has. `required` are the
    /// extensions the Composer packages of the project require, with the
    /// package that does.
    fn select(
        &self,
        requested: &[String],
        required: &BTreeMap<String, String>,
    ) -> io::Result<Vec<String>> {
        let by_name: BTreeMap<&str, &Extension> = self
            .description
            .extensions
            .iter()
            .map(|extension| (extension.name.as_str(), extension))
            .collect();

        let unknown: Vec<&str> = requested
            .iter()
            .map(String::as_str)
            .filter(|name| !by_name.contains_key(name))
            .collect();
        if !unknown.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "extra.nativella.extensions names extensions the link kit does not have: {}. It has: {}.",
                    unknown.join(", "),
                    by_name.keys().copied().collect::<Vec<_>>().join(", ")
                ),
            ));
        }

        let mut selected: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&str> = requested
            .iter()
            .map(String::as_str)
            .chain(self.description.mandatory.iter().map(String::as_str))
            .collect();
        while let Some(name) = pending.pop() {
            let extension = by_name.get(name).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("The link kit is invalid: it needs {name}, which it does not have."),
                )
            })?;
            if selected.insert(extension.name.as_str()) {
                pending.extend(extension.requires.iter().map(String::as_str));
            }
        }

        let missing: Vec<String> = required
            .iter()
            .filter(|(extension, _)| !selected.contains(composer_alias(extension)))
            .map(|(extension, package)| format!("{extension} ({package})"))
            .collect();
        if !missing.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "The Composer packages of the project require extensions that extra.nativella.extensions leaves out: {}. Add them to the list.",
                    missing.join(", ")
                ),
            ));
        }

        let added: Vec<&str> = selected
            .iter()
            .copied()
            .filter(|name| !requested.iter().any(|requested| requested == name))
            .filter(|name| {
                !self
                    .description
                    .mandatory
                    .iter()
                    .any(|mandatory| mandatory == name)
            })
            .collect();
        if !added.is_empty() {
            eprintln!(
                "The extensions of extra.nativella.extensions require {} too.",
                added.join(", ")
            );
        }

        Ok(self
            .description
            .extensions
            .iter()
            .filter(|extension| selected.contains(extension.name.as_str()))
            .map(|extension| extension.name.clone())
            .collect())
    }

    /// The executable linked with `extensions`: the cached one, or a new one.
    fn runtime(&self, extensions: &[String]) -> io::Result<Linked> {
        let mut digest = Sha256::new();
        digest.update(&self.raw);
        digest.update(extensions.join("\n"));
        let key = hex(&digest.finalize()[..8]);
        let runtimes = cache_dir()?.join("runtimes");
        let dir = runtimes
            .join(VERSION)
            .join(format!("{}-{key}", self.description.platform));

        let linked = |record: Record| Linked {
            dir: dir.clone(),
            icu_data: record.icu_data,
        };
        if dir.join("nativella").is_file()
            && let Ok(record) = fs::read(dir.join(RECORD))
            && let Ok(record) = serde_json::from_slice::<Record>(&record)
        {
            eprintln!(
                "Using {}, with the extensions {}.",
                dir.join("nativella").display(),
                extensions.join(", ")
            );
            return Ok(linked(record));
        }

        self.verify()?;
        let record = self.link(extensions, &dir)?;
        templates::remove_earlier_versions(&runtimes);

        Ok(linked(record))
    }

    /// Each file of the kit against its SHA-256 in link-kit.json.
    fn verify(&self) -> io::Result<()> {
        for (path, expected) in &self.description.files {
            if path
                .split('/')
                .any(|segment| segment == ".." || segment.is_empty())
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("The link kit names a file outside of it: {path}."),
                ));
            }
            let actual = sha256(&self.dir.join(path)).map_err(|error| {
                io::Error::new(error.kind(), format!("The link kit lacks {path}: {error}"))
            })?;
            if &actual != expected {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{path} of the link kit is not the one of link-kit.json: the kit is damaged, take it again."
                    ),
                ));
            }
        }

        Ok(())
    }

    /// Links the executable with `extensions` into `dir`, with the notices
    /// of what it links, in two links: the first one tells what the
    /// executable takes from the kit, the second one embeds their notices.
    fn link(&self, extensions: &[String], dir: &Path) -> io::Result<Record> {
        let started = Instant::now();
        // Its own directory: two builds at once each link their own
        let work = dir.join(format!(".link-{}", std::process::id()));
        fs::create_dir_all(&work)?;
        let result = self.link_in(extensions, dir, &work);
        if let Err(error) = fs::remove_dir_all(&work) {
            eprintln!("Warning: cannot remove {}: {error}.", work.display());
        }
        let record = result?;

        eprintln!(
            "Linked {} with PHP {} and the extensions {}, in {:.1} s.",
            dir.join("nativella").display(),
            self.description.php_version,
            extensions.join(", "),
            started.elapsed().as_secs_f64()
        );

        Ok(record)
    }

    fn link_in(&self, extensions: &[String], dir: &Path, work: &Path) -> io::Result<Record> {
        // The registration of the kit registers the modules the link takes:
        // those of the extensions
        let selection: Vec<String> = self
            .description
            .extensions
            .iter()
            .filter(|extension| extensions.contains(&extension.name))
            .map(|extension| format!("--undefined={}", extension.symbol))
            .collect();
        let selection: Vec<&Path> = selection.iter().map(Path::new).collect();

        let executable = work.join("nativella");
        let map = work.join("nativella.map");
        let mut map_option = std::ffi::OsString::from("-Map=");
        map_option.push(&map);
        self.run_link(
            &[&selection[..], &[Path::new(&map_option)]].concat(),
            &executable,
            work,
        )?;
        let map = fs::read_to_string(&map)?;
        let sources = self.sources(&map);
        if !sources.contains("php-src") {
            return Err(io::Error::other(
                "The map of the link does not say what it took from the link kit: the third-party notices of the application cannot list it.",
            ));
        }
        let extensions = self.linked(&map, extensions)?;

        let notices = self.description.notices.render(&extensions, &sources);
        let mut compressed = GzEncoder::new(Vec::new(), Compression::best());
        compressed.write_all(notices.as_bytes())?;
        let embedded = work.join("notices.o");
        fs::write(&embedded, notices_object(&compressed.finish()?))?;
        self.run_link(
            &[&selection[..], &[embedded.as_path()]].concat(),
            &executable,
            work,
        )?;

        let record = Record {
            extensions,
            icu_data: match sources.contains("icu") {
                true => Some(self.description.icu_data.clone().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "The link kit is invalid: it links ICU, but does not name its data.",
                    )
                })?),
                false => None,
            },
        };
        fs::write(dir.join(crate::notices::FILE), notices)?;
        fs::write(dir.join(RECORD), serde_json::to_vec(&record)?)?;
        // Last: the executable in place means the runtime is complete
        fs::rename(&executable, dir.join("nativella"))?;

        Ok(record)
    }

    /// Links the kit with `objects` into `output`.
    fn run_link(&self, objects: &[&Path], output: &Path, work: &Path) -> io::Result<()> {
        let arguments = work.join("link.args");
        fs::write(
            &arguments,
            response_file(&self.description.link, &self.dir, objects, output),
        )?;
        let mut argument = std::ffi::OsString::from("@");
        argument.push(&arguments);

        let linker = self.dir.join(&self.description.linker);
        let libraries = linker.with_file_name("lib");
        let output = Command::new(&linker)
            .arg(&argument)
            .env("LD_LIBRARY_PATH", &libraries)
            .output()
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!(
                        "Cannot run the linker of the link kit, {}: {error}.",
                        linker.display()
                    ),
                )
            })?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "The link failed ({}):\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim_end()
            )));
        }

        Ok(())
    }

    /// The sources of the libraries of the kit the link took code from, by
    /// its map: GNU ld names each member it takes as archive(member).
    fn sources(&self, map: &str) -> BTreeSet<String> {
        let prefix = format!("{}/", self.dir.display());
        let mut sources = BTreeSet::new();
        for line in map.lines() {
            let mut rest = line;
            while let Some(start) = rest.find(&prefix) {
                rest = &rest[start + prefix.len()..];
                let Some(end) = rest.find('(') else {
                    break;
                };
                if let Some(source) = self.description.archives.get(&rest[..end]) {
                    sources.insert(source.clone());
                }
                rest = &rest[end..];
            }
        }

        sources
    }

    /// The extensions the link took, by its map, in the order of PHP:
    /// `selected`, and those whose module came with code that another one
    /// uses.
    fn linked(&self, map: &str, selected: &[String]) -> io::Result<Vec<String>> {
        let library = format!("{}/php/lib/libphp.a(", self.dir.display());
        let linked: Vec<String> = self
            .description
            .extensions
            .iter()
            .filter(|extension| map.contains(&format!("{library}{})", extension.object)))
            .map(|extension| extension.name.clone())
            .collect();

        let missing: Vec<&str> = selected
            .iter()
            .filter(|name| !linked.contains(name))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return Err(io::Error::other(format!(
                "The link did not take the extensions {}: the link kit is invalid.",
                missing.join(", ")
            )));
        }
        let added: Vec<&str> = linked
            .iter()
            .filter(|name| !selected.contains(name))
            .map(String::as_str)
            .collect();
        if !added.is_empty() {
            eprintln!(
                "The link takes the extensions {} too, whose code the others use.",
                added.join(", ")
            );
        }

        Ok(linked)
    }
}

impl Notices {
    /// The notices of an executable that links `extensions`, and code of
    /// the libraries of `sources`.
    fn render(&self, extensions: &[String], sources: &BTreeSet<String>) -> String {
        let kept = |part: &&Part| match (&part.extension, &part.source) {
            (Some(extension), _) => extensions.contains(extension),
            (None, Some(source)) => sources.contains(source),
            (None, None) => true,
        };
        let conditional = |part: &&Part| part.extension.is_some() || part.source.is_some();

        let mut text = self.head.clone();
        if let Some(lgpl) = &self.lgpl {
            let components: String = lgpl
                .components
                .iter()
                .filter(kept)
                .map(|part| part.text.as_str())
                .collect();
            if !components.is_empty() {
                text.push('\n');
                text.push_str(&lgpl.intro);
                text.push_str(&components);
                text.push_str(&lgpl.outro);
            }
        }

        // A section of libraries goes with them
        let sections: Vec<(&str, String)> = self
            .sections
            .iter()
            .filter(|section| {
                !section.parts.iter().any(|part| conditional(&part))
                    || section
                        .parts
                        .iter()
                        .any(|part| conditional(&part) && kept(&part))
            })
            .map(|section| {
                (
                    section.title.as_str(),
                    section
                        .parts
                        .iter()
                        .filter(kept)
                        .map(|part| part.text.as_str())
                        .collect(),
                )
            })
            .collect();

        text.push_str("\nContents:\n");
        for (index, (title, _)) in sections.iter().enumerate() {
            writeln!(text, "  {}. {title}", index + 1).expect("A String takes it.");
        }
        let rule = "=".repeat(79);
        for (index, (title, body)) in sections.iter().enumerate() {
            write!(text, "\n\n{rule}\n{}. {title}\n{rule}\n\n{body}", index + 1)
                .expect("A String takes it.");
        }

        text
    }
}

/// The kit fits this nativella: its format, its version of Nativella, and
/// its platform.
fn check(description: &Description) -> io::Result<()> {
    let platform = platform();
    let mismatch = if description.format != FORMAT {
        Some(format!(
            "its format is {}, this nativella reads {FORMAT}",
            description.format
        ))
    } else if description.nativella_version != VERSION {
        Some(format!(
            "it is the kit of Nativella {}, this nativella is {VERSION}",
            description.nativella_version
        ))
    } else if description.platform != platform {
        Some(format!(
            "it is for {}, this machine is {platform}",
            description.platform
        ))
    } else {
        None
    };

    match mismatch {
        Some(mismatch) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "The link kit does not fit this nativella: {mismatch}. Take the kit of the release of this nativella, for this platform."
            ),
        )),
        None => Ok(()),
    }
}

/// The platform as the releases name their files: `linux-x86_64`.
fn platform() -> String {
    format!("{}-{}", env::consts::OS, env::consts::ARCH)
}

/// Where `nativella build` caches what it downloads and links.
fn cache_dir() -> io::Result<PathBuf> {
    Ok(dirs::cache_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "The user has no cache directory."))?
        .join("nativella"))
}

/// Extracts the archive of a kit, `archive`, a .tar.xz of its directory,
/// into `dir`.
fn extract(archive: &Path, dir: &Path) -> io::Result<()> {
    let started = Instant::now();
    let parent = dir.parent().expect("A directory in the cache.");
    fs::create_dir_all(parent)?;
    // Extracted aside, then renamed in place: an extraction cut halfway
    // never passes for the kit
    let staging = parent.join(format!(
        ".{}.{}.part",
        dir.file_name()
            .expect("A directory in the cache.")
            .to_string_lossy(),
        std::process::id()
    ));
    let result = unpack(archive, &staging, dir);
    if let Err(error) = fs::remove_dir_all(&staging)
        && error.kind() != io::ErrorKind::NotFound
    {
        eprintln!("Warning: cannot remove {}: {error}.", staging.display());
    }
    result?;

    eprintln!(
        "Extracted the link kit into {}, in {:.1} s.",
        dir.display(),
        started.elapsed().as_secs_f64()
    );

    Ok(())
}

fn unpack(archive: &Path, staging: &Path, dir: &Path) -> io::Result<()> {
    let not_a_kit = |reason: String| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} is not the archive of a link kit: {reason}",
                archive.display()
            ),
        )
    };
    let xz = lzma_rust2::XzReader::new(BufReader::new(File::open(archive)?), true);
    tar::Archive::new(xz)
        .unpack(staging)
        .map_err(|error| not_a_kit(error.to_string()))?;

    // Its one directory, nativella-link-kit-<platform>
    let entries = fs::read_dir(staging)?.collect::<Result<Vec<_>, _>>()?;
    let top = match entries.as_slice() {
        [entry] if entry.path().join(DESCRIPTION).is_file() => entry.path(),
        _ => {
            return Err(not_a_kit(format!(
                "it has no directory with {DESCRIPTION}."
            )));
        }
    };
    match fs::rename(&top, dir) {
        // Another build extracted it meanwhile
        Err(_) if dir.join(DESCRIPTION).is_file() => Ok(()),
        result => result,
    }
}

/// The SHA-256 of the file `path`, in lowercase hexadecimal.
fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }

    Ok(hex(&digest.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The extensions the Composer packages of the project require (`ext-*` of
/// composer.json, and of the packages of composer.lock), each with the first
/// package that does.
fn composer_requirements(dir: &Path) -> io::Result<BTreeMap<String, String>> {
    let mut required = BTreeMap::new();
    let mut add = |package: &str, requirements: Option<&Value>| {
        for name in requirements
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|requirements| requirements.keys())
        {
            if let Some(extension) = name.strip_prefix("ext-") {
                required
                    .entry(extension.to_lowercase())
                    .or_insert_with(|| package.to_owned());
            }
        }
    };

    if let Some(composer) = read_json(&dir.join("composer.json"))? {
        add("composer.json", composer.get("require"));
    }
    if let Some(lock) = read_json(&dir.join("composer.lock"))? {
        for package in lock
            .get("packages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = package.get("name").and_then(Value::as_str).unwrap_or("?");
            add(name, package.get("require"));
        }
    }

    Ok(required)
}

fn read_json(path: &Path) -> io::Result<Option<Value>> {
    let content = match fs::read(path) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };

    serde_json::from_slice(&content).map(Some).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not valid JSON: {error}", path.display()),
        )
    })
}

/// The extension behind the name Composer gives it: its module, lowercase,
/// spaces as dashes, which is the name of its directory but for opcache.
fn composer_alias(extension: &str) -> &str {
    match extension {
        "zend-opcache" => "opcache",
        extension => extension,
    }
}

/// The response file of the link: one argument a line, quoted as GNU ld
/// reads them.
fn response_file(link: &[String], kit: &Path, objects: &[&Path], output: &Path) -> String {
    let quote = |argument: &str| {
        format!(
            "\"{}\"\n",
            argument.replace('\\', "\\\\").replace('"', "\\\"")
        )
    };

    link.iter()
        .map(|argument| match argument.as_str() {
            "{objects}" => objects
                .iter()
                .map(|object| quote(&object.to_string_lossy()))
                .collect(),
            argument => quote(
                &argument
                    .replace("{kit}", &kit.to_string_lossy())
                    .replace("{output}", &output.to_string_lossy()),
            ),
        })
        .collect()
}

/// The object that defines the notices of the executable, `data`, gzipped,
/// between the symbols notices.rs reads, in the place of the weak ones of
/// the kit: an ELF relocatable file, 64-bit, little-endian, for this
/// machine, of one section of data and two symbols, without relocations.
fn notices_object(data: &[u8]) -> Vec<u8> {
    let machine: u16 = match env::consts::ARCH {
        "aarch64" => 183,
        _ => 62,
    };
    let names = b"\0nativella_notices\0nativella_notices_end\0";
    let sections = b"\0.rodata.nativella_notices\0.note.GNU-stack\0.symtab\0.strtab\0.shstrtab\0";
    let length = data.len() as u64;
    let symbols_offset = (64 + length).next_multiple_of(8);
    let names_offset = symbols_offset + 3 * 24;
    let sections_offset = names_offset + names.len() as u64;
    let headers_offset = (sections_offset + sections.len() as u64).next_multiple_of(8);

    let mut object = Vec::new();
    // The header: ELFCLASS64, ELFDATA2LSB, EV_CURRENT, ET_REL
    object.extend_from_slice(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");
    for (value, size) in [
        (1, 2),
        (u64::from(machine), 2),
        (1, 4),
        (0, 8),
        (0, 8),
        (headers_offset, 8),
        (0, 4),
        (64, 2),
        (0, 2),
        (0, 2),
        (64, 2),
        (6, 2),
        (5, 2),
    ] {
        object.extend_from_slice(&u64::to_le_bytes(value)[..size]);
    }
    object.extend_from_slice(data);
    object.resize(symbols_offset as usize, 0);
    // The symbols: the null one, then both, global and hidden, in the
    // section of the data
    object.extend_from_slice(&[0; 24]);
    for (name, info, value, size) in [(1u32, 0x11u8, 0u64, length), (19, 0x10, length, 0)] {
        object.extend_from_slice(&name.to_le_bytes());
        object.extend_from_slice(&[info, 2]);
        object.extend_from_slice(&1u16.to_le_bytes());
        object.extend_from_slice(&value.to_le_bytes());
        object.extend_from_slice(&size.to_le_bytes());
    }
    object.extend_from_slice(names);
    object.extend_from_slice(sections);
    object.resize(headers_offset as usize, 0);
    // The sections: name, type, flags, address, offset, size, link, info,
    // alignment, size of an entry
    let headers: [[u64; 10]; 6] = [
        [0; 10],
        [1, 1, 2, 0, 64, length, 0, 0, 1, 0],
        [27, 1, 0, 0, 64 + length, 0, 0, 0, 1, 0],
        [43, 2, 0, 0, symbols_offset, 3 * 24, 4, 1, 8, 24],
        [51, 3, 0, 0, names_offset, names.len() as u64, 0, 0, 1, 0],
        [
            59,
            3,
            0,
            0,
            sections_offset,
            sections.len() as u64,
            0,
            0,
            1,
            0,
        ],
    ];
    for header in headers {
        for (value, size) in header.into_iter().zip([4, 4, 8, 8, 8, 8, 4, 4, 8, 8]) {
            object.extend_from_slice(&value.to_le_bytes()[..size]);
        }
    }

    object
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit(extensions: &[(&str, &str, &[&str])]) -> Kit {
        Kit {
            dir: PathBuf::from("/kit"),
            raw: Vec::new(),
            description: Description {
                format: FORMAT,
                nativella_version: VERSION.to_owned(),
                php_version: "8.5.13".to_owned(),
                platform: platform(),
                linker: "bin/ld".to_owned(),
                icu_data: Some("icudt79l".to_owned()),
                extensions: extensions
                    .iter()
                    .map(|(name, symbol, requires)| Extension {
                        name: (*name).to_owned(),
                        symbol: (*symbol).to_owned(),
                        object: match *name {
                            "pdo" => "php_pdo.o".to_owned(),
                            "standard" => "basic_functions.o".to_owned(),
                            name => format!("{name}.o"),
                        },
                        requires: requires.iter().map(|name| (*name).to_owned()).collect(),
                    })
                    .collect(),
                mandatory: vec!["standard".to_owned()],
                link: Vec::new(),
                archives: BTreeMap::from([
                    ("php/lib/libphp.a".to_owned(), "php-src".to_owned()),
                    ("php/lib/libsqlite3.a".to_owned(), "sqlite".to_owned()),
                    ("php/lib/libxml2.a".to_owned(), "libxml2".to_owned()),
                ]),
                notices: Notices {
                    head: String::new(),
                    lgpl: None,
                    sections: Vec::new(),
                },
                files: BTreeMap::new(),
            },
        }
    }

    fn sample() -> Kit {
        kit(&[
            ("date", "date_module_entry", &[]),
            ("libxml", "libxml_module_entry", &[]),
            ("pdo", "pdo_module_entry", &[]),
            ("standard", "basic_functions_module", &[]),
            ("dom", "dom_module_entry", &["libxml"]),
            ("pdo_sqlite", "pdo_sqlite_module_entry", &["pdo"]),
            ("opcache", "accel_module_entry", &[]),
        ])
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn part(text: &str, extension: Option<&str>, source: Option<&str>) -> Part {
        Part {
            text: text.to_owned(),
            extension: extension.map(str::to_owned),
            source: source.map(str::to_owned),
        }
    }

    #[test]
    fn the_extensions_of_a_project_bring_what_they_require_in_the_order_of_php() {
        let selected = sample()
            .select(&names(&["pdo_sqlite", "dom"]), &BTreeMap::new())
            .unwrap();

        assert_eq!(
            selected,
            names(&["libxml", "pdo", "standard", "dom", "pdo_sqlite"])
        );
    }

    #[test]
    fn an_unknown_extension_is_named_with_those_of_the_kit() {
        let error = sample()
            .select(&names(&["gd", "pdo"]), &BTreeMap::new())
            .unwrap_err()
            .to_string();

        assert!(error.contains("does not have: gd."), "{error}");
        assert!(
            error.contains("It has: date, dom, libxml, opcache, pdo, pdo_sqlite, standard."),
            "{error}"
        );
    }

    #[test]
    fn an_extension_composer_requires_must_be_in_the_list() {
        let required = BTreeMap::from([
            ("zend-opcache".to_owned(), "composer.json".to_owned()),
            ("dom".to_owned(), "symfony/dom-crawler".to_owned()),
        ]);

        let error = sample()
            .select(&names(&["opcache"]), &required)
            .unwrap_err()
            .to_string();

        assert!(
            error.contains("leaves out: dom (symfony/dom-crawler)."),
            "{error}"
        );
        assert!(
            sample()
                .select(&names(&["opcache", "dom"]), &required)
                .is_ok()
        );
    }

    #[test]
    fn a_kit_that_misses_a_requirement_is_invalid() {
        let error = kit(&[
            ("standard", "basic_functions_module", &[]),
            ("pdo_sqlite", "pdo_sqlite_module_entry", &["pdo"]),
        ])
        .select(&names(&["pdo_sqlite"]), &BTreeMap::new())
        .unwrap_err()
        .to_string();

        assert!(
            error.contains("it needs pdo, which it does not have."),
            "{error}"
        );
    }

    #[test]
    fn the_map_of_the_link_names_the_extensions_it_takes() {
        let map = "/kit/php/lib/libphp.a(php_pdo.o)\n   /kit/php/lib/libphp.a(pdo_sqlite.o) (pdo_module_entry)\n\
                   /kit/php/lib/libphp.a(pdo_sqlite.o)\n   --undefined (pdo_sqlite_module_entry)\n\
                   /kit/php/lib/libphp.a(basic_functions.o)\n";

        assert_eq!(
            sample().linked(map, &names(&["pdo_sqlite"])).unwrap(),
            names(&["pdo", "standard", "pdo_sqlite"])
        );
        let error = sample()
            .linked(map, &names(&["dom"]))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("did not take the extensions dom:"),
            "{error}"
        );
    }

    #[test]
    fn a_kit_of_another_version_does_not_fit() {
        let mut description = sample().description;
        description.nativella_version = "0.1.0".to_owned();

        let error = check(&description).unwrap_err().to_string();

        assert!(
            error.contains(&format!(
                "it is the kit of Nativella 0.1.0, this nativella is {VERSION}."
            )),
            "{error}"
        );
    }

    #[test]
    fn the_response_file_quotes_each_argument() {
        let file = response_file(
            &names(&["{kit}/rust/nativella.o", "{objects}", "-o", "{output}"]),
            Path::new("/the kit"),
            &[
                Path::new("/cache/internal_functions.o"),
                Path::new("-Wl,-Map=/cache/map"),
            ],
            Path::new("/cache/\"out\""),
        );

        assert_eq!(
            file,
            "\"/the kit/rust/nativella.o\"\n\"/cache/internal_functions.o\"\n\"-Wl,-Map=/cache/map\"\n\"-o\"\n\"/cache/\\\"out\\\"\"\n"
        );
    }

    #[test]
    fn the_map_of_the_link_names_the_libraries_it_takes_code_from() {
        let map = "Archive member included to satisfy reference by file (symbol)\n\n\
                   /kit/php/lib/libphp.a(main.o)\n\
                   \x20                             /kit/rust/nativella.o (php_module_startup)\n\
                   /kit/php/lib/libsqlite3.a(sqlite3.o)\n\
                   \x20                             /kit/php/lib/libphp.a(pdo_sqlite.o) (sqlite3_open_v2)\n\
                   /kit/rust/libring.rlib(ring-core.o)\n\
                   \x20                             /kit/rust/nativella.o (ring_core_0_17_x86_64_cpuid)\n\n\
                   Memory map\n\
                   \x20.text.xmlInit  0x0000000000001000  0x10 /kit/php/lib/libxml2.a(parser.o)\n";

        assert_eq!(
            sample().sources(map),
            BTreeSet::from([
                "libxml2".to_owned(),
                "php-src".to_owned(),
                "sqlite".to_owned()
            ])
        );
    }

    #[test]
    fn the_notices_keep_what_the_executable_links() {
        let notices = Notices {
            head: "Third-party notices\n".to_owned(),
            lgpl: Some(Lgpl {
                intro: "LGPL:\n".to_owned(),
                components: vec![
                    part("- libmbfl\n", Some("mbstring"), None),
                    part("- libiconv\n", None, Some("libiconv")),
                ],
                outro: "Link them again.\n".to_owned(),
            }),
            sections: vec![
                Section {
                    title: "PHP".to_owned(),
                    parts: vec![
                        part("The PHP License\n", None, Some("php-src")),
                        part("libmbfl's license\n", Some("mbstring"), None),
                        part("lexbor's license\n", Some("lexbor"), None),
                    ],
                },
                Section {
                    title: "The libraries of PHP".to_owned(),
                    parts: vec![
                        part("Linked with:\n", None, None),
                        part("SQLite\n", None, Some("sqlite")),
                    ],
                },
                Section {
                    title: "The Rust crates".to_owned(),
                    parts: vec![part("MIT\n", None, None)],
                },
            ],
        };

        let text = notices.render(
            &names(&["lexbor", "mbstring", "standard"]),
            &BTreeSet::from(["php-src".to_owned()]),
        );

        let rule = "=".repeat(79);
        assert_eq!(
            text,
            format!(
                "Third-party notices\n\nLGPL:\n- libmbfl\nLink them again.\n\nContents:\n  1. PHP\n  2. The Rust crates\n\n\n{rule}\n1. PHP\n{rule}\n\nThe PHP License\nlibmbfl's license\nlexbor's license\n\n\n{rule}\n2. The Rust crates\n{rule}\n\nMIT\n"
            )
        );

        let without_lgpl = notices.render(&names(&["lexbor"]), &BTreeSet::new());
        assert!(!without_lgpl.contains("LGPL"), "{without_lgpl}");
    }

    #[test]
    fn the_notices_object_holds_the_data_between_its_symbols() {
        let object = notices_object(b"gzipped");

        assert!(object.starts_with(b"\x7fELF\x02\x01\x01"));
        assert_eq!(&object[64..71], b"gzipped");
        // e_shoff, then six section headers
        let headers = u64::from_le_bytes(object[0x28..0x30].try_into().unwrap()) as usize;
        assert_eq!(object.len(), headers + 6 * 64);
        let size = |index: usize| {
            u64::from_le_bytes(object[headers + index * 64 + 32..][..8].try_into().unwrap())
        };
        assert_eq!(size(1), 7);
        assert_eq!(size(3), 3 * 24);
    }

    #[test]
    fn the_tasks_write_the_kit_the_release_publishes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let kit = fs::read_to_string(root.join(".castor/link-kit.php")).unwrap();
        let package = fs::read_to_string(root.join(".castor/nativella.php")).unwrap();

        assert!(kit.contains("return \"nativella-link-kit-{$platform}\";"));
        assert!(kit.contains(&format!("const FORMAT = {FORMAT};")));
        assert!(package.contains("$name = \"{$kit}.tar.xz\";"));
    }

    #[test]
    fn composer_requirements_come_from_the_project_and_its_packages() {
        let dir =
            Path::new(env!("OUT_DIR")).join(format!("link-kit-composer-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("composer.json"),
            r#"{"require": {"php": ">=8.4", "ext-Zend-OPcache": "*"}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("composer.lock"),
            r#"{"packages": [{"name": "symfony/polyfill-ctype", "require": {"php": ">=7.2"}}, {"name": "doctrine/dbal", "require": {"ext-pdo": "*"}}]}"#,
        )
        .unwrap();

        let required = composer_requirements(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            required,
            BTreeMap::from([
                ("pdo".to_owned(), "doctrine/dbal".to_owned()),
                ("zend-opcache".to_owned(), "composer.json".to_owned()),
            ])
        );
    }
}
