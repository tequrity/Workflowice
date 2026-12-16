//! Attachment contents — encrypted files `files/<id>.bin`. File names are random, so not even document names are
//! visible on disk.
//!
//! Two formats:
//! - **1** (before 0.52.0) — the whole file as one `crypto::seal` ciphertext. Can only be read whole.
//! - **2** — chunks of [`CHUNK`] bytes, each encrypted separately: the file is written and read as a
//!   stream, so sync doesn't hold an attachment in memory whole. Layout: `WFF2` ‖ content size (u64 BE) ‖ chunks
//!   `[length u32 BE][seal(chunk)]`. A chunk's associated data is the file id, the chunk number and whether it is
//!   the last one: chunks can't be reordered, truncated or appended unnoticed.
//!
//! New files are written in format 2, old ones are read as they were — there's no need to rewrite them.

use crate::tr;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::crypto::{self, SecretKey};
use crate::error::{AppError, AppResult};

/// Largest file that can be attached: 200 MB.
pub const MAX_FILE_BYTES: usize = 200 * 1024 * 1024;
/// Format 2 chunk before encryption (the same as the sync chunk).
pub const CHUNK: usize = 4 * 1024 * 1024;
const MAGIC: &[u8; 4] = b"WFF2";
const HEADER: u64 = 12;
/// XChaCha20-Poly1305 nonce + tag.
const SEAL_OVERHEAD: usize = 24 + 16;

pub struct FileStore {
    dir: PathBuf,
    limit: usize,
}

/// The label has the former product name and is part of the file format: it is needed to open existing attachments. Do
/// not rename.
fn aad(id: &str) -> Vec<u8> {
    format!("timetracker/file/{id}").into_bytes()
}

/// The same label for files encrypted in chunks.
fn chunk_aad(id: &str, idx: u64, last: bool) -> Vec<u8> {
    format!("timetracker/file/{id}/2/{idx}/{}", u8::from(last)).into_bytes()
}

fn check_id(id: &str) -> AppResult<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(AppError::Invalid(tr!(BadFileId)));
    }
    Ok(())
}

fn too_big() -> AppError {
    AppError::Invalid(tr!(FileOver200Mb))
}

fn damaged() -> AppError {
    AppError::Crypto(tr!(AttachmentDamaged))
}

