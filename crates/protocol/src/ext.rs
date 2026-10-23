//! Protocol methods beside the core [`crate::Request`] set: the font registry
//! (`registry.fonts`) and the engine's virtual filesystem (`vfs.*`), where the host mounts the
//! project's files (xrefs, scripts, LISP files, templates, plot configurations, `.lin`/`.pat`
//! files) for the engine to find by path.
//!
//! They use the same envelope (`{ id, method, params }`, file bytes as the message's transferred
//! `bytes`) and are answered with the same [`crate::Response`]: the result is
//! `{ kind: "json", value }` with the value typed per method in [`EXT_METHODS`]
//! (`extMethods.ts` maps each method to its TypeScript result type). The worker decodes a
//! request as an [`ExtEnvelope`] when its method is one of these.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Longest VFS path accepted.
pub const MAX_VFS_PATH: usize = 4096;

/// A path in the virtual filesystem (`/`- or `\`-separated; a leading `/` is optional).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsPathParams {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsListParams {
    /// The directory to list (default: the root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub dir: Option<String>,
    /// Everything below it, not only its own entries.
    #[serde(default)]
    pub recursive: bool,
}

/// A request of the methods added beside the core set: `{ method, params }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "method", content = "params")]
pub enum ExtRequest {
    /// The fonts text styles can use.
    #[serde(rename = "registry.fonts")]
    RegistryFonts,
    /// Mount a file: its contents are the message's `bytes` (transferred).
    #[serde(rename = "vfs.put")]
    VfsPut(VfsPathParams),
    /// A mounted file: answered with its contents as the response's `bytes`.
    #[serde(rename = "vfs.get")]
    VfsGet(VfsPathParams),
    #[serde(rename = "vfs.list")]
    VfsList(VfsListParams),
    /// Remove a file, or a directory with everything in it.
    #[serde(rename = "vfs.remove")]
    VfsRemove(VfsPathParams),
    #[serde(rename = "vfs.mkdir")]
    VfsMkdir(VfsPathParams),
}

/// Each added method and the TypeScript type of its `json` result.
pub const EXT_METHODS: &[(&str, &str)] = &[
    ("registry.fonts", "FontList"),
    ("vfs.put", "VfsFile"),
    ("vfs.get", "VfsFile"),
    ("vfs.list", "VfsListing"),
    ("vfs.remove", "VfsRemoved"),
    ("vfs.mkdir", "VfsFile"),
];

impl ExtRequest {
    /// The method name on the wire.
    pub fn method(&self) -> &'static str {
        match self {
            ExtRequest::RegistryFonts => "registry.fonts",
            ExtRequest::VfsPut(_) => "vfs.put",
            ExtRequest::VfsGet(_) => "vfs.get",
            ExtRequest::VfsList(_) => "vfs.list",
            ExtRequest::VfsRemove(_) => "vfs.remove",
            ExtRequest::VfsMkdir(_) => "vfs.mkdir",
        }
    }

    /// Whether `method` is one of these methods.
    pub fn handles(method: &str) -> bool {
        EXT_METHODS.iter().any(|(m, _)| *m == method)
    }
}

/// An added-method request with its id, as posted to the worker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ExtEnvelope {
    pub id: u32,
    #[serde(flatten)]
    pub request: ExtRequest,
}

/// The fonts a text style can name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FontList {
    /// The built-in stroke font (always available).
    pub stroke: String,
    /// Fonts the host registered (`fonts.register`), by lookup name.
    pub registered: Vec<String>,
    /// Installed system fonts (native builds; the browser has none), as file names.
    pub system: Vec<String>,
}

/// A file or directory of the virtual filesystem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsEntryInfo {
    /// `/`-separated, without a leading `/`, in the case it was put with.
    pub path: String,
    pub dir: bool,
    /// Bytes (0 for a directory).
    pub size: u32,
}

/// The answer to `vfs.put`, `vfs.get` and `vfs.mkdir`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsFile {
    pub path: String,
    pub byte_length: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsListing {
    pub entries: Vec<VfsEntryInfo>,
    /// Files in the whole filesystem and their total size in bytes.
    pub files: u32,
    pub bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct VfsRemoved {
    /// Files and directories removed (0: nothing was there).
    pub removed: u32,
}

impl From<bidcad_engine::vfs::VfsEntry> for VfsEntryInfo {
    fn from(e: bidcad_engine::vfs::VfsEntry) -> Self {
        VfsEntryInfo { path: e.path, dir: e.dir, size: u32::try_from(e.size).unwrap_or(u32::MAX) }
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
