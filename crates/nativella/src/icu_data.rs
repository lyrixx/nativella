//! ICU's data, apart from the code. On Linux, the `nativella` command of the
//! releases links ICU without its data, which is two fifths of its size, and
//! carries ICU's data file after its executable instead (see
//! `castor nativella:build`):
//!
//! ```text
//! [executable][zeros][ICU data][executable length: u64 LE][data offset: u64 LE][data length: u64 LE][ICU_MAGIC]
//! ```
//!
//! `nativella build` copies the executable, then the data, whole or with the
//! languages of `locales` only, then the bundle of the project (see
//! embedded.rs). At startup, the application maps the data in memory and
//! hands it to ICU, before PHP starts: it is never extracted. The data starts
//! at a multiple of [`ALIGNMENT`] of the file, as a mapping must.
//!
//! The data is ICU's common data file (`icudt<version>l.dat`): a header, a
//! table of contents sorted by name, then the items, each a multiple of 16
//! bytes long. The items of a locale are `<tree>/<locale>.res`: `fr_CA.res`,
//! `curr/fr_CA.res`, `coll/fr_CA.res`… Each is a resource bundle, whose
//! keys and strings are often in the `pool.res` of its tree.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::embedded;
use crate::output::Output;
use crate::project::Manifest;

const ICU_MAGIC: &[u8; 8] = b"NTVLICU1";
const TRAILER_LENGTH: u64 = 8 + 8 + 8 + 8;
/// Where the data starts: on a page of most machines, of 4 or 16 KiB, so that
/// its mapping holds none of the executable.
const ALIGNMENT: u64 = 16 * 1024;

/// Where the data is, in a file that carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment {
    /// Where the executable ends, and its padding starts.
    pub executable_length: u64,
    pub data_offset: u64,
    pub data_length: u64,
}

/// The data that ends at `end` of `reader`: at the end of the `nativella`
/// command, before the bundle in an application.
pub(crate) fn find<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Option<Segment>> {
    if end < TRAILER_LENGTH {
        return Ok(None);
    }

    reader.seek(SeekFrom::Start(end - TRAILER_LENGTH))?;
    let mut trailer = [0; TRAILER_LENGTH as usize];
    reader.read_exact(&mut trailer)?;
    if &trailer[24..] != ICU_MAGIC {
        return Ok(None);
    }

    let field = |index: usize| {
        u64::from_le_bytes(
            trailer[index * 8..(index + 1) * 8]
                .try_into()
                .expect("8 bytes"),
        )
    };
    let segment = Segment {
        executable_length: field(0),
        data_offset: field(1),
        data_length: field(2),
    };
    let fits = segment.executable_length <= segment.data_offset
        && segment.data_offset.is_multiple_of(ALIGNMENT)
        && segment
            .data_offset
            .checked_add(segment.data_length)
            .is_some_and(|data_end| data_end + TRAILER_LENGTH == end);
    if !fits {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The ICU data of this executable is corrupted.",
        ));
    }

    Ok(Some(segment))
}

/// Writes `data` after an executable of `executable_length` bytes, already
/// written to `target`.
pub(crate) fn write(target: &mut dyn Write, executable_length: u64, data: &[u8]) -> io::Result<()> {
    let data_offset = executable_length.next_multiple_of(ALIGNMENT);
    io::copy(
        &mut io::repeat(0).take(data_offset - executable_length),
        target,
    )?;
    target.write_all(data)?;
    target.write_all(&executable_length.to_le_bytes())?;
    target.write_all(&data_offset.to_le_bytes())?;
    target.write_all(&(data.len() as u64).to_le_bytes())?;
    target.write_all(ICU_MAGIC)
}

/// Writes to `output` this executable, which links ICU without its data,
/// followed by `data_file`, ICU's common data file: the `nativella` command
/// of the releases, as `castor nativella:build` makes it.
pub fn attach(data_file: &Path, output: &Path) -> io::Result<()> {
    if !nativella_runtime::icu::needs_data() {
        return Err(io::Error::other(
            "This nativella links ICU's data: build it with NATIVELLA_ICU_STUB_DIR.",
        ));
    }
    let data = fs::read(data_file)?;
    CommonData::read(&data)?;

    let mut executable = embedded::nativella_executable()?;
    let length = executable.seek(SeekFrom::End(0))?;
    if find(&mut executable, length)?.is_some() {
        return Err(io::Error::other(
            "This nativella carries ICU's data already.",
        ));
    }

    let mut target = Output::create(output)?;
    executable.seek(SeekFrom::Start(0))?;
    io::copy(&mut executable, target.file())?;
    write(target.file(), length, &data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(target.staging(), fs::Permissions::from_mode(0o755))?;
    }

    target.finish()
}