impl FileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            limit: MAX_FILE_BYTES,
        }
    }

    /// The same with a different size limit — to test the limit without 200 MB of data.
    #[cfg(test)]
    pub fn with_limit(dir: impl Into<PathBuf>, limit: usize) -> Self {
        Self {
            dir: dir.into(),
            limit,
        }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.bin"))
    }

    /// Encrypts and stores; returns the new id.
    pub fn put(&self, key: &SecretKey, bytes: &[u8]) -> AppResult<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.put_as(key, &id, bytes)?;
        Ok(id)
    }

    /// Stores under an already known id — an attachment that came from another device.
    pub fn put_as(&self, key: &SecretKey, id: &str, bytes: &[u8]) -> AppResult<()> {
        if bytes.len() > self.limit {
            return Err(too_big());
        }
        let mut w = self.writer(key, id)?;
        w.write_all(bytes)?;
        w.finish()
    }

    pub fn exists(&self, id: &str) -> bool {
        check_id(id).is_ok() && self.path(id).exists()
    }

    /// The whole content in memory, for display in the app. Sync reads it as a stream ([`FileStore::reader`]).
    pub fn get(&self, key: &SecretKey, id: &str) -> AppResult<Vec<u8>> {
        let mut r = self.reader(key, id)?;
        #[cfg(test)]
        tests::note_whole_read(id);
        let mut out = Vec::with_capacity(r.len().min(self.limit as u64) as usize);
        r.read_to_end(&mut out).map_err(unwrap_io)?;
        Ok(out)
    }

    /// Streaming read: at most one chunk in memory (a format 1 file is read whole).
    pub fn reader(&self, key: &SecretKey, id: &str) -> AppResult<FileReader> {
        check_id(id)?;
        let p = self.path(id);
        if !p.exists() {
            return Err(AppError::NotFound(tr!(WhatFile)));
        }
        let mut f = File::open(&p)?;
        let size = f.metadata()?.len();
        let mut head = [0u8; HEADER as usize];
        if size >= HEADER && f.read_exact(&mut head).is_ok() && &head[..4] == MAGIC {
            let len = u64::from_be_bytes(head[4..].try_into().expect("8 bytes"));
            let mut r = FileReader::Chunked(Chunked {
                f: BufReader::new(f),
                key: key.clone(),
                id: id.to_string(),
                size,
                pos: HEADER,
                idx: 0,
                len,
                produced: 0,
                buf: Vec::new(),
                at: 0,
                done: false,
            });
            // The first chunk is decrypted right away. If that fails, this may be a format 1 file whose random nonce
            // happens to start with `WFF2`, so it is tried as format 1.
            if let FileReader::Chunked(c) = &mut r
                && c.next_chunk().is_ok()
            {
                return Ok(r);
            }
        }
        let sealed = std::fs::read(&p)?;
        let plain = crypto::open(key, &sealed, &aad(id))?;
        Ok(FileReader::Whole(std::io::Cursor::new(plain)))
    }

    /// Streaming write into a temporary file alongside; the file becomes visible only after [`FileWriter::finish`]. An
    /// interrupted write (error, network drop, `FileWriter` dropped) leaves neither an attachment nor a temporary file.
    pub fn writer(&self, key: &SecretKey, id: &str) -> AppResult<FileWriter> {
        check_id(id)?;
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = self
            .dir
            .join(format!(".{id}.bin.{}-{n}.wf-tmp", std::process::id()));
        std::fs::create_dir_all(&self.dir)?; // the attachments folder is created with the first file
        let mut f = File::create(&tmp)?;
        f.write_all(&[0u8; HEADER as usize])?;
        Ok(FileWriter {
            f: Some(f),
            tmp,
            dest: self.path(id),
            key: key.clone(),
            id: id.to_string(),
            buf: Vec::with_capacity(CHUNK),
            idx: 0,
            total: 0,
            limit: self.limit,
        })
    }

    /// Removes temporary files of writes interrupted by a crash or power loss. Call right after the profile is opened,
    /// while nothing writes to this folder yet.
    pub fn sweep_temps(&self) {
        let Ok(dir) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for e in dir.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') && name.ends_with(".wf-tmp") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        check_id(id)?;
        let p = self.path(id);
        if p.exists() {
            std::fs::remove_file(p)?;
        }
        Ok(())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// A decryption error wrapped into `std::io::Error` by the `Read` interface, turned back into `AppError`.
pub(crate) fn unwrap_io(e: std::io::Error) -> AppError {
    if e.get_ref().is_some_and(|i| i.is::<AppError>()) {
        return *e
            .into_inner()
            .expect("present")
            .downcast::<AppError>()
            .expect("AppError");
    }
    e.into()
}

fn io(e: AppError) -> std::io::Error {
    std::io::Error::other(e)
}

/// An attachment read as a stream.
pub enum FileReader {
    Whole(std::io::Cursor<Vec<u8>>),
    Chunked(Chunked),
}

pub struct Chunked {
    f: BufReader<File>,
    key: SecretKey,
    id: String,
    size: u64,
    pos: u64,
    idx: u64,
    /// Content size from the header: for splitting into sync chunks; the match is checked at the end.
    len: u64,
    produced: u64,
    buf: Vec<u8>,
    at: usize,
    done: bool,
}

impl Chunked {
    fn next_chunk(&mut self) -> AppResult<()> {
        if self.pos >= self.size {
            // The last chunk always exists (even in an empty file), so end of file without it means a truncated file.
            return Err(damaged());
        }
        let mut n = [0u8; 4];
        self.f.read_exact(&mut n).map_err(|_| damaged())?;
        let n = u32::from_be_bytes(n) as usize;
        if n > CHUNK + SEAL_OVERHEAD || self.pos + 4 + n as u64 > self.size {
            return Err(damaged());
        }
        let mut sealed = vec![0u8; n];
        self.f.read_exact(&mut sealed).map_err(|_| damaged())?;
        self.pos += 4 + n as u64;
        let last = self.pos == self.size;
        self.buf = crypto::open(&self.key, &sealed, &chunk_aad(&self.id, self.idx, last))
            .map_err(|_| damaged())?;
        self.at = 0;
        self.idx += 1;
        self.produced += self.buf.len() as u64;
        if self.produced > self.len || (last && self.produced != self.len) {
            return Err(damaged());
        }
        self.done = last;
        Ok(())
    }
}

impl FileReader {
    /// Content size.
    pub fn len(&self) -> u64 {
        match self {
            Self::Whole(c) => c.get_ref().len() as u64,
            Self::Chunked(c) => c.len,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The next `max` bytes (fewer only at the end of the file).
    pub fn read_part(&mut self, max: usize) -> AppResult<Vec<u8>> {
        let mut out = Vec::with_capacity(max.min(self.len() as usize));
        self.by_ref()
            .take(max as u64)
            .read_to_end(&mut out)
            .map_err(unwrap_io)?;
        Ok(out)
    }
}

impl Read for FileReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Whole(c) => c.read(out),
            Self::Chunked(c) => loop {
                if c.at < c.buf.len() {
                    let n = out.len().min(c.buf.len() - c.at);
                    out[..n].copy_from_slice(&c.buf[c.at..c.at + n]);
                    c.at += n;
                    return Ok(n);
                }
                if c.done || out.is_empty() {
                    return Ok(0);
                }
                c.next_chunk().map_err(io)?;
            },
        }
    }
}

