//! The virtual filesystem: files the host puts into the engine (`vfs.put`) for everything that
//! reads or writes a file by path — xrefs, scripts, LISP `open`/`load`/`findfile`, plot
//! configurations, drawing templates, `.lin` and `.pat` files.
//!
//! It is an in-memory map from path to bytes with directories, one per [`crate::Session`]
//! (`Session::vfs`; a server running many sessions never mixes their files). Paths use either
//! separator; `.` and `..` are resolved lexically, a leading `/` is optional (`/plans/a.dxf` and
//! `plans/a.dxf` are the same file) and names are matched without regard to case, as drawings
//! made on desktop systems expect. Directories exist when created ([`Vfs::mkdir`]) or when a file
//! lies below them.
//!
//! The browser build has no other files: a path the VFS doesn't hold is "not found". Native builds
//! fall back to the real filesystem when no mounted file matches: a read of a path the VFS doesn't
//! hold reads the disk, and a write goes to the disk unless the file or its folder is mounted.
//!
//! Everything put into it is bounded ([`MAX_FILE_BYTES`], [`MAX_TOTAL_BYTES`], [`MAX_ENTRIES`]):
//! the host is trusted no more than a file's contents.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::docpath::MAX_PATH_LEN;

/// Largest file the VFS holds.
pub const MAX_FILE_BYTES: usize = 256 << 20;
/// Most bytes the VFS holds in all.
pub const MAX_TOTAL_BYTES: usize = 1 << 30;
/// Most files and directories.
pub const MAX_ENTRIES: usize = 100_000;
/// Most components (folders and the name) in a path.
const MAX_DEPTH: usize = 256;

/// Why a VFS operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VfsError {
    #[error("`{0}` is not a valid file path")]
    BadPath(String),
    #[error("{0}: no such file")]
    NotFound(String),
    #[error("{0}: is a folder")]
    IsDir(String),
    #[error("{0}: a file is in the way of this folder")]
    NotDir(String),
    #[error("{path}: the file is too large ({size} bytes, at most {max})")]
    TooLarge { path: String, size: u64, max: u64 },
    #[error("the virtual filesystem is full (at most {MAX_ENTRIES} entries and {} MB)", MAX_TOTAL_BYTES >> 20)]
    Full,
    #[error("{0}: {1}")]
    Io(String, String),
}

pub type VfsResult<T> = std::result::Result<T, VfsError>;

/// One file or directory in a listing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VfsEntry {
    /// The path as it was put (`/`-separated, no leading `/`).
    pub path: String,
    pub dir: bool,
    /// Bytes (0 for a directory).
    pub size: u64,
}

#[derive(Clone, Debug)]
struct File {
    /// The path as it was put (normalised separators, original case).
    path: String,
    bytes: Arc<Vec<u8>>,
}

#[derive(Debug, Default)]
struct Inner {
    /// Files by lower-case key.
    files: BTreeMap<String, File>,
    /// Directories made with `mkdir`, by lower-case key, with their path as given.
    dirs: BTreeMap<String, String>,
    bytes: usize,
}

/// The engine's virtual filesystem. Cloning shares it (a handle).
#[derive(Clone, Debug, Default)]
pub struct Vfs {
    inner: Arc<Mutex<Inner>>,
}

/// A path normalised: `/`-separated components without `.`, `..` or empty ones. The root is the
/// empty path.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Norm {
    path: String,
    key: String,
}

fn norm(path: &str) -> VfsResult<Norm> {
    let bad = || VfsError::BadPath(path.chars().take(200).collect());
    let t = path.trim();
    if t.len() > MAX_PATH_LEN || t.chars().any(char::is_control) {
        return Err(bad());
    }
    let mut parts: Vec<&str> = Vec::new();
    for c in t.split(['/', '\\']) {
        match c {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(bad());
                }
            }
            c => {
                if parts.len() >= MAX_DEPTH {
                    return Err(bad());
                }
                parts.push(c);
            }
        }
    }
    let path = parts.join("/");
    Ok(Norm { key: path.to_lowercase(), path })
}

/// The lower-case key of `key`'s folder (the root is "").
fn parent(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(p, _)| p)
}

impl Inner {
    fn is_dir(&self, key: &str) -> bool {
        if key.is_empty() || self.dirs.contains_key(key) {
            return true;
        }
        let prefix = format!("{key}/");
        let starts = |k: &String| k.starts_with(&prefix);
        self.files.range(prefix.clone()..).next().is_some_and(|(k, _)| starts(k))
            || self.dirs.range(prefix.clone()..).next().is_some_and(|(k, _)| starts(k))
    }

