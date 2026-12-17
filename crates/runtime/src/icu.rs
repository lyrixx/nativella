//! ICU's data, when the build links ICU without it: the stub library of
//! ICU, in the place of libicudata.a (see build.rs). The executable then
//! carries the data apart, and hands it to ICU before PHP starts.
//!
//! An executable linked with only some extensions of PHP may leave intl, and
//! so ICU, out (crates/nativella/src/link_kit.rs). The code reaches ICU
//! through a weak reference, which pulls none of ICU into the link, and is
//! null without it: [`needs_data`] tells.

use std::io;

// ICU's function that takes its data, `udata_setCommonData_79`, as ICU
// names its functions after its major version (build.rs): its address, in
// a pointer that the code reads, as the compiler would assume that the
// address of a function is never null. Hidden: the ICU that WebKitGTK loads
// never stands in for it, even of the same version.
#[cfg(nativella_icu_data_apart)]
std::arch::global_asm!(
    ".pushsection .data.rel.ro.nativella_icu_set_common_data,\"aw\",%progbits",
    ".p2align 3",
    ".globl nativella_icu_set_common_data",
    ".hidden nativella_icu_set_common_data",
    "nativella_icu_set_common_data:",
    concat!(".quad udata_setCommonData_", env!("NATIVELLA_ICU_MAJOR")),
    ".popsection",
    concat!(".weak udata_setCommonData_", env!("NATIVELLA_ICU_MAJOR")),
    concat!(".hidden udata_setCommonData_", env!("NATIVELLA_ICU_MAJOR")),
);

#[cfg(nativella_icu_data_apart)]
unsafe extern "C" {
    static nativella_icu_set_common_data:
        Option<unsafe extern "C" fn(data: *const std::ffi::c_void, status: *mut i32)>;
}

/// ICU's function that takes its data, if this executable links ICU without
/// its data.
fn set_common_data_function()
-> Option<unsafe extern "C" fn(data: *const std::ffi::c_void, status: *mut i32)> {
    #[cfg(nativella_icu_data_apart)]
    // SAFETY: a pointer the linker writes, which nothing changes.
    return unsafe { nativella_icu_set_common_data };

    #[cfg(not(nativella_icu_data_apart))]
    None
}

/// Whether this executable links ICU without its data, which it must then
/// be given: [`set_common_data`]. Never for a build that links ICU's data,
/// or the PHP of the system, which brings its own ICU.
pub fn needs_data() -> bool {
    set_common_data_function().is_some()
}

/// Hands ICU its data: a common data file, `icudt<version>l.dat`, aligned
/// on 16 bytes at least. Before PHP starts, as ICU reads it from its first
/// use.
pub fn set_common_data(data: &'static [u8]) -> io::Result<()> {
    let Some(set_common_data) = set_common_data_function() else {
        return Err(io::Error::other(
            "This executable links no ICU that takes its data apart.",
        ));
    };
    let mut status = 0;
    // SAFETY: ICU reads the data as long as the process runs, and `data`
    // lives as long.
    unsafe { set_common_data(data.as_ptr().cast(), &mut status) };
    // ICU's errors are positive, its warnings negative.
    if status > 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("ICU refused its data, with the error {status}."),
        ));
    }

    Ok(())
}
