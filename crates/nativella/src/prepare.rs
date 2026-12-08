//! The preparation of a project before `nativella build`, `deb`, `android`
//! and `ios` package it, unless they are given `--no-prepare`: a copy of the
//! project in the cache directory, with the dependencies it runs with,
//! installed by Composer without the development ones, and the production
//! environment of its framework. The working copy keeps its development
//! dependencies and its environment.
//!
//! Keep in sync with stage() in .castor/nativella.php, which prepares the
//! demos for the tasks.
//!
//! Composer and PHP are the computer's, the developer's tools. The PHP that
//! runs the application is Nativella's, so Composer does not check the
//! computer's against the requirements of the packages.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::embedded::{EMPTIED, EXCLUDED};
use crate::project::Project;

/// What a copy leaves behind at the root of the project, besides what never
/// ships: what Composer installs again.
const LEFT_BEHIND: &[&str] = &["vendor"];
/// The PHP files of Laravel's caches, left behind: the package discovery of
/// the development install, which lists the development packages, and the
/// cached configuration, which holds absolute paths.
const LARAVEL_CACHE: &str = "bootstrap/cache";
/// A copy older than that is left by a run that was killed.
const STALE_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// A prepared copy of a project, removed when dropped.
pub struct Prepared {
    project: Project,
    /// The local overrides of the project, left behind: relative paths, with
    /// `/`.
    pub local_overrides: Vec<String>,
    /// The directory of this run, which holds the copy.
    _copy: Copy,
}

impl Prepared {
    pub fn project(&self) -> &Project {
        &self.project
    }
}

/// The prepared copy of `project`, in the cache directory, without `output`,
/// should it be in the project, as the packaging leaves it out: `None` when
/// the project has no composer.json, as it has nothing to prepare.
pub fn prepare(project: &Project, output: &Path) -> io::Result<Option<Prepared>> {
    let cache = dirs::cache_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "The user has no cache directory."))?
        .join("nativella")
        .join("prepare");

    prepare_in(project, output, &cache)
}

fn prepare_in(project: &Project, output: &Path, cache: &Path) -> io::Result<Option<Prepared>> {
    let composer_json = project.dir.join("composer.json");
    if !composer_json.is_file() {
        return Ok(None);
    }
    refuse_relative_path_repositories(&composer_json)?;
    let name = project.dir.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "The project directory has no name.",
        )
    })?;
    remove_stale(cache);

    // A directory of this run alone: process IDs repeat, in containers.
    let mut random = [0; 4];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let root = cache.join(format!(
        "{}-{}",
        std::process::id(),
        u32::from_ne_bytes(random)
    ));
    fs::create_dir_all(cache)?;
    fs::create_dir(&root)?;
    // Removed on failure too.
    let copy = Copy(root);
    // The copy keeps the name of the directory, which names the
    // application when composer.json does not.
    let dir = copy.0.join(name);
    eprintln!("Preparing a copy of the project in {}…", dir.display());
    let mut walk = Walk {
        source: &project.dir,
        target: &dir,
        output: output.canonicalize().ok(),
        local_overrides: Vec::new(),
    };
    walk.copy_dir(Path::new(""))?;
    let mut local_overrides = walk.local_overrides;
    local_overrides.sort();

    eprintln!(
        "Installing its dependencies without the development ones (composer install --no-dev)…"
    );
    run(
        "composer",
        &[
            "install",
            "--no-dev",
            "--optimize-autoloader",
            "--no-interaction",
            "--no-progress",
            "--no-scripts",
            "--ignore-platform-reqs",
        ],
        &dir,
    )?;
    if dir.join("bin/console").is_file() {
        symfony(&dir)?;
    } else if dir.join("artisan").is_file() {
        laravel(&dir)?;
    }

    Ok(Some(Prepared {
        project: Project::load(&dir)?,
        local_overrides,
        _copy: copy,
    }))
}

/// A directory removed when dropped.
struct Copy(PathBuf);

impl Drop for Copy {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!(
                "Warning: cannot remove the prepared copy {}: {error}.",
                self.0.display()
            );
        }
    }
}

/// The production environment of Symfony: the `.env.local.php` of `composer
/// dump-env prod`, unless the project has one, such as a CI writes from its
/// secrets.
fn symfony(dir: &Path) -> io::Result<()> {
    if dir.join(".env.local.php").is_file() {
        eprintln!("Keeping the .env.local.php of the project, its production environment.");
        return Ok(());
    }
    // Flex's command.
    if !dir.join("vendor/symfony/flex").is_dir() {
        eprintln!(
            "Warning: without Symfony Flex, the project keeps the environment of its .env files. Set the production one in a .env.local.php."
        );
        return Ok(());
    }

    eprintln!("Setting the production environment (composer dump-env prod)…");
    run("composer", &["dump-env", "prod"], dir)
}