/// An attachment written as a stream (see [`FileStore::writer`]).
pub struct FileWriter {
    f: Option<File>,
    tmp: PathBuf,
    dest: PathBuf,
    key: SecretKey,
    id: String,
    buf: Vec<u8>,
    idx: u64,
    total: u64,
    limit: usize,
}

impl FileWriter {
    fn seal(&mut self, last: bool) -> AppResult<()> {
        let sealed = crypto::seal(&self.key, &self.buf, &chunk_aad(&self.id, self.idx, last))?;
        let f = self.f.as_mut().ok_or_else(damaged)?;
        f.write_all(&(sealed.len() as u32).to_be_bytes())?;
        f.write_all(&sealed)?;
        self.buf.clear();
        self.idx += 1;
        Ok(())
    }

    /// Writes the last chunk and the size, and makes the file visible.
    pub fn finish(mut self) -> AppResult<()> {
        self.seal(true)?;
        let mut f = self.f.take().ok_or_else(damaged)?;
        let mut head = MAGIC.to_vec();
        head.extend(self.total.to_be_bytes());
        let done = (|| -> AppResult<()> {
            f.seek(SeekFrom::Start(0))?;
            f.write_all(&head)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&self.tmp, &self.dest)?;
            Ok(())
        })();
        if done.is_err() {
            let _ = std::fs::remove_file(&self.tmp);
        }
        done
    }
}