/// What `nativella build` writes after the executable: the data of the
/// `nativella` command, with the languages of `locales` only if the
/// application lists them.
pub(crate) fn for_application(data: Vec<u8>, manifest: &Manifest) -> io::Result<Vec<u8>> {
    match &manifest.locales {
        Some(languages) => filter(&data, languages),
        None => Ok(data),
    }
}

/// ICU's common data, with only the locales of `languages`: `fr` keeps `fr`,
/// `fr_CA` and every other French locale, and the locales of the languages
/// ICU falls back to from theirs (see [`CommonData::fallbacks`]). Every item
/// that is not a locale stays: root, the properties of characters, the
/// converters, the time zones, the dictionaries that break Chinese, Japanese
/// or Thai text into words… so text in any language still works, in the
/// formats of these languages, or of root for the others.
pub(crate) fn filter(data: &[u8], languages: &[String]) -> io::Result<Vec<u8>> {
    let common = CommonData::read(data)?;
    for language in languages {
        let known = common
            .items
            .iter()
            .any(|item| locale_of(item.name) == Some(("", language.as_str())));
        if !known {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "ICU has no data for the language \"{language}\" of extra.nativella.locales."
                ),
            ));
        }
    }

    let kept = common.fallbacks(languages)?;
    let items: Vec<&Item> = common
        .items
        .iter()
        .filter(|item| match locale_of(item.name) {
            Some((_, language)) => kept.contains(language),
            None => true,
        })
        .collect();

    Ok(CommonData::write(common.header, &items))
}

/// The name of ICU's common data `data`, `icudt79l`: the directory of its
/// items, which names the version of ICU that reads it.
#[cfg(target_os = "linux")]
pub(crate) fn name(data: &[u8]) -> io::Result<&str> {
    CommonData::read(data)?
        .items
        .first()
        .and_then(|item| item.name.split_once('/'))
        .map(|(name, _)| name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "ICU's data has no item."))
}

/// The tree and the language of an item, `icudt79l/curr/fr_CA.res`, if it
/// is a locale: (`curr`, `fr`).
fn locale_of(name: &str) -> Option<(&str, &str)> {
    let path = name.split_once('/')?.1;
    let (tree, file) = path.rsplit_once('/').unwrap_or(("", path));

    Some((tree, language_of(file.strip_suffix(".res")?)?))
}

/// The language of a locale, `fr` for `fr_CA`. `root`, and the `res_index`
/// that lists the locales of a tree, have none.
fn language_of(locale: &str) -> Option<&str> {
    if matches!(locale, "root" | "res_index") {
        return None;
    }

    let mut parts = locale.split('_');
    let language = parts.next()?;
    let is_locale = (2..=3).contains(&language.len())
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && parts
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()));

    is_locale.then_some(language)
}

struct CommonData<'a> {
    header: &'a [u8],
    items: Vec<Item<'a>>,
}

struct Item<'a> {
    name: &'a str,
    bytes: &'a [u8],
}

impl<'a> CommonData<'a> {
    /// `languages`, and the languages ICU falls back to from theirs. A
    /// locale falls back to the one its name gives, `fr_CA` to `fr`, unless
    /// its data names another: `nb` falls back to `no` (`%%Parent`), and
    /// `hi_Latn` to `en_IN`; `iw` is `he` (`%%ALIAS`).
    fn fallbacks(&self, languages: &[String]) -> io::Result<BTreeSet<String>> {
        let pools: HashMap<&str, &[u8]> = self
            .items
            .iter()
            .filter_map(|item| Some((item.name.strip_suffix("/pool.res")?, item.bytes)))
            .collect();

        let mut kept: BTreeSet<String> = languages.iter().cloned().collect();
        let mut pending: Vec<String> = kept.iter().cloned().collect();
        while let Some(language) = pending.pop() {
            for item in &self.items {
                if locale_of(item.name).is_none_or(|(_, of)| of != language) {
                    continue;
                }

                let bundle = ResourceBundle::read(item.bytes)?;
                let pool = if bundle.uses_pool {
                    let tree = item.name.rsplit_once('/').map_or("", |(tree, _)| tree);
                    let pool = pools.get(tree).ok_or_else(unreadable_bundle)?;
                    Some(ResourceBundle::read(pool)?)
                } else {
                    None
                };
                for key in ["%%Parent", "%%ALIAS"] {
                    let Some(locale) = bundle.root_string(key, pool.as_ref())? else {
                        continue;
                    };
                    if let Some(language) = language_of(&locale)
                        && kept.insert(language.to_owned())
                    {
                        pending.push(language.to_owned());
                    }
                }
            }
        }

        Ok(kept)
    }