/// The production environment of Laravel, in its `.env`, made of
/// `.env.example` when there is none, and the discovery of the packages it
/// runs with.
fn laravel(dir: &Path) -> io::Result<()> {
    let env = dir.join(".env");
    let example = dir.join(".env.example");
    if !env.is_file() && example.is_file() {
        fs::copy(&example, &env)?;
    }

    eprintln!("Discovering its packages (php artisan package:discover)…");
    run("php", &["artisan", "package:discover"], dir)?;

    if env.is_file() {
        eprintln!("Setting the production environment (APP_ENV=production, APP_DEBUG=false)…");
        fs::write(&env, production_env(&fs::read_to_string(&env)?))?;
    }

    Ok(())
}

/// `env` with `APP_ENV=production` and `APP_DEBUG=false`, in place of the
/// values it has, or added.
fn production_env(env: &str) -> String {
    let settings = [("APP_ENV", "production"), ("APP_DEBUG", "false")];
    let mut found = [false; 2];
    let mut lines: Vec<String> = env
        .lines()
        .map(|line| {
            for (index, (name, value)) in settings.iter().enumerate() {
                if line.starts_with(&format!("{name}=")) {
                    found[index] = true;
                    return format!("{name}={value}");
                }
            }
            line.to_owned()
        })
        .collect();
    for (index, (name, value)) in settings.iter().enumerate() {
        if !found[index] {
            lines.push(format!("{name}={value}"));
        }
    }

    lines.join("\n") + "\n"
}

/// Runs `program` in `dir`, which must succeed, and prints its output if it
/// does not. Path repositories are copied, not linked: the copy must not
/// lead back to the working copy.
fn run(program: &str, args: &[&str], dir: &Path) -> io::Result<()> {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("COMPOSER_MIRROR_PATH_REPOS", "1")
        .output()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "{program} is not installed: Nativella prepares the project with Composer, and PHP for Laravel. Install it, or prepare the project yourself and pass --no-prepare."
                ),
            ),
            _ => error,
        })?;
    if !output.status.success() {
        io::stderr().write_all(&output.stdout)?;
        io::stderr().write_all(&output.stderr)?;
        return Err(io::Error::other(format!(
            "`{program} {}` failed, in the copy of the project: fix what it says above, or prepare the project yourself and pass --no-prepare.",
            args.join(" ")
        )));
    }

    Ok(())
}

/// Refuses the path repositories of `composer_json` whose URL is relative to
/// the project: the copy is elsewhere, where it leads nowhere.
fn refuse_relative_path_repositories(composer_json: &Path) -> io::Result<()> {
    let composer: Value = serde_json::from_slice(&fs::read(composer_json)?).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not valid JSON: {error}", composer_json.display()),
        )
    })?;
    let repositories: Vec<&Value> = match composer.get("repositories") {
        Some(Value::Array(repositories)) => repositories.iter().collect(),
        Some(Value::Object(repositories)) => repositories.values().collect(),
        _ => Vec::new(),
    };
    for repository in repositories {
        if repository.get("type").and_then(Value::as_str) == Some("path")
            && let Some(url) = repository.get("url").and_then(Value::as_str)
            && !Path::new(url).is_absolute()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "composer.json has a path repository with a relative URL, {url}, which a copy of the project elsewhere cannot follow: prepare the project yourself and pass --no-prepare."
                ),
            ));
        }
    }

    Ok(())
}

/// Removes the copies of runs that were killed.
fn remove_stale(cache: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let is_stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| {
                SystemTime::now()
                    .duration_since(modified)
                    .is_ok_and(|age| age > STALE_AFTER)
            });
        if is_stale && let Err(error) = fs::remove_dir_all(entry.path()) {
            eprintln!(
                "Warning: cannot remove the old prepared copy {}: {error}.",
                entry.path().display()
            );
        }
    }
}

/// A copy of the project `source` to `target`.
struct Walk<'a> {
    source: &'a Path,
    target: &'a Path,
    /// The package being made, left behind.
    output: Option<PathBuf>,
    /// The local overrides left behind: relative paths, with `/`.
    local_overrides: Vec<String>,
}

