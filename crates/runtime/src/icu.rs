//! ICU's data, when the build links ICU without it: the stub library of
//! ICU, in the place of libicudata.a (see build.rs). The executable then
//! carries the data apart, and hands it to ICU before PHP starts.

use std::io;

/// Whether this build links ICU without its data, which it must then be
/// given: [`set_common_data`].
pub const DATA_APART: bool = cfg!(nativella_icu_data_apart);

#[cfg(nativella_icu_data_apart)]
include!(concat!(env!("OUT_DIR"), "/icu.rs"));

/// Hands ICU its data: a common data file, `icudt<version>l.dat`, aligned
/// on 16 bytes at least. Before PHP starts, as ICU reads it from its first
/// use.
#[cfg(nativella_icu_data_apart)]
pub fn set_common_data(data: &'static [u8]) -> io::Result<()> {
    let mut status = 0;
    // SAFETY: ICU reads the data as long as the process runs, and `data`
    // lives as long.
    unsafe { udata_setCommonData(data.as_ptr().cast(), &mut status) };
    // ICU's errors are positive, its warnings negative.
    if status > 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("ICU refused its data, with the error {status}."),
        ));
    }

    Ok(())
}

/// A build that links ICU's data, or the PHP of the system, which brings
/// its own ICU.
#[cfg(not(nativella_icu_data_apart))]
pub fn set_common_data(_data: &'static [u8]) -> io::Result<()> {
    Err(io::Error::other("This build links ICU's data already."))
}