    fn read(data: &'a [u8]) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "ICU's data is not a little-endian common data file.",
            )
        };
        let u16_at = |offset: usize| -> io::Result<u16> {
            let bytes = data.get(offset..offset + 2).ok_or_else(invalid)?;
            Ok(u16::from_le_bytes(bytes.try_into().expect("2 bytes")))
        };
        let u32_at = |offset: usize| -> io::Result<usize> {
            let bytes = data.get(offset..offset + 4).ok_or_else(invalid)?;
            Ok(u32::from_le_bytes(bytes.try_into().expect("4 bytes")) as usize)
        };

        // The header of ICU's data files: its size, the magic 0xda27, then
        // a UDataInfo, little-endian, of the format "CmnD".
        let header_size = u16_at(0)? as usize;
        if data.get(2..4) != Some(&[0xda, 0x27])
            || data.get(8) != Some(&0)
            || data.get(12..16) != Some(b"CmnD")
        {
            return Err(invalid());
        }

        let count = u32_at(header_size)?;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let entry = header_size + 4 + 8 * index;
            let name_start = header_size + u32_at(entry)?;
            let name_end = data
                .get(name_start..)
                .and_then(|rest| rest.iter().position(|&byte| byte == 0))
                .ok_or_else(invalid)?;
            let name = std::str::from_utf8(&data[name_start..name_start + name_end])
                .map_err(|_| invalid())?;
            entries.push((name, header_size + u32_at(entry + 4)?));
        }

        // An item ends where the next one starts, the last one with the file.
        let mut starts: Vec<usize> = entries.iter().map(|&(_, start)| start).collect();
        starts.sort_unstable();
        let items = entries
            .into_iter()
            .map(|(name, start)| {
                let next = starts.partition_point(|&other| other <= start);
                let end = starts.get(next).copied().unwrap_or(data.len());
                let bytes = data.get(start..end).ok_or_else(invalid)?;

                Ok(Item { name, bytes })
            })
            .collect::<io::Result<_>>()?;

        Ok(Self {
            header: &data[..header_size],
            items,
        })
    }

    /// The table of contents keeps the order of `items`, sorted by name, as
    /// ICU looks them up by dichotomy.
    fn write(header: &[u8], items: &[&Item]) -> Vec<u8> {
        let table_length = 4 + 8 * items.len();
        let names_length: usize = items.iter().map(|item| item.name.len() + 1).sum();
        let mut body_offset = table_length + names_length;
        body_offset += (16 - (header.len() + body_offset) % 16) % 16;

        let mut table = Vec::with_capacity(table_length);
        let mut names = Vec::with_capacity(names_length);
        let mut body = Vec::new();
        table.extend((items.len() as u32).to_le_bytes());
        for item in items {
            table.extend(((table_length + names.len()) as u32).to_le_bytes());
            table.extend(((body_offset + body.len()) as u32).to_le_bytes());
            names.extend(item.name.as_bytes());
            names.push(0);
            body.extend(item.bytes);
            body.resize(body.len().next_multiple_of(16), 0);
        }

        let mut data = Vec::with_capacity(header.len() + body_offset + body.len());
        data.extend(header);
        data.extend(table);
        data.extend(names);
        data.resize(header.len() + body_offset, 0);
        data.extend(body);

        data
    }
}