impl Walk<'_> {
    /// Copies the directory `relative` of the project, as far as it ships,
    /// leaving behind what Composer installs again and Laravel's caches.
    fn copy_dir(&mut self, relative: &Path) -> io::Result<()> {
        fs::create_dir_all(self.target.join(relative))?;
        for entry in fs::read_dir(self.source.join(relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            let normalized = path.to_string_lossy().replace('\\', "/");
            let name = entry.file_name().to_string_lossy().into_owned();
            let at_root = relative.as_os_str().is_empty();
            if at_root
                && (EXCLUDED.contains(&name.as_str()) || LEFT_BEHIND.contains(&name.as_str()))
            {
                continue;
            }
            if normalized.ends_with(".local") {
                self.local_overrides.push(normalized);
                continue;
            }
            if (relative == Path::new(LARAVEL_CACHE) && name.ends_with(".php"))
                || self.output.as_deref() == Some(entry.path().as_path())
            {
                continue;
            }

            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                link(self.source, self.target, &path)?;
            } else if EMPTIED.contains(&normalized.as_str()) {
                if file_type.is_dir() {
                    copy_dirs(&entry.path(), &self.target.join(&path))?;
                }
            } else if file_type.is_dir() {
                self.copy_dir(&path)?;
            } else {
                fs::copy(entry.path(), self.target.join(&path))?;
            }
        }

        Ok(())
    }
}

/// Copies the directories of `source` to `target`, without their files: the
/// bundle ships the directory empty, but a link of the project may lead into
/// it, as Laravel's `public/storage` leads to `storage/app/public`.
fn copy_dirs(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_dirs(&entry.path(), &target.join(entry.file_name()))?;
        }
    }

    Ok(())
}

/// Copies the symbolic link `relative` of the project `source` to `target`,
/// leading to the same place: relative when it leads into the project,
/// absolute when it leads out of it, from the copy too.
#[cfg(unix)]
fn link(source: &Path, target: &Path, relative: &Path) -> io::Result<()> {
    let destination = fs::read_link(source.join(relative))?;
    let parent = source.join(relative.parent().unwrap_or(Path::new("")));
    let resolved = normalize(&parent.join(&destination));
    let destination = match resolved.strip_prefix(source) {
        Ok(_) if destination.is_relative() => destination,
        Ok(inside) => target.join(inside),
        Err(_) => resolved,
    };

    std::os::unix::fs::symlink(destination, target.join(relative))
}

#[cfg(not(unix))]
fn link(source: &Path, _target: &Path, relative: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "{} is a symbolic link, which the preparation cannot copy here: prepare the project yourself and pass --no-prepare.",
            source.join(relative).display()
        ),
    ))
}