impl Write for FileWriter {
    fn write(&mut self, mut data: &[u8]) -> std::io::Result<usize> {
        let n = data.len();
        if self.total + n as u64 > self.limit as u64 {
            return Err(io(too_big()));
        }
        while !data.is_empty() {
            // A full chunk is encrypted only once more bytes arrive: the last chunk is written by `finish`.
            if self.buf.len() == CHUNK {
                self.seal(false).map_err(io)?;
            }
            let take = data.len().min(CHUNK - self.buf.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
        }
        self.total += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for FileWriter {
    fn drop(&mut self) {
        // Not finished (`finish` takes the file): the temporary file is removed.
        if self.f.take().is_some() {
            let _ = std::fs::remove_file(&self.tmp);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    static WHOLE: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub(crate) fn note_whole_read(id: &str) {
        WHOLE.lock().unwrap().push(id.to_string());
    }

    /// Whether the attachment was read whole into memory (`FileStore::get`); sync must read it as a stream.
    pub(crate) fn was_read_whole(id: &str) -> bool {
        WHOLE.lock().unwrap().iter().any(|x| x == id)
    }

    fn store() -> (tempfile::TempDir, FileStore) {
        let d = tempfile::tempdir().unwrap();
        let fs = FileStore::new(d.path());
        (d, fs)
    }

    fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 31 % 251) as u8).collect()
    }

    fn entries(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// A file in the pre-0.52.0 format — a single ciphertext.
    fn put_v1(fs: &FileStore, key: &SecretKey, id: &str, bytes: &[u8]) {
        std::fs::write(fs.path(id), crypto::seal(key, bytes, &aad(id)).unwrap()).unwrap();
    }

    #[test]
    fn put_get_roundtrip_and_file_is_encrypted() {
        let (d, fs) = store();
        let key = crypto::random_key();
        let id = fs.put(&key, b"%PDF-1.7 secret").unwrap();
        assert_eq!(fs.get(&key, &id).unwrap(), b"%PDF-1.7 secret");
        let raw = std::fs::read(d.path().join(format!("{id}.bin"))).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
    }

    #[test]
    fn path_traversal_id_is_rejected() {
        let (_d, fs) = store();
        assert!(matches!(
            fs.get(&crypto::random_key(), "../vault"),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            fs.writer(&crypto::random_key(), "../vault"),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn new_files_are_chunked_and_read_back_in_parts() {
        let (_d, fs) = store();
        let key = crypto::random_key();
        for n in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 5] {
            let want = data(n);
            let id = fs.put(&key, &want).unwrap();
            let raw = std::fs::read(fs.path(&id)).unwrap();
            assert_eq!(&raw[..4], MAGIC, "format 2");
            let mut r = fs.reader(&key, &id).unwrap();
            assert_eq!(r.len(), n as u64);
            let mut got = Vec::new();
            loop {
                let p = r.read_part(CHUNK).unwrap();
                assert!(p.len() <= CHUNK);
                if p.is_empty() {
                    break;
                }
                got.extend(p);
            }
            assert_eq!(got, want, "size {n}");
        }
    }

    #[test]
    fn files_of_the_old_format_are_still_read() {
        let (_d, fs) = store();
        let key = crypto::random_key();
        let id = uuid::Uuid::new_v4().to_string();
        let want = data(CHUNK + 10);
        put_v1(&fs, &key, &id, &want);
        assert_eq!(fs.get(&key, &id).unwrap(), want);
        let mut r = fs.reader(&key, &id).unwrap();
        assert_eq!(r.len(), want.len() as u64);
        assert_eq!(r.read_part(CHUNK).unwrap(), want[..CHUNK]);
        assert_eq!(r.read_part(CHUNK).unwrap(), want[CHUNK..]);
    }

    #[test]
    fn an_old_file_whose_nonce_starts_like_the_new_format_is_still_old() {
        use chacha20poly1305::aead::{Aead, KeyInit, Payload};
        use chacha20poly1305::{XChaCha20Poly1305, XNonce};
        let (_d, fs) = store();
        let key = crypto::random_key();
        let id = uuid::Uuid::new_v4().to_string();
        // A format 1 file whose random nonce happens to start with `WFF2` (a 1 in 4 billion chance, but not zero).
        let mut nonce = [7u8; 24];
        nonce[..4].copy_from_slice(MAGIC);
        let ct = XChaCha20Poly1305::new_from_slice(&key[..])
            .unwrap()
            .encrypt(
                &XNonce::try_from(&nonce[..]).unwrap(),
                Payload {
                    msg: b"old file",
                    aad: &aad(&id),
                },
            )
            .unwrap();
        let mut sealed = nonce.to_vec();
        sealed.extend(ct);
        std::fs::write(fs.path(&id), &sealed).unwrap();
        assert_eq!(fs.get(&key, &id).unwrap(), b"old file");
    }

    #[test]
    fn reordered_truncated_or_extended_chunks_are_refused() {
        let (_d, fs) = store();
        let key = crypto::random_key();
        let id = fs.put(&key, &data(2 * CHUNK + 7)).unwrap();
        let raw = std::fs::read(fs.path(&id)).unwrap();
        // Chunk boundaries.
        let mut cuts = vec![HEADER as usize];
        while *cuts.last().unwrap() < raw.len() {
            let at = *cuts.last().unwrap();
            let n = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            cuts.push(at + 4 + n);
        }
        assert_eq!(cuts.len(), 4, "three chunks");
        let try_read = |bytes: &[u8]| {
            std::fs::write(fs.path(&id), bytes).unwrap();
            fs.get(&key, &id)
        };
        // Without the last chunk.
        assert!(try_read(&raw[..cuts[2]]).is_err());
        // Chunks 0 and 1 swapped.
        let mut swapped = raw[..cuts[0]].to_vec();
        swapped.extend(&raw[cuts[1]..cuts[2]]);
        swapped.extend(&raw[cuts[0]..cuts[1]]);
        swapped.extend(&raw[cuts[2]..]);
        assert!(try_read(&swapped).is_err());
        // An extra chunk appended.
        let mut longer = raw.clone();
        longer.extend(&raw[cuts[0]..cuts[1]]);
        assert!(try_read(&longer).is_err());
        // Size in the header tampered with.
        let mut head = raw.clone();
        head[4..12].copy_from_slice(&1u64.to_be_bytes());
        assert!(try_read(&head).is_err());
        assert!(try_read(&raw).is_ok());
    }

    #[test]
    fn an_unfinished_write_leaves_neither_the_file_nor_a_temporary() {
        let (d, fs) = store();
        let key = crypto::random_key();
        let id = uuid::Uuid::new_v4().to_string();
        let mut w = fs.writer(&key, &id).unwrap();
        w.write_all(&data(CHUNK + 3)).unwrap();
        drop(w);
        assert!(!fs.exists(&id));
        assert!(entries(d.path()).is_empty(), "{:?}", entries(d.path()));
    }

    #[test]
    fn the_size_limit_holds_while_streaming() {
        let d = tempfile::tempdir().unwrap();
        let fs = FileStore::with_limit(d.path(), CHUNK + 10);
        let key = crypto::random_key();
        let id = uuid::Uuid::new_v4().to_string();
        let mut w = fs.writer(&key, &id).unwrap();
        w.write_all(&data(CHUNK)).unwrap();
        w.write_all(&data(10)).unwrap();
        let e = w.write_all(&[1]).unwrap_err();
        assert!(e.to_string().contains("200 МБ"), "{e}");
        drop(w);
        assert!(!fs.exists(&id));
        assert!(entries(d.path()).is_empty());
        assert!(matches!(
            fs.put(&key, &data(CHUNK + 11)),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn leftover_temporaries_are_swept_but_files_stay() {
        let (d, fs) = store();
        let key = crypto::random_key();
        let id = fs.put(&key, b"x").unwrap();
        let w = fs.writer(&key, &uuid::Uuid::new_v4().to_string()).unwrap();
        std::mem::forget(w); // like an app crash mid-write
        assert_eq!(entries(d.path()).len(), 2);
        fs.sweep_temps();
        assert_eq!(entries(d.path()), vec![format!("{id}.bin")]);
    }
}