/// A resource bundle of ICU (`.res`), as much of it as
/// [`CommonData::fallbacks`] reads: the strings of its root table. Its format
/// is in ICU's uresdata.h, and ICU reads it in uresdata.cpp.
struct ResourceBundle<'a> {
    /// What follows the header: the root resource, the indexes, the keys,
    /// the 16-bit units, then the other resources.
    data: &'a [u8],
    root: u32,
    /// Where the keys start, in `data`, for the bundles of a pool.
    keys_start: usize,
    /// The keys below are the bundle's own, the others its pool's.
    local_key_limit: usize,
    units16: &'a [u8],
    /// The strings below are its pool's, the others its own.
    pool_string_limit: usize,
    pool_string16_limit: usize,
    uses_pool: bool,
}

/// A key of a table: 16 or 32 bits.
enum Key {
    Short(u16),
    Long(u32),
}

const URES_STRING: u32 = 0;
const URES_TABLE: u32 = 2;
const URES_ALIAS: u32 = 3;
const URES_TABLE32: u32 = 4;
const URES_TABLE16: u32 = 5;
const URES_STRING_V2: u32 = 6;

fn unreadable_bundle() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "ICU's data holds a resource bundle that Nativella cannot read.",
    )
}

fn u16_at(bytes: &[u8], offset: usize) -> io::Result<u16> {
    let bytes = bytes
        .get(offset..offset + 2)
        .ok_or_else(unreadable_bundle)?;
    Ok(u16::from_le_bytes(bytes.try_into().expect("2 bytes")))
}

fn u32_at(bytes: &[u8], offset: usize) -> io::Result<u32> {
    let bytes = bytes
        .get(offset..offset + 4)
        .ok_or_else(unreadable_bundle)?;
    Ok(u32::from_le_bytes(bytes.try_into().expect("4 bytes")))
}

fn utf16_at(bytes: &[u8], offset: usize, length: usize) -> io::Result<Vec<u16>> {
    let bytes = bytes
        .get(offset..offset + 2 * length)
        .ok_or_else(unreadable_bundle)?;
    Ok(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&unit| u16::from_le_bytes(unit))
        .collect())
}

impl<'a> ResourceBundle<'a> {
    fn read(item: &'a [u8]) -> io::Result<Self> {
        // ICU's header, then a UDataInfo, little-endian, of the format
        // "ResB", version 2 or 3: the ones with 16-bit units.
        let header_size = u16_at(item, 0)? as usize;
        let version = item.get(16).copied();
        if item.get(2..4) != Some(&[0xda, 0x27])
            || item.get(8) != Some(&0)
            || item.get(12..16) != Some(b"ResB")
            || !matches!(version, Some(2 | 3))
        {
            return Err(unreadable_bundle());
        }

        let data = item.get(header_size..).ok_or_else(unreadable_bundle)?;
        let index =
            |index: usize| -> io::Result<usize> { Ok(u32_at(data, 4 + 4 * index)? as usize) };
        let index_length = index(0)? & 0xff;
        // Up to the top of the 16-bit units, indexes[6].
        if index_length < 7 {
            return Err(unreadable_bundle());
        }
        let keys_start = 4 + 4 * index_length;
        let keys_top = 4 * index(1)?;
        let attributes = index(5)?;
        let units16_top = 4 * index(6)?;

        let mut pool_string_limit = match version {
            Some(3) => index(0)? >> 8,
            _ => 0,
        };
        pool_string_limit |= (attributes & 0xf000) << 12;

        Ok(Self {
            data,
            root: u32_at(data, 0)?,
            keys_start,
            local_key_limit: if keys_top > keys_start { keys_top } else { 0 },
            units16: data
                .get(keys_top..units16_top.max(keys_top))
                .ok_or_else(unreadable_bundle)?,
            pool_string_limit,
            pool_string16_limit: attributes >> 16,
            uses_pool: attributes & 4 != 0,
        })
    }

    /// The string of `key` in the root table.
    fn root_string(&self, key: &str, pool: Option<&ResourceBundle>) -> io::Result<Option<String>> {
        for (entry, value) in self.root_table()? {
            if self.key(entry, pool)? == key.as_bytes() {
                return self.string(value, pool).map(Some);
            }
        }

        Ok(None)
    }