    fn entries(&self) -> usize {
        self.files.len().saturating_add(self.dirs.len())
    }

    /// A folder of `key` (or `key` itself) that is a file.
    fn file_in_the_way(&self, key: &str) -> Option<String> {
        let mut k = key;
        loop {
            if let Some(f) = self.files.get(k) {
                return Some(f.path.clone());
            }
            if !k.contains('/') {
                return None;
            }
            k = parent(k);
        }
    }

    fn put(&mut self, n: &Norm, bytes: Arc<Vec<u8>>) -> VfsResult<()> {
        if n.key.is_empty() {
            return Err(VfsError::BadPath(n.path.clone()));
        }
        if bytes.len() > MAX_FILE_BYTES {
            return Err(VfsError::TooLarge { path: n.path.clone(), size: bytes.len() as u64, max: MAX_FILE_BYTES as u64 });
        }
        if self.is_dir(&n.key) {
            return Err(VfsError::IsDir(n.path.clone()));
        }
        if let Some(f) = self.file_in_the_way(parent(&n.key)).filter(|_| n.key.contains('/')) {
            return Err(VfsError::NotDir(f));
        }
        let old = self.files.get(&n.key).map_or(0, |f| f.bytes.len());
        let total = self.bytes.saturating_sub(old).saturating_add(bytes.len());
        if total > MAX_TOTAL_BYTES || (old == 0 && !self.files.contains_key(&n.key) && self.entries() >= MAX_ENTRIES) {
            return Err(VfsError::Full);
        }
        self.bytes = total;
        // Keep the case of a file that is replaced (objects refer to it by name).
        let path = self.files.get(&n.key).map_or_else(|| n.path.clone(), |f| f.path.clone());
        self.files.insert(n.key.clone(), File { path, bytes });
        Ok(())
    }
}

