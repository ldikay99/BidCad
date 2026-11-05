//! The shape fonts registered at run time (the browser's user fonts, fonts dropped with a
//! drawing, tests): parsed once, shared by every text that names them.
//!
//! Names are keyed like text style font names: trimmed, lower case, without `.shx`
//! (`ROMANS.SHX`, `romans.shx` and `romans` are one font).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use super::{ShxError, ShxFont, ShxKind};

/// Most names (fonts and aliases) registered at once.
pub const MAX_REGISTERED: usize = 256;
/// Most bytes of shape fonts kept registered at once.
pub const MAX_TOTAL_BYTES: usize = 128 << 20;
/// Most aliases one registration carries.
pub const MAX_ALIASES: usize = 64;
/// Longest font name accepted.
const MAX_NAME: usize = 255;

#[derive(Default)]
struct Registry {
    fonts: BTreeMap<String, Arc<ShxFont>>,
}

fn lock() -> MutexGuard<'static, Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Registry::default())).lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lookup key of a font name: trimmed, lower case, without the `.shx` extension.
pub fn key(name: &str) -> String {
    let n = name.trim().to_ascii_lowercase();
    n.strip_suffix(".shx").unwrap_or(&n).trim().to_string()
}

/// Why a registration was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// An empty or overlong name.
    BadName,
    /// The bytes are not a usable shape font.
    Font(ShxError),
    /// Too many names or bytes registered.
    TooMany,
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadName => write!(f, "a shape font needs a name"),
            Self::Font(e) => e.fmt(f),
            Self::TooMany => write!(f, "more than {MAX_REGISTERED} shape fonts or {} MB of them are registered", MAX_TOTAL_BYTES >> 20),
        }
    }
}

impl std::error::Error for RegistryError {}

/// Register a compiled shape font under `name` (`romans.shx`). Returns its listed name.
pub fn register(name: &str, bytes: Vec<u8>) -> Result<String, RegistryError> {
    register_with_aliases(name, &[], bytes).map(|mut names| names.swap_remove(0))
}

/// Register a compiled shape font under `name` and every one of `aliases`, all sharing one parsed
/// copy. Registering a name again replaces its font. Returns the listed names (`key.shx`),
/// `name`'s first; nothing is registered when any name is refused.
pub fn register_with_aliases(name: &str, aliases: &[&str], bytes: Vec<u8>) -> Result<Vec<String>, RegistryError> {
    if aliases.len() > MAX_ALIASES {
        return Err(RegistryError::TooMany);
    }
    let mut keys: Vec<String> = Vec::with_capacity(aliases.len() + 1);
    for n in std::iter::once(&name).chain(aliases) {
        let k = key(n);
        if k.is_empty() || k.len() > MAX_NAME {
            return Err(RegistryError::BadName);
        }
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let size = bytes.len();
    let font = Arc::new(ShxFont::parse(bytes).map_err(RegistryError::Font)?);
    let mut g = lock();
    let new = keys.iter().filter(|k| !g.fonts.contains_key(*k)).count();
    if g.fonts.len().saturating_add(new) > MAX_REGISTERED {
        return Err(RegistryError::TooMany);
    }
    // Bytes of the fonts that stay registered (the names re-registered here drop theirs).
    let mut seen: Vec<*const ShxFont> = Vec::new();
    let mut kept = 0usize;
    for (k, f) in &g.fonts {
        let p = Arc::as_ptr(f);
        if !keys.contains(k) && !seen.contains(&p) {
            seen.push(p);
            kept = kept.saturating_add(f.bytes.len());
        }
    }
    if kept.saturating_add(size) > MAX_TOTAL_BYTES {
        return Err(RegistryError::TooMany);
    }
    for k in &keys {
        g.fonts.insert(k.clone(), Arc::clone(&font));
    }
    Ok(keys.into_iter().map(|k| format!("{k}.shx")).collect())
}

/// Remove a registered shape font name; true if it was registered.
pub fn unregister(name: &str) -> bool {
    lock().fonts.remove(&key(name)).is_some()
}

/// The registered shape font names (`key.shx`), sorted.
pub fn list() -> Vec<String> {
    lock().fonts.keys().map(|k| format!("{k}.shx")).collect()
}

/// The registered shape font with this name (`romans.shx`, `ROMANS`), if any.
pub fn find(name: &str) -> Option<Arc<ShxFont>> {
    let k = key(name);
    if k.is_empty() {
        return None;
    }
    lock().fonts.get(&k).cloned()
}

/// The registered big fonts, by name order (each font once): characters a shape font lacks are
/// looked up in them.
pub fn registered_big_fonts() -> Vec<Arc<ShxFont>> {
    let g = lock();
    let mut out: Vec<Arc<ShxFont>> = Vec::new();
    for f in g.fonts.values() {
        if f.kind() == ShxKind::BigFont && !out.iter().any(|o| Arc::ptr_eq(o, f)) {
            out.push(f.clone());
        }
    }
    out
}