    fn root_table(&self) -> io::Result<Vec<(Key, u32)>> {
        let offset = (self.root & 0x0fff_ffff) as usize;
        let mut entries = Vec::new();
        match self.root >> 28 {
            URES_TABLE16 => {
                let start = 2 * offset;
                let count = u16_at(self.units16, start)? as usize;
                for index in 0..count {
                    let key = u16_at(self.units16, start + 2 + 2 * index)?;
                    let value = u16_at(self.units16, start + 2 + 2 * (count + index))? as usize;
                    // A 16-bit value is a string: below the limit in the
                    // pool, above it the bundle's own.
                    let value = if value < self.pool_string16_limit {
                        value
                    } else {
                        value - self.pool_string16_limit + self.pool_string_limit
                    };
                    entries.push((Key::Short(key), URES_STRING_V2 << 28 | value as u32));
                }
            }
            URES_TABLE | URES_TABLE32 if offset == 0 => {}
            URES_TABLE => {
                let start = 4 * offset;
                let count = u16_at(self.data, start)? as usize;
                // The keys, then the values, on 32 bits.
                let values = start + 2 + 2 * (count + (!count & 1));
                for index in 0..count {
                    let key = u16_at(self.data, start + 2 + 2 * index)?;
                    entries.push((Key::Short(key), u32_at(self.data, values + 4 * index)?));
                }
            }
            URES_TABLE32 => {
                let start = 4 * offset;
                let count = u32_at(self.data, start)? as usize;
                for index in 0..count {
                    let key = u32_at(self.data, start + 4 + 4 * index)?;
                    let value = u32_at(self.data, start + 4 + 4 * (count + index))?;
                    entries.push((Key::Long(key), value));
                }
            }
            _ => return Err(unreadable_bundle()),
        }

        Ok(entries)
    }

    fn key<'k>(&'k self, key: Key, pool: Option<&'k ResourceBundle>) -> io::Result<&'k [u8]> {
        let in_pool = |offset: usize| -> io::Result<(&'k [u8], usize)> {
            let pool = pool.ok_or_else(unreadable_bundle)?;
            Ok((pool.data, pool.keys_start + offset))
        };
        let (bytes, start) = match key {
            Key::Short(offset) if (offset as usize) < self.local_key_limit => {
                (self.data, offset as usize)
            }
            Key::Short(offset) => in_pool(offset as usize - self.local_key_limit)?,
            Key::Long(offset) if offset & 0x8000_0000 == 0 => (self.data, offset as usize),
            Key::Long(offset) => in_pool((offset & 0x7fff_ffff) as usize)?,
        };
        let rest = bytes.get(start..).ok_or_else(unreadable_bundle)?;
        let end = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(unreadable_bundle)?;

        Ok(&rest[..end])
    }

    fn string(&self, resource: u32, pool: Option<&ResourceBundle>) -> io::Result<String> {
        let offset = (resource & 0x0fff_ffff) as usize;
        let units = match resource >> 28 {
            URES_STRING | URES_ALIAS if offset == 0 => Vec::new(),
            // Its length on 32 bits, then its units.
            URES_STRING | URES_ALIAS => {
                let length = u32_at(self.data, 4 * offset)? as usize;
                utf16_at(self.data, 4 * offset + 4, length)?
            }
            URES_STRING_V2 => {
                let (units16, start) = if offset < self.pool_string_limit {
                    (pool.ok_or_else(unreadable_bundle)?.units16, 2 * offset)
                } else {
                    (self.units16, 2 * (offset - self.pool_string_limit))
                };
                // Its length in the low surrogates before it, or none: then
                // it ends with a 0.
                let first = u16_at(units16, start)?;
                let unit = |index: usize| -> io::Result<usize> {
                    Ok(u16_at(units16, start + 2 * index)? as usize)
                };
                match first {
                    0xdc00..0xdfef => utf16_at(units16, start + 2, (first & 0x3ff) as usize)?,
                    0xdfef..0xdfff => {
                        let length = (first as usize - 0xdfef) << 16 | unit(1)?;
                        utf16_at(units16, start + 4, length)?
                    }
                    0xdfff => utf16_at(units16, start + 6, unit(1)? << 16 | unit(2)?)?,
                    _ => {
                        let mut units = Vec::new();
                        loop {
                            match u16_at(units16, start + 2 * units.len())? {
                                0 => break units,
                                unit => units.push(unit),
                            }
                        }
                    }
                }
            }
            _ => return Err(unreadable_bundle()),
        };

        String::from_utf16(&units).map_err(|_| unreadable_bundle())
    }
}

