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
            request => self.dispatch_3d(request, out),
        }
    }

    /// The `view3d.*` methods.
    fn dispatch_3d(&mut self, request: ExtRequest, out: &mut Option<Vec<u8>>) -> Fallible<ResultValue> {
        self.session.state().map_err(|e| p::map::error(&e))?;
        // They act on what is on screen now, not on what the last frame showed.
        self.view3d.sync(&mut self.session, None);
        let angle = |v: f64, what: &str| crate::facade::finite(v, what).map(|v| v.clamp(-1e4, 1e4));
        match request {
            ExtRequest::View3dOrbit(q) => {
                let (right, up) = (angle(q.right, "right")?, angle(q.up, "up")?);
                self.view3d.orbit(&self.session, right, up);
            }
            ExtRequest::View3dTurn(q) => self.view3d.turn(angle(q.azimuth, "azimuth")?, angle(q.elevation, "elevation")?, q.smooth),
            ExtRequest::View3dSection(q) => self.view3d.set_section(&q)?,
            ExtRequest::View3dHide(q) => self.view3d.set_hidden(q)?,
            ExtRequest::View3dOptions(q) => self.view3d.set_options(q)?,
            ExtRequest::View3dWalk(q) => {
                if q.on && !self.shows3d() {
                    return Err(ErrorInfo::new(ErrorCode::BadParams, "Turn on the 3D view to walk."));
                }
                let d = std::sync::Arc::clone(&self.session.state().map_err(|e| p::map::error(&e))?.doc);
                if q.on {
                    // The keys walk from now on.
                    self.activate(p::Half3d::Model);
                }
                self.view3d.set_walk(&d, &q)?;
            }
            ExtRequest::View3dSteer(q) => self.view3d.steer(&q)?,
            ExtRequest::View3dMovement(q) => self.view3d.set_movement(q)?,
            ExtRequest::View3dHandle(q) => self.handle3d(&q)?,
            ExtRequest::View3dGo(q) => {
                if !self.shows3d() {
                    return Err(ErrorInfo::new(ErrorCode::BadParams, "Turn on the 3D view first."));
                }
                self.view3d.go_along(q.to);
            }
            ExtRequest::View3dPlan => {
                let d = std::sync::Arc::clone(&self.session.state().map_err(|e| p::map::error(&e))?.doc);
                return json(&self.view3d.plan(&d));
            }
            ExtRequest::View3dTool(q) => {
                self.view3d.input.cancel_window();
                self.view3d.tool = q.tool;
            }
            ExtRequest::View3dRooms => {
                let d = std::sync::Arc::clone(&self.session.state().map_err(|e| p::map::error(&e))?.doc);
                return json(&self.view3d.rooms(&d));
            }
            ExtRequest::View3dTour(q) => {
                let now = self.view3d.clock;
                let r = self.view3d.tour(&self.session, &q, now)?;
                self.view3d.store(&mut self.session);
                return json(&r);
            }
            ExtRequest::View3dFilm(q) => {
                let d = std::sync::Arc::clone(&self.session.state().map_err(|e| p::map::error(&e))?.doc);
                let (file, bytes) = self.view3d.film(&d, &q)?;
                *out = Some(bytes);
                return json(&file);
            }
            ExtRequest::View3dScene(q) => {
                let (file, bytes) = self.view3d.scene_for_render(&self.session, &q)?;
                *out = Some(bytes);
                return json(&file);
            }
            ExtRequest::View3dExport(q) => {
                self.view3d.loading.say(p::LoadingStage::Exporting, 0, 0);
                let made = crate::export3d::run(&mut self.session, q.params);
                self.answered();
                let (list, bytes) = made?;
                *out = Some(bytes);
                return json(&list);
            }
            ExtRequest::DebugDropGpu => {
                if !(crate::TEST_HOOKS || cfg!(test)) {
                    return Err(ErrorInfo::new(ErrorCode::Unsupported, "test hooks are not available in this build"));
                }
                self.renderer.lose_device();
            }
            _ => {}
        }
        self.view3d.store(&mut self.session);
        json(&p::View3dStatus {
            view: self.view3d.info(&self.session, &self.renderer, self.shows3d(), self.split_info()),
            camera: self.view3d.camera(),
        })
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
