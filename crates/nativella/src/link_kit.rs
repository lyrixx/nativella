//! Applications with only the PHP extensions they name, in
//! `extra.nativella.extensions`, without Rust nor the sources of PHP, on
//! Linux x86_64.
//!
//! The extensions are compiled into the `nativella` executable. Its link
//! kit, which a release publishes next to it, holds what it is made of,
//! compiled: the Rust part, the static PHP with every extension of the
//! release, and what links them: GNU ld, the start files of glibc and GCC,
//! a stub of each library of the system, and the arguments of the link. PHP
//! registers its extensions in one function,
//! `php_register_internal_extensions()`; that of the kit references their
//! modules weakly, and registers those the link takes. `nativella build`
//! has the linker take the modules of the extensions of the project, those
//! they require and those PHP always has: it leaves out of libphp.a what
//! nothing references, and the libraries only the others use. The link
//! needs nothing of the machine, which gives the same executable anywhere,
//! for the glibc of the releases. The executable carries the third-party
//! notices of what it links, in the place of those of every extension.
//!
//! `nativella build` downloads the kit of its release once, as the templates
//! (templates.rs), or takes the one `--link-kit` gives. The executable is
//! cached, by the kit and the extensions, in `<cache>/nativella/runtimes/`,
//! and `nativella build` makes the application of it as of itself.

// The kit's linker and stubs are x86-64 ones
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod kit;

use std::io;
use std::path::{Path, PathBuf};

use crate::project::Project;

/// What `nativella build` makes the standalone executables of a project of.
pub enum Runtime {
    /// This executable, with every extension of the release.
    This,
    /// An executable linked with only the extensions of the project.
    Linked(Linked),
}

/// An executable linked with only the extensions of a project, in the cache.
pub struct Linked {
    /// Its directory: the executable, its notices, and what it links.
    dir: PathBuf,
    /// The name of ICU's data it needs, `icudt79l`, when it links intl.
    icu_data: Option<String>,
}

impl Runtime {
    /// Whether it needs ICU's data after it, which this nativella carries.
    pub(crate) fn needs_icu_data(&self) -> bool {
        match self {
            Self::This => nativella_runtime::icu::needs_data(),
            Self::Linked(linked) => linked.icu_data.is_some(),
        }
    }

    /// The third-party notices of what it contains, `None` for a
    /// development build of this nativella.
    #[cfg(desktop)]
    pub fn notices(&self) -> io::Result<Option<String>> {
        match self {
            Self::This => crate::notices::text(),
            Self::Linked(linked) => std::fs::read_to_string(linked.notices()).map(Some),
        }
    }
}

impl Linked {
    pub(crate) fn path(&self) -> PathBuf {
        self.dir.join("nativella")
    }

    /// The name of ICU's data it needs, when it links intl.
    #[cfg(target_os = "linux")]
    pub(crate) fn icu_data(&self) -> Option<&str> {
        self.icu_data.as_deref()
    }

    #[cfg(desktop)]
    fn notices(&self) -> PathBuf {
        self.dir.join(crate::notices::FILE)
    }
}

/// What `nativella build` says when it cannot link an application with only
/// its extensions.
pub const UNSUPPORTED: &str = "extra.nativella.extensions applies to the executables and Debian packages of Linux x86_64 only: this one carries every extension of the release.";

/// The runtime of `project`: this executable, or, when the project names
/// its extensions, the one linked with only them, from the link kit `kit`,
/// a directory or its archive, or else the one of the release.
pub fn runtime(project: &Project, kit: Option<&Path>) -> io::Result<Runtime> {
    let Some(extensions) = &project.manifest.extensions else {
        if kit.is_some() {
            eprintln!(
                "Warning: --link-kit goes unused: the application does not name its extensions, in extra.nativella.extensions."
            );
        }
        return Ok(Runtime::This);
    };

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return kit::runtime(project, extensions, kit);

    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        let _ = (extensions, kit);
        eprintln!("{UNSUPPORTED}");
        Ok(Runtime::This)
    }
}