/// `path` without `.` and `..`, as written: the place it leads to may not
/// exist.
fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component),
        }
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("OUT_DIR")).join(format!("prepare-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();

        dir
    }

    fn write(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn what_a_copy_leaves_behind() {
        let root = dir("copy");
        let source = root.join("notes");
        for path in [
            "composer.json",
            "src/Kernel.php",
            "public/build/app.js",
            "vendor/autoload.php",
            "node_modules/x.js",
            "dist/notes",
            "tests/KernelTest.php",
            ".git/HEAD",
            "var/cache/prod/container.php",
            "storage/logs/laravel.log",
            "storage/app/public/photo.jpg",
            "bootstrap/cache/packages.php",
            "bootstrap/cache/.gitignore",
            ".env",
            ".env.local",
            "config/secrets.local",
        ] {
            write(&source.join(path), "x");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(
                source.join("storage/app/public"),
                source.join("public/storage"),
            )
            .unwrap();
            symlink("../src", source.join("public/src")).unwrap();
            symlink("../../shared", source.join("public/shared")).unwrap();
        }
        write(&source.join("build/notes.apk"), "x");
        let target = root.join("copy/notes");
        let mut walk = Walk {
            source: &source,
            target: &target,
            output: source.join("build/notes.apk").canonicalize().ok(),
            local_overrides: Vec::new(),
        };

        walk.copy_dir(Path::new("")).unwrap();

        for path in [
            "composer.json",
            "src/Kernel.php",
            "public/build/app.js",
            "bootstrap/cache/.gitignore",
            ".env",
        ] {
            assert!(target.join(path).is_file(), "{path} is copied");
        }
        for path in [
            "vendor",
            "node_modules",
            "dist",
            "tests",
            ".git",
            "var/cache/prod/container.php",
            "storage/logs/laravel.log",
            "storage/app/public/photo.jpg",
            "bootstrap/cache/packages.php",
            ".env.local",
            "config/secrets.local",
            "build/notes.apk",
        ] {
            assert!(!target.join(path).exists(), "{path} stays behind");
        }
        for path in ["var/cache/prod", "storage/logs", "storage/app/public"] {
            assert!(target.join(path).is_dir(), "{path} is copied empty");
        }
        walk.local_overrides.sort();
        assert_eq!(walk.local_overrides, [".env.local", "config/secrets.local"]);
        #[cfg(unix)]
        {
            assert_eq!(
                fs::read_link(target.join("public/storage")).unwrap(),
                target.join("storage/app/public"),
                "A link into the project leads into the copy."
            );
            assert_eq!(
                fs::read_link(target.join("public/src")).unwrap(),
                Path::new("../src")
            );
            assert_eq!(
                fs::read_link(target.join("public/shared")).unwrap(),
                root.join("shared"),
                "A link out of the project leads to the same place."
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_production_environment_of_laravel() {
        assert_eq!(
            production_env("APP_NAME=Notes\nAPP_ENV=local\nAPP_DEBUG=true\nAPP_ENVIRONMENT=x\n"),
            "APP_NAME=Notes\nAPP_ENV=production\nAPP_DEBUG=false\nAPP_ENVIRONMENT=x\n"
        );
        assert_eq!(
            production_env("APP_NAME=Notes"),
            "APP_NAME=Notes\nAPP_ENV=production\nAPP_DEBUG=false\n"
        );
    }

    #[test]
    fn relative_path_repositories() {
        let root = dir("repositories");
        let composer_json = root.join("composer.json");
        for (repositories, refused) in [
            (r#"[{"type": "path", "url": "../packages/*"}]"#, true),
            (
                r#"{"local": {"type": "path", "url": "packages/notes"}}"#,
                true,
            ),
            (r#"[{"type": "path", "url": "/srv/packages/*"}]"#, false),
            (r#"[{"type": "vcs", "url": "../notes.git"}]"#, false),
        ] {
            write(
                &composer_json,
                &format!(r#"{{"repositories": {repositories}}}"#),
            );

            assert_eq!(
                refuse_relative_path_repositories(&composer_json).is_err(),
                refused,
                "{repositories}"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// With Composer, where it is installed, offline: a package it runs with
    /// and a development one, from path repositories.
    #[test]
    fn a_project_prepared_with_composer() {
        if Command::new("composer").arg("--version").output().is_err() {
            eprintln!("Skipped: Composer is not installed.");
            return;
        }
        let root = dir("composer");
        for package in ["runtime", "dev-tool"] {
            write(
                &root.join(format!("packages/{package}/composer.json")),
                &format!(
                    r#"{{"name": "acme/{package}", "version": "1.0.0", "autoload": {{"files": ["{package}.php"]}}}}"#
                ),
            );
            write(
                &root.join(format!("packages/{package}/{package}.php")),
                "<?php\n",
            );
        }
        let source = root.join("notes");
        let packages = root.join("packages").display().to_string();
        write(
            &source.join("composer.json"),
            &format!(
                r#"{{
                    "name": "acme/notes",
                    "repositories": [{{"type": "path", "url": "{packages}/*"}}, {{"packagist.org": false}}],
                    "require": {{"acme/runtime": "^1.0"}},
                    "require-dev": {{"acme/dev-tool": "^1.0"}}
                }}"#
            ),
        );
        // Symfony's, with the production environment of a CI.
        write(&source.join("bin/console"), "#!/usr/bin/env php\n");
        write(
            &source.join(".env.local.php"),
            "<?php return ['APP_ENV' => 'prod'];\n",
        );
        write(&source.join(".env.local"), "APP_SECRET=local\n");
        run("composer", &["update", "--no-interaction"], &source).unwrap();
        let project = Project::load(&source).unwrap();

        let prepared = prepare_in(&project, &root.join("dist/notes"), &root.join("cache"))
            .unwrap()
            .unwrap();

        let copy = &prepared.project().dir;
        assert_eq!(copy.file_name().unwrap(), "notes");
        assert_eq!(prepared.project().manifest.name, project.manifest.name);
        assert!(copy.join("vendor/acme/runtime/runtime.php").is_file());
        assert!(!copy.join("vendor/acme/dev-tool").exists());
        assert!(
            source.join("vendor/acme/dev-tool").exists(),
            "The working copy keeps its development dependencies."
        );
        assert_eq!(
            fs::read_to_string(copy.join(".env.local.php")).unwrap(),
            "<?php return ['APP_ENV' => 'prod'];\n"
        );
        assert_eq!(prepared.local_overrides, [".env.local"]);
        let copies = root.join("cache");
        drop(prepared);
        assert_eq!(fs::read_dir(&copies).unwrap().count(), 0, "The copy goes.");
        fs::remove_dir_all(root).unwrap();
    }
}