/// The data of the running executable, mapped in memory for as long as it
/// runs: the `nativella` command, or an application built from it. None if
/// it links ICU's data instead.
#[cfg(unix)]
pub(crate) fn running() -> io::Result<Option<&'static [u8]>> {
    let mut file = File::open(std::env::current_exe()?)?;
    let end = embedded::bundle_offset(&mut file)?;
    let Some(segment) = find(&mut file, end)? else {
        return Ok(None);
    };

    map(&file, segment).map(Some)
}

#[cfg(unix)]
fn map(file: &File, segment: Segment) -> io::Result<&'static [u8]> {
    use std::os::fd::AsRawFd;

    // From the start of its page: some Linux machines have pages of 64 KiB,
    // larger than ALIGNMENT.
    // SAFETY: sysconf() reads a setting of the system.
    let page =
        u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).map_err(io::Error::other)?;
    let skipped = segment.data_offset % page;
    let length = usize::try_from(skipped + segment.data_length).map_err(io::Error::other)?;
    let offset = libc::off_t::try_from(segment.data_offset - skipped).map_err(io::Error::other)?;
    // SAFETY: a read-only, private mapping of a file this process keeps
    // open through the mapping, never unmapped: the slice lives as long as
    // the process. An update replaces the executable with a new file, which
    // leaves this one as it is.
    let address = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            length,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            offset,
        )
    };
    if address == libc::MAP_FAILED {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: the mapping above, of `length` bytes.
    let mapping = unsafe { std::slice::from_raw_parts(address.cast::<u8>(), length) };
    Ok(&mapping[skipped as usize..])
}