impl Vfs {
    /// An empty filesystem.
    pub fn new() -> Self {
        Vfs::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A poisoned lock means a panic elsewhere already happened: keep serving the files.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---------------- the host's side ----------------

    /// Put a file at `path` (replacing one there; its folders appear).
    pub fn put(&self, path: &str, bytes: Vec<u8>) -> VfsResult<()> {
        let n = norm(path)?;
        self.lock().put(&n, Arc::new(bytes))
    }

    /// The bytes of the file at `path`, if the VFS holds one (never the disk).
    pub fn get(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        let n = norm(path).ok()?;
        self.lock().files.get(&n.key).map(|f| f.bytes.clone())
    }

    /// Make a directory (and its parents).
    pub fn mkdir(&self, path: &str) -> VfsResult<()> {
        let n = norm(path)?;
        if n.key.is_empty() {
            return Ok(());
        }
        let mut g = self.lock();
        if let Some(f) = g.file_in_the_way(&n.key) {
            return Err(VfsError::NotDir(f));
        }
        if !g.dirs.contains_key(&n.key) {
            if g.entries() >= MAX_ENTRIES {
                return Err(VfsError::Full);
            }
            g.dirs.insert(n.key, n.path);
        }
        Ok(())
    }

    /// Remove the file at `path`, or the directory and everything below it. Returns the number of
    /// files and directories removed (0: nothing was there).
    pub fn remove(&self, path: &str) -> VfsResult<usize> {
        let n = norm(path)?;
        let mut g = self.lock();
        if n.key.is_empty() {
            let count = g.entries();
            *g = Inner::default();
            return Ok(count);
        }
        if let Some(f) = g.files.remove(&n.key) {
            g.bytes = g.bytes.saturating_sub(f.bytes.len());
            return Ok(1);
        }
        let prefix = format!("{}/", n.key);
        let files: Vec<String> = g.files.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix)).map(|(k, _)| k.clone()).collect();
        let dirs: Vec<String> = g.dirs.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix)).map(|(k, _)| k.clone()).collect();
        let mut count = usize::from(g.dirs.remove(&n.key).is_some());
        for k in files {
            if let Some(f) = g.files.remove(&k) {
                g.bytes = g.bytes.saturating_sub(f.bytes.len());
                count += 1;
            }
        }
        for k in dirs {
            g.dirs.remove(&k);
            count += 1;
        }
        Ok(count)
    }

    /// The files and directories in the directory `dir` ("" or "/": the root), sorted by path;
    /// `recursive` lists everything below it. A directory that holds nothing lists as empty.
    pub fn list(&self, dir: &str, recursive: bool) -> VfsResult<Vec<VfsEntry>> {
        let n = norm(dir)?;
        let g = self.lock();
        if let Some(f) = g.files.get(&n.key) {
            return Err(VfsError::NotDir(f.path.clone()));
        }
        let prefix = if n.key.is_empty() { String::new() } else { format!("{}/", n.key) };
        let depth = if n.key.is_empty() { 0 } else { n.key.split('/').count() };
        let mut out: BTreeMap<String, VfsEntry> = BTreeMap::new();
        let mut add = |path: &str, dir: bool, size: u64| {
            // Work on the path's components: their lower-case forms are the keys.
            let parts: Vec<&str> = path.split('/').collect();
            let Some(rest) = parts.get(depth..).filter(|r| !r.is_empty()) else { return };
            let shown = if recursive { rest.len() } else { 1 };
            for i in 1..=shown {
                let Some(p) = parts.get(..depth + i) else { break };
                let p = p.join("/");
                let last = i == rest.len();
                let e = VfsEntry { path: p.clone(), dir: dir || !last, size: if last { size } else { 0 } };
                out.entry(p.to_lowercase()).or_insert(e);
            }
        };
        for (_, f) in g.files.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix)) {
            add(&f.path, false, f.bytes.len() as u64);
        }
        for (_, p) in g.dirs.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix)) {
            add(p, true, 0);
        }
        Ok(out.into_values().collect())
    }

    /// Files the VFS holds and their total size.
    pub fn usage(&self) -> (usize, usize) {
        let g = self.lock();
        (g.files.len(), g.bytes)
    }

    /// Whether the VFS holds nothing.
    pub fn is_empty(&self) -> bool {
        let g = self.lock();
        g.files.is_empty() && g.dirs.is_empty()
    }

    // ---------------- the engine's side ----------------

    /// Whether the VFS holds a file at `path` (never the disk).
    pub fn has_file(&self, path: &str) -> bool {
        norm(path).is_ok_and(|n| self.lock().files.contains_key(&n.key))
    }

    /// Whether `path` is a directory of the VFS (made, or holding files).
    pub fn has_dir(&self, path: &str) -> bool {
        norm(path).is_ok_and(|n| self.lock().is_dir(&n.key))
    }

    /// Whether a file can be read at `path`: in the VFS or, on native builds, on disk.
    pub fn is_file(&self, path: &str) -> bool {
        self.has_file(path) || native::is_file(path)
    }

    /// Whether `path` is a directory: in the VFS or, on native builds, on disk.
    pub fn is_dir(&self, path: &str) -> bool {
        self.has_dir(path) || native::is_dir(path)
    }

    /// The bytes of the file at `path` (at most `max`): from the VFS, else (native builds) the disk.
    pub fn read(&self, path: &str, max: usize) -> VfsResult<Arc<Vec<u8>>> {
        let n = norm(path)?;
        let found = self.lock().files.get(&n.key).map(|f| f.bytes.clone());
        match found {
            Some(b) if b.len() > max => Err(VfsError::TooLarge { path: path.to_string(), size: b.len() as u64, max: max as u64 }),
            Some(b) => Ok(b),
            None => native::read(path, max).map(Arc::new),
        }
    }

    /// The text of the file at `path` (at most `max` bytes; invalid UTF-8 replaced).
    pub fn read_text(&self, path: &str, max: usize) -> VfsResult<String> {
        self.read(path, max).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// Whether a write to `path` goes to the VFS: always on the web; on native builds when the
    /// file is mounted, when a file is mounted beside it, or when its folder (or a folder above
    /// it) was made with [`Self::mkdir`]. Folders that only lead to mounted files elsewhere do
    /// not count: mounting `/home/me/job/a.dxf` doesn't catch writes to `/home/me/notes.txt`.
    pub fn writes_here(&self, path: &str) -> bool {
        if cfg!(target_arch = "wasm32") {
            return true;
        }
        let Ok(n) = norm(path) else { return false };
        if !n.key.contains('/') {
            return false;
        }
        let g = self.lock();
        if g.files.contains_key(&n.key) {
            return true;
        }
        let folder = parent(&n.key);
        let prefix = format!("{folder}/");
        let beside = g
            .files
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .any(|(k, _)| k.get(prefix.len()..).is_some_and(|rest| !rest.contains('/')));
        if beside {
            return true;
        }
        // A folder made with mkdir, or one above it.
        let mut k = folder;
        loop {
            if g.dirs.contains_key(k) {
                return true;
            }
            if !k.contains('/') {
                return false;
            }
            k = parent(k);
        }
    }

    /// Write `bytes` to `path`: into the VFS (see [`Self::writes_here`]), else to disk (through a
    /// temporary file, so a failed write never leaves half a file).
    pub fn write(&self, path: &str, bytes: Vec<u8>) -> VfsResult<()> {
        if self.writes_here(path) {
            return self.put(path, bytes);
        }
        native::write(path, &bytes)
    }

    /// Append `bytes` to the file at `path` (created if missing), as [`Self::write`] chooses.
    pub fn append(&self, path: &str, bytes: &[u8]) -> VfsResult<()> {
        if self.writes_here(path) {
            let n = norm(path)?;
            let mut g = self.lock();
            let mut data = g.files.get(&n.key).map(|f| f.bytes.as_ref().clone()).unwrap_or_default();
            data.extend_from_slice(bytes);
            return g.put(&n, Arc::new(data));
        }
        native::append(path, bytes)
    }

    /// Whether a file could be created at `path`: its folder exists (VFS or disk).
    pub fn can_create(&self, path: &str) -> bool {
        let Ok(n) = norm(path) else { return false };
        if n.key.is_empty() || self.has_dir(&n.path) {
            return false;
        }
        if self.writes_here(path) {
            return self.lock().file_in_the_way(parent(&n.key)).filter(|_| n.key.contains('/')).is_none();
        }
        native::can_create(path)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io::{Read, Write};
    use std::path::Path;

    use super::{VfsError, VfsResult};

    pub fn is_file(path: &str) -> bool {
        !path.trim().is_empty() && Path::new(path).is_file()
    }

    pub fn is_dir(path: &str) -> bool {
        !path.trim().is_empty() && Path::new(path).is_dir()
    }

    pub fn read(path: &str, max: usize) -> VfsResult<Vec<u8>> {
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::NotFound => VfsError::NotFound(path.to_string()),
            _ => VfsError::Io(path.to_string(), e.to_string()),
        };
        if path.trim().is_empty() {
            return Err(VfsError::BadPath(String::new()));
        }
        let f = std::fs::File::open(path).map_err(io)?;
        if f.metadata().map_err(io)?.is_dir() {
            return Err(VfsError::IsDir(path.to_string()));
        }
        let limit = u64::try_from(max).unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        f.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(io)?;
        if bytes.len() > max {
            return Err(VfsError::TooLarge { path: path.to_string(), size: bytes.len() as u64, max: limit });
        }
        Ok(bytes)
    }

    pub fn write(path: &str, bytes: &[u8]) -> VfsResult<()> {
        let io = |e: std::io::Error| VfsError::Io(path.to_string(), e.to_string());
        let p = Path::new(path);
        let tmp = format!("{path}.bidcad-tmp");
        std::fs::write(&tmp, bytes).map_err(io)?;
        std::fs::rename(&tmp, p).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            io(e)
        })
    }

    pub fn append(path: &str, bytes: &[u8]) -> VfsResult<()> {
        let io = |e: std::io::Error| VfsError::Io(path.to_string(), e.to_string());
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(io)?;
        f.write_all(bytes).map_err(io)
    }

    pub fn can_create(path: &str) -> bool {
        Path::new(path).parent().is_none_or(|d| d.as_os_str().is_empty() || d.is_dir())
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    //! The browser has no files besides the VFS.
    use super::{VfsError, VfsResult};

    pub fn is_file(_path: &str) -> bool {
        false
    }

    pub fn is_dir(_path: &str) -> bool {
        false
    }

    pub fn read(path: &str, _max: usize) -> VfsResult<Vec<u8>> {
        Err(VfsError::NotFound(path.to_string()))
    }

    pub fn write(path: &str, _bytes: &[u8]) -> VfsResult<()> {
        Err(VfsError::Io(path.to_string(), "files are not available here".into()))
    }

    pub fn append(path: &str, _bytes: &[u8]) -> VfsResult<()> {
        Err(VfsError::Io(path.to_string(), "files are not available here".into()))
    }

    pub fn can_create(_path: &str) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "vfs_tests.rs"]
mod tests;
