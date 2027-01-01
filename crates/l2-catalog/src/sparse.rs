//! Slim packages for the phone: a package file that keeps only some byte ranges of the original
//! (decrypted) package, at their original offsets, so every offset the index and the objects
//! carry still points where it did. A read that falls outside the kept ranges fails, which the
//! catalog treats like a missing object.
//!
//! Layout: `L2SPARS2`, u64 payload length, u32 range count, per range u64 offset and u64
//! length, u32 patch count, per patch u32 export index and u64 length, then the bytes of every
//! range in order, then the bytes of every patch. A patch replaces an export's bytes with a
//! shorter copy (a texture without its top mip); the export's size in the index shrinks to match.
//! Everything little-endian, unencrypted.

use killer_platform::fs::File;
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAGIC: &[u8; 8] = b"L2SPARS2";

#[derive(Debug, Clone)]
pub struct SparseIndex {
    pub payload_len: u64,
    /// (offset in the package, length, position of the bytes in the file), sorted by offset.
    ranges: Vec<(u64, u64, u64)>,
    /// Export index to (length, position in the file) of its replacement bytes.
    pub patches: HashMap<usize, (u64, u64)>,
}

impl SparseIndex {
    pub fn read(file: &mut File) -> io::Result<Self> {
        file.seek(SeekFrom::Start(0))?;
        let mut head = [0u8; 20];
        file.read_exact(&mut head)?;
        if &head[..8] != MAGIC {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let payload_len = u64::from_le_bytes(head[8..16].try_into().unwrap());
        let count = u32::from_le_bytes(head[16..20].try_into().unwrap()) as usize;
        let mut table = vec![0u8; count * 16];
        file.read_exact(&mut table)?;
        let mut count_bytes = [0u8; 4];
        file.read_exact(&mut count_bytes)?;
        let patch_count = u32::from_le_bytes(count_bytes) as usize;
        let mut patch_table = vec![0u8; patch_count * 12];
        file.read_exact(&mut patch_table)?;
        let mut at = 20 + table.len() as u64 + 4 + patch_table.len() as u64;
        let mut ranges = Vec::with_capacity(count);
        for entry in table.chunks_exact(16) {
            let offset = u64::from_le_bytes(entry[..8].try_into().unwrap());
            let len = u64::from_le_bytes(entry[8..].try_into().unwrap());
            ranges.push((offset, len, at));
            at += len;
        }
        let mut patches = HashMap::with_capacity(patch_count);
        for entry in patch_table.chunks_exact(12) {
            let index = u32::from_le_bytes(entry[..4].try_into().unwrap()) as usize;
            let len = u64::from_le_bytes(entry[4..].try_into().unwrap());
            patches.insert(index, (len, at));
            at += len;
        }
        Ok(Self { payload_len, ranges, patches })
    }

    /// File position of `len` bytes at package offset `offset`, when they are kept.
    fn locate(&self, offset: u64, len: u64) -> Option<u64> {
        let index = self.ranges.partition_point(|r| r.0 <= offset).checked_sub(1)?;
        let (start, size, at) = self.ranges[index];
        (offset + len <= start + size).then(|| at + (offset - start))
    }

    /// Bytes available from package offset `offset` to the end of its range.
    fn available(&self, offset: u64) -> u64 {
        match self.ranges.partition_point(|r| r.0 <= offset).checked_sub(1) {
            Some(index) => {
                let (start, size, _) = self.ranges[index];
                (start + size).saturating_sub(offset)
            }
            None => 0,
        }
    }

    /// The bytes of export `index`: its replacement when it has one, else its kept range.
    pub fn read_export(&self, path: &Path, index: usize, offset: u64, out: &mut Vec<u8>, size: usize) -> io::Result<()> {
        if let Some(&(len, at)) = self.patches.get(&index) {
            out.resize(len as usize, 0);
            let mut file = File::open(path)?;
            file.seek(SeekFrom::Start(at))?;
            return file.read_exact(out);
        }
        out.resize(size, 0);
        self.read_at(path, offset, out)
    }

    pub fn read_at(&self, path: &Path, offset: u64, out: &mut [u8]) -> io::Result<()> {
        let at = self.locate(offset, out.len() as u64).ok_or(io::ErrorKind::NotFound)?;
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(out)
    }
}

/// `Read + Seek` over a slim package, in package offsets.
pub struct SparseReader {
    pub file: File,
    pub index: SparseIndex,
    pub position: u64,
}

impl Read for SparseReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let take = (out.len() as u64).min(self.index.available(self.position)) as usize;
        if take == 0 {
            return if self.position >= self.index.payload_len { Ok(0) } else { Err(io::ErrorKind::NotFound.into()) };
        }
        let at = self.index.locate(self.position, take as u64).ok_or(io::ErrorKind::NotFound)?;
        self.file.seek(SeekFrom::Start(at))?;
        self.file.read_exact(&mut out[..take])?;
        self.position += take as u64;
        Ok(take)
    }
}