#[cfg(not(unix))]
pub(crate) fn running() -> io::Result<Option<&'static [u8]>> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// A common data file of these items, as ICU writes them.
    fn common_data(items: &[(&str, &[u8])]) -> Vec<u8> {
        let mut items: Vec<Item> = items
            .iter()
            .map(|&(name, bytes)| Item { name, bytes })
            .collect();
        items.sort_by_key(|item| item.name);

        CommonData::write(&header(b"CmnD"), &items.iter().collect::<Vec<_>>())
    }

    /// The header of ICU's files of this format, little-endian, version 3.
    fn header(format: &[u8; 4]) -> Vec<u8> {
        let mut header = vec![0; 32];
        header[..2].copy_from_slice(&32u16.to_le_bytes());
        header[2..4].copy_from_slice(&[0xda, 0x27]);
        header[12..16].copy_from_slice(format);
        header[16] = 3;
        header
    }

    /// A resource bundle of this root, these indexes, then these keys and
    /// 16-bit units.
    fn bundle(root: u32, indexes: [u32; 8], keys: &[u8], units: &[u16]) -> Vec<u8> {
        let mut bundle = header(b"ResB");
        bundle.extend(root.to_le_bytes());
        for index in indexes {
            bundle.extend(index.to_le_bytes());
        }
        bundle.extend(keys);
        for unit in units {
            bundle.extend(unit.to_le_bytes());
        }
        bundle
    }

    /// The items of a tree of ICU's data with these locales, as genrb writes
    /// them: a bundle for each, of a root table of these strings, whose keys
    /// and strings are in the tree's pool.
    fn tree(tree: &str, locales: &[(&str, &[(&str, &str)])]) -> Vec<(String, Vec<u8>)> {
        let mut keys: Vec<u8> = Vec::new();
        let mut key_offsets = HashMap::new();
        let mut strings: Vec<u16> = Vec::new();
        let mut string_offsets = HashMap::new();
        for (key, string) in locales.iter().flat_map(|(_, strings)| strings.iter()) {
            key_offsets.entry(*key).or_insert_with(|| {
                let offset = keys.len() as u16;
                keys.extend(key.bytes().chain([0]));
                offset
            });
            string_offsets.entry(*string).or_insert_with(|| {
                let offset = strings.len() as u16;
                strings.extend(string.encode_utf16().chain([0]));
                offset
            });
        }
        keys.resize(keys.len().next_multiple_of(4), 0xaa);
        strings.resize(strings.len().next_multiple_of(2), 0);

        let keys_top = 9 + keys.len() as u32 / 4;
        let top = keys_top + strings.len() as u32 / 2;
        let limit = strings.len() as u32;
        let pool = bundle(
            0,
            [8 | limit << 8, keys_top, top, top, 0, 2, top, 0],
            &keys,
            &strings,
        );

        let directory = match tree {
            "" => "icudt79l".to_owned(),
            tree => format!("icudt79l/{tree}"),
        };
        let mut items = vec![(format!("{directory}/pool.res"), pool)];
        for (locale, strings) in locales {
            let mut units = vec![0, strings.len() as u16];
            units.extend(strings.iter().map(|(key, _)| key_offsets[key]));
            units.extend(strings.iter().map(|(_, string)| string_offsets[string]));
            units.resize(units.len().next_multiple_of(2), 0xaaaa);
            let top = 9 + units.len() as u32 / 2;
            let indexes = [
                8 | limit << 8,
                9,
                top,
                top,
                strings.len() as u32,
                4 | limit << 16,
                top,
                0,
            ];
            // A root table of 16-bit units, at 1.
            let bundle = bundle(URES_TABLE16 << 28 | 1, indexes, &[], &units);
            items.push((format!("{directory}/{locale}.res"), bundle));
        }

        items
    }

    fn filtered(items: &[(String, Vec<u8>)], languages: &[&str]) -> Vec<String> {
        let items: Vec<(&str, &[u8])> = items
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let languages: Vec<String> = languages
            .iter()
            .map(|&language| language.to_owned())
            .collect();

        names(&filter(&common_data(&items), &languages).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn names(data: &[u8]) -> Vec<&str> {
        CommonData::read(data)
            .unwrap()
            .items
            .iter()
            .map(|item| item.name)
            .collect()
    }

    #[test]
    fn the_languages_keep_their_locales_and_what_is_no_locale() {
        let mut items = tree(
            "",
            &[("en", &[]), ("en_GB", &[]), ("fr", &[]), ("fr_CA", &[])],
        );
        items.extend(tree("coll", &[("fr", &[])]));
        items.extend(
            [
                ("icudt79l/coll/ucadata.icu", "ucadata"),
                ("icudt79l/curr/de.res", "curr de"),
                ("icudt79l/curr/pool.res", "pool"),
                ("icudt79l/de.res", "de"),
                ("icudt79l/ibm-5348_P100-1997.cnv", "windows-1252"),
                ("icudt79l/res_index.res", "index"),
                ("icudt79l/root.res", "root"),
                ("icudt79l/supplementalData.res", "supplemental"),
                ("icudt79l/zh_Hant_TW.res", "zh_Hant_TW"),
            ]
            .map(|(name, bytes)| (name.to_owned(), bytes.as_bytes().to_vec())),
        );

        assert_eq!(
            filtered(&items, &["fr", "en"]),
            [
                "icudt79l/coll/fr.res",
                "icudt79l/coll/pool.res",
                "icudt79l/coll/ucadata.icu",
                "icudt79l/curr/pool.res",
                "icudt79l/en.res",
                "icudt79l/en_GB.res",
                "icudt79l/fr.res",
                "icudt79l/fr_CA.res",
                "icudt79l/ibm-5348_P100-1997.cnv",
                "icudt79l/pool.res",
                "icudt79l/res_index.res",
                "icudt79l/root.res",
                "icudt79l/supplementalData.res",
            ]
        );
    }

    #[test]
    fn the_items_stay_whole_on_16_bytes() {
        let data = common_data(&[("icudt79l/root.res", b"root"), ("icudt79l/zz.cnv", b"zz")]);

        let filtered = filter(&data, &[]).unwrap();

        let common = CommonData::read(&filtered).unwrap();
        let root = &common.items[0];
        assert_eq!(&root.bytes[..4], b"root");
        assert_eq!(root.bytes.len(), 16, "Items stay 16 bytes long, padded.");
        assert!(common.items.iter().all(|item| {
            (item.bytes.as_ptr() as usize - filtered.as_ptr() as usize).is_multiple_of(16)
        }));
    }

    #[test]
    fn a_language_keeps_the_ones_its_locales_fall_back_to() {
        let mut items = tree(
            "",
            &[
                ("en", &[]),
                ("en_IN", &[]),
                ("he", &[]),
                ("hi", &[]),
                ("hi_Latn", &[("%%Parent", "en_IN"), ("Version", "48")]),
                ("iw", &[("%%ALIAS", "he")]),
                ("nb", &[("%%Parent", "no")]),
                ("nn", &[("%%Parent", "no")]),
                ("no", &[]),
                ("no_NO", &[]),
            ],
        );
        items.extend(tree("coll", &[("nb", &[("%%Parent", "no")]), ("no", &[])]));

        assert_eq!(
            filtered(&items, &["nb"]),
            [
                "icudt79l/coll/nb.res",
                "icudt79l/coll/no.res",
                "icudt79l/coll/pool.res",
                "icudt79l/nb.res",
                "icudt79l/no.res",
                "icudt79l/no_NO.res",
                "icudt79l/pool.res",
            ]
        );
        assert_eq!(
            filtered(&items, &["hi", "iw"]),
            [
                "icudt79l/coll/pool.res",
                "icudt79l/en.res",
                "icudt79l/en_IN.res",
                "icudt79l/he.res",
                "icudt79l/hi.res",
                "icudt79l/hi_Latn.res",
                "icudt79l/iw.res",
                "icudt79l/pool.res",
            ]
        );
    }

    #[test]
    fn a_bundle_reads_its_keys_and_strings_in_its_pool() {
        let items = tree("", &[("nb", &[("%%Parent", "no"), ("Version", "48")])]);
        let pool = ResourceBundle::read(&items[0].1).unwrap();
        let bundle = ResourceBundle::read(&items[1].1).unwrap();

        assert_eq!(
            bundle
                .root_string("%%Parent", Some(&pool))
                .unwrap()
                .as_deref(),
            Some("no")
        );
        assert_eq!(
            bundle
                .root_string("Version", Some(&pool))
                .unwrap()
                .as_deref(),
            Some("48")
        );
        assert_eq!(bundle.root_string("%%ALIAS", Some(&pool)).unwrap(), None);
        assert_eq!(
            bundle.root_string("%%Parent", None).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "Its keys are in the pool."
        );
    }

    #[test]
    fn a_locale_that_is_no_bundle_is_refused() {
        let data = common_data(&[("icudt79l/fr.res", b"not a bundle")]);

        let error = filter(&data, &["fr".to_owned()]).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn no_language_keeps_root() {
        let data = common_data(&[("icudt79l/fr.res", b"fr"), ("icudt79l/root.res", b"root")]);

        assert_eq!(names(&filter(&data, &[]).unwrap()), ["icudt79l/root.res"]);
    }

    #[test]
    fn an_unknown_language_is_refused() {
        let data = common_data(&[("icudt79l/fr.res", b"fr"), ("icudt79l/curr/xx.res", b"xx")]);

        for language in ["de", "xx"] {
            let error = filter(&data, &[language.to_owned()]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{language}");
        }
    }

    #[test]
    fn other_data_is_refused() {
        let error = filter(b"\x20\x00\xda\x27 not ICU's data at all", &[]).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn the_data_follows_the_executable_on_a_page_boundary() {
        let executable = vec![7; 1000];
        let mut file = executable.clone();
        write(&mut file, 1000, b"ICU data").unwrap();

        let end = file.len() as u64;
        let segment = find(&mut Cursor::new(&file), end).unwrap().unwrap();

        assert_eq!(
            segment,
            Segment {
                executable_length: 1000,
                data_offset: ALIGNMENT,
                data_length: 8,
            }
        );
        assert_eq!(&file[..1000], executable);
        assert_eq!(&file[ALIGNMENT as usize..][..8], b"ICU data");
    }

    #[test]
    fn an_executable_without_data_has_none() {
        assert_eq!(find(&mut Cursor::new(vec![7; 100]), 100).unwrap(), None);
        assert_eq!(find(&mut Cursor::new(vec![7; 10]), 10).unwrap(), None);
    }

    #[test]
    fn a_trailer_beyond_its_data_is_corrupted() {
        let mut file = vec![7; 1000];
        write(&mut file, 1000, b"ICU data").unwrap();
        // One byte too many before the end the trailer gives.
        file.insert(ALIGNMENT as usize, 0);

        let end = file.len() as u64;
        let error = find(&mut Cursor::new(&file), end).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
