//! The protocol methods beside the core set ([`bidcad_protocol::ExtRequest`]): the font registry
//! and the engine's virtual filesystem. Answered like every request: a [`Outcome`] whose
//! response carries the state delta; the result is `{ kind: "json", value }` typed per method
//! (`EXT_METHODS`).

use bidcad_engine::vfs::{self, VfsError};
use bidcad_protocol::{self as p, ErrorCode, ErrorInfo, ExtRequest, ResultValue};
use serde::Serialize;

use crate::facade::{Facade, Outcome};
use crate::render::Renderer;

type Fallible<T> = Result<T, ErrorInfo>;

fn vfs_err(e: VfsError) -> ErrorInfo {
    let code = match e {
        VfsError::BadPath(_) | VfsError::IsDir(_) | VfsError::NotDir(_) => ErrorCode::BadParams,
        VfsError::NotFound(_) => ErrorCode::Io,
        VfsError::TooLarge { .. } | VfsError::Full => ErrorCode::TooLarge,
        VfsError::Io(..) => ErrorCode::Io,
    };
    ErrorInfo::new(code, e.to_string())
}

fn path_ok(path: &str) -> Fallible<()> {
    if path.len() > p::MAX_VFS_PATH {
        return Err(ErrorInfo::new(ErrorCode::TooLarge, format!("path too long: {} bytes (at most {})", path.len(), p::MAX_VFS_PATH)));
    }
    Ok(())
}

fn json<T: Serialize>(v: &T) -> Fallible<ResultValue> {
    serde_json::to_value(v).map(ResultValue::Json).map_err(|e| ErrorInfo::new(ErrorCode::Internal, e.to_string()))
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl<R: Renderer> Facade<R> {
    /// Answer an added-method request. `bytes` are the file sent with it (`vfs.put`); the
    /// outcome's bytes are the file asked for (`vfs.get`).
    pub fn handle_ext(&mut self, id: u32, request: ExtRequest, bytes: Option<&[u8]>) -> Outcome {
        let mut out_bytes = None;
        let result = self.dispatch_ext(request, bytes, &mut out_bytes);
        let delta = self.delta();
        let (ok, err) = match result {
            Ok(v) => (Some(v), None),
            Err(e) => {
                out_bytes = None;
                (None, Some(e))
            }
        };
        Outcome { response: p::Response { id, ok, err, delta }, bytes: out_bytes }
    }

    fn dispatch_ext(&mut self, request: ExtRequest, bytes: Option<&[u8]>, out: &mut Option<Vec<u8>>) -> Fallible<ResultValue> {
        let fs = &self.session.vfs;
        match request {
            ExtRequest::RegistryFonts => {
                let list: p::FontList =
                    serde_json::from_value(bidcad_engine::cmd::help::font_list()).map_err(|e| ErrorInfo::new(ErrorCode::Internal, e.to_string()))?;
                json(&list)
            }
            ExtRequest::FontsRegister(prm) => {
                let r = crate::fonts::register(&mut self.session, &prm, bytes)?;
                json(&r)
            }
            ExtRequest::FontsNeeds => json(&crate::fonts::needs(&self.session)),
            ExtRequest::VfsPut(prm) => {
                path_ok(&prm.path)?;
                let data = bytes.ok_or_else(|| ErrorInfo::protocol("`vfs.put` needs the file as the message's bytes"))?;
                if data.len() > vfs::MAX_FILE_BYTES {
                    return Err(ErrorInfo::new(
                        ErrorCode::TooLarge,
                        format!("the file is too large: {} MB (at most {} MB)", data.len() >> 20, vfs::MAX_FILE_BYTES >> 20),
                    ));
                }
                fs.put(&prm.path, data.to_vec()).map_err(vfs_err)?;
                json(&p::VfsFile { path: prm.path, byte_length: to_u32(data.len()) })
            }
            ExtRequest::VfsGet(prm) => {
                path_ok(&prm.path)?;
                let data = fs.get(&prm.path).ok_or_else(|| vfs_err(VfsError::NotFound(prm.path.clone())))?;
                let file = p::VfsFile { path: prm.path, byte_length: to_u32(data.len()) };
                *out = Some(data.as_ref().clone());
                json(&file)
            }
            ExtRequest::VfsList(prm) => {
                let dir = prm.dir.unwrap_or_default();
                path_ok(&dir)?;
                let entries = fs.list(&dir, prm.recursive).map_err(vfs_err)?;
                let (files, total) = fs.usage();
                json(&p::VfsListing { entries: entries.into_iter().map(p::VfsEntryInfo::from).collect(), files: to_u32(files), bytes: to_u32(total) })
            }
            ExtRequest::VfsRemove(prm) => {
                path_ok(&prm.path)?;
                let n = fs.remove(&prm.path).map_err(vfs_err)?;
                json(&p::VfsRemoved { removed: to_u32(n) })
            }
            ExtRequest::VfsMkdir(prm) => {
                path_ok(&prm.path)?;
                fs.mkdir(&prm.path).map_err(vfs_err)?;
                json(&p::VfsFile { path: prm.path, byte_length: 0 })
            }
        }
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