impl Seek for SparseReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.position = match from {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(d) => self.position.checked_add_signed(d).ok_or(io::ErrorKind::InvalidInput)?,
            SeekFrom::End(d) => self.index.payload_len.checked_add_signed(d).ok_or(io::ErrorKind::InvalidInput)?,
        };
        Ok(self.position)
    }
}

pub fn is_sparse(path: &Path) -> bool {
    let mut magic = [0u8; 8];
    File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == MAGIC
}

// --- Recording which exports are read -------------------------------------------------------

static RECORDING: Mutex<Option<HashMap<PathBuf, BTreeSet<usize>>>> = Mutex::new(None);
/// Exports read as data (decoded pixels: masks, density maps), which must keep their size.
static DATA: Mutex<Option<HashMap<PathBuf, BTreeSet<usize>>>> = Mutex::new(None);

thread_local! {
    static READING_DATA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with every export it reads noted as data.
pub(crate) fn as_data<T>(f: impl FnOnce() -> T) -> T {
    let before = READING_DATA.with(|d| d.replace(true));
    let out = f();
    READING_DATA.with(|d| d.set(before));
    out
}

/// The exports read as data since `start_recording`.
pub fn take_data() -> HashMap<PathBuf, BTreeSet<usize>> {
    DATA.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default()
}

/// From now on every export the catalog reads is noted, by package file.
pub fn start_recording() {
    *RECORDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
    *DATA.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
}

/// The exports read since `start_recording`, and stops recording.
pub fn take_recording() -> HashMap<PathBuf, BTreeSet<usize>> {
    RECORDING.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default()
}

pub(crate) fn note(path: &Path, index: usize) {
    if let Ok(mut guard) = RECORDING.lock()
        && let Some(map) = guard.as_mut()
    {
        map.entry(path.to_path_buf()).or_default().insert(index);
    }
    if READING_DATA.with(std::cell::Cell::get)
        && let Ok(mut guard) = DATA.lock()
        && let Some(map) = guard.as_mut()
    {
        map.entry(path.to_path_buf()).or_default().insert(index);
    }
}

// --- Writing ---------------------------------------------------------------------------------

/// Notes every byte range read through it.
struct Ranges<R> {
    input: R,
    position: u64,
    seen: Vec<(u64, u64)>,
}

impl<R: Read> Read for Ranges<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(out)?;
        if n > 0 {
            self.seen.push((self.position, n as u64));
        }
        self.position += n as u64;
        Ok(n)
    }
}

impl<R: Seek> Seek for Ranges<R> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.position = self.input.seek(from)?;
        Ok(self.position)
    }
}

