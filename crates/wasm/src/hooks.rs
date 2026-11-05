//! Host hooks: what the I/O-agnostic engine needs from its host, installed once at engine init
//! (the engine keeps the first of each, so they must be in place before any session runs).
//!
//! - `set_io`: DXF/DWG/SVG reading and writing and the plotter (`bidcad-io`); DWG is not
//!   available in the browser build (`bidcad-dwg` compiles to stubs there) and reports so.
//! - `set_write_as`: saving at a chosen DXF version or as binary DXF.
//! - `set_entity_codec`: entities as DXF groups for LISP's `entget`/`entmake`/`entmod`.
//! - `set_deliver`: files the engine produces itself (SAVE, PLOT) go to an outbox the worker
//!   empties after each request, posting each file to the main thread as a transferred buffer.

use std::cell::RefCell;
use std::sync::Once;

use bidcad_engine::cmd::file::{self, EntityCodec, IoHooks, ReadFailure};

/// A file the engine delivered: its name, MIME type and bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Most files waiting in the outbox (a runaway LISP loop plotting forever cannot fill memory).
const MAX_OUTBOX: usize = 64;

thread_local! {
    static OUTBOX: RefCell<Vec<Delivery>> = const { RefCell::new(Vec::new()) };
}

/// The deliver hook: queue the file for the worker to post.
fn deliver(name: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    OUTBOX.with(|o| {
        let mut o = o.try_borrow_mut().map_err(|_| "the file outbox is busy".to_string())?;
        if o.len() >= MAX_OUTBOX {
            return Err("too many files waiting to be delivered".into());
        }
        o.push(Delivery { name: name.to_string(), mime: mime.to_string(), bytes: bytes.to_vec() });
        Ok(())
    })
}

/// The files delivered since the last call, oldest first.
pub fn take_deliveries() -> Vec<Delivery> {
    OUTBOX.with(|o| o.try_borrow_mut().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default())
}

/// A file the reader refused, with its stable code (`file.empty`, …) so the UI can explain it.
pub fn read_failure(e: &bidcad_io::IoError) -> ReadFailure {
    ReadFailure { code: e.read_code().map(|c| c.code().to_string()), message: e.to_string() }
}

static INSTALL: Once = Once::new();

/// Install every host hook (once; later calls do nothing).
pub fn install() {
    INSTALL.call_once(|| {
        file::set_io(IoHooks {
            read: |bytes, name| bidcad_io::read(bytes, name).map_err(|e| read_failure(&e)),
            write: |d, name| bidcad_io::write(d, name).map_err(|e| e.to_string()),
            plot: Some(|d, space, opts| bidcad_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
        });
        file::set_write_as(|d, name, o| {
            bidcad_io::write_with(d, name, &bidcad_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
        });
        file::set_entity_codec(EntityCodec { groups: bidcad_io::entity_groups, entity: bidcad_io::entity_from_groups });
        file::set_deliver(deliver);
    });
}

/// Every hook is installed (a missing one makes features silently report "not available").
pub fn installed() -> bool {
    file::io().is_some() && file::write_as().is_some() && file::entity_codec().is_some() && file::deliver().is_some()
}