fn merge(mut ranges: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    ranges.retain(|r| r.1 > 0);
    ranges.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (start, len) in ranges {
        match out.last_mut() {
            Some(last) if start <= last.0 + last.1 => last.1 = last.1.max(start + len - last.0),
            _ => out.push((start, len)),
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
/// The decrypted package as `Read + Seek` in package offsets, with its length.
fn payload(path: &Path) -> io::Result<(Box<dyn ReadSeek>, u64)> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 28];
    let count = (file.metadata()?.len() as usize).min(header.len());
    file.read_exact(&mut header[..count])?;
    match l2_crypto::Window::of(&header[..count], path).map_err(|e| io::Error::other(format!("{e:?}")))? {
        Some(window) => {
            let len = window.payload_len(&mut file)?;
            Ok((Box::new(crate::PackageFile { file, window }), len))
        }
        None => {
            let bytes = l2_crypto::decrypt_owned(killer_platform::fs::read(path)?, path).map_err(|e| io::Error::other(format!("{e:?}")))?;
            let len = bytes.len() as u64;
            Ok((Box::new(io::Cursor::new(bytes)), len))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
trait ReadSeek: Read + Seek {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Read + Seek> ReadSeek for T {}

#[cfg(not(target_arch = "wasm32"))]
/// Textures whose top mip is at least this wide lose it in a slim copy made with `shrink`.
pub const SHRINK_FROM: u32 = 256;

/// Writes a slim copy of the package at `source` to `target` keeping its index and the exports
/// in `keep`. With `shrink`, plain DXT/RGBA textures of `SHRINK_FROM` pixels or more keep every
/// mip but the largest. Returns the size written.
pub fn write_slim(source: &Path, keep: &BTreeSet<usize>, data: &BTreeSet<usize>, target: &Path, shrink: bool) -> io::Result<u64> {
    let (input, len) = payload(source)?;
    let mut recorder = Ranges { input: io::BufReader::new(input), position: 0, seen: Vec::new() };
    let package = ue2_package::Package::read(&mut recorder, len as usize).map_err(|e| io::Error::other(format!("{e:?}")))?;
    let mut wanted = recorder.seen.clone();
    let mut input = recorder.input;
    let mut patches: Vec<(usize, Vec<u8>)> = Vec::new();
    for &index in keep {
        let Some(export) = package.exports().get(index) else { continue };
        if shrink && !data.contains(&index) && package.class_name(export).eq_ignore_ascii_case("Texture") {
            let mut bytes = vec![0u8; export.serial_size];
            input.seek(SeekFrom::Start(export.serial_offset as u64))?;
            input.read_exact(&mut bytes)?;
            if let Some((smaller, format, width)) = ue2_assets::without_top_mips(&package, &bytes, export, 1) {
                use ue2_assets::TextureFormat::{Dxt1, Dxt3, Dxt5, Rgba8};
                if width >= SHRINK_FROM && matches!(format, Dxt1 | Dxt3 | Dxt5 | Rgba8) {
                    patches.push((index, smaller));
                    continue;
                }
            }
        }
        wanted.push((export.serial_offset as u64, export.serial_size as u64));
    }
    let ranges = merge(wanted);
    let mut out = io::BufWriter::new(std::fs::File::create(target)?);
    out.write_all(MAGIC)?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(&(ranges.len() as u32).to_le_bytes())?;
    for (offset, size) in &ranges {
        out.write_all(&offset.to_le_bytes())?;
        out.write_all(&size.to_le_bytes())?;
    }
    out.write_all(&(patches.len() as u32).to_le_bytes())?;
    for (index, bytes) in &patches {
        out.write_all(&(*index as u32).to_le_bytes())?;
        out.write_all(&(bytes.len() as u64).to_le_bytes())?;
    }
    let mut written = 24 + 16 * ranges.len() as u64 + 12 * patches.len() as u64;
    let mut buffer = Vec::new();
    for (offset, size) in &ranges {
        buffer.resize(*size as usize, 0);
        input.seek(SeekFrom::Start(*offset))?;
        input.read_exact(&mut buffer)?;
        out.write_all(&buffer)?;
        written += size;
    }
    for (_, bytes) in &patches {
        out.write_all(bytes)?;
        written += bytes.len() as u64;
    }
    out.flush()?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merging_joins_overlapping_and_touching_ranges() {
        assert_eq!(merge(vec![(10, 5), (0, 4), (4, 2), (12, 10), (40, 0)]), vec![(0, 6), (10, 12)]);
    }
}
