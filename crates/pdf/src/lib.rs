//! PDF plans: which sheets a file has, small pictures of them, and a sheet as objects that can be edited.
//!
//! [`contract`] is what everybody speaks (commands, browser, strip of sheets). With the feature `read` there is
//! also [`Document`], the reader:
//!
//! ```no_run
//! # #[cfg(feature = "read")] fn f(bytes: Vec<u8>) -> Result<(), bidcad_pdf::PdfError> {
//! let file = bidcad_pdf::Document::open(bytes, None)?;
//! let list = file.sheets(&mut |_| true)?;
//! let small = file.picture(1, 320)?;            // RGBA
//! # Ok(()) }
//! ```
//!
//! A PDF from outside is not trusted. Before a sheet is interpreted its instructions are counted, everything that
//! it draws again and again included, and the size of what it unpacks is measured ([`weigh`]); what is over the
//! limits is refused with a plain message. The reader itself is called behind a guard, so a fault in it fails the
//! sheet and nothing else.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]
#![warn(clippy::indexing_slicing)]

mod contract;
pub mod plan;

pub use contract::*;

#[cfg(feature = "read")]
mod about;
#[cfg(feature = "read")]
mod catalog;
#[cfg(feature = "read")]
mod convert;
#[cfg(feature = "read")]
mod error;
#[cfg(feature = "read")]
mod ink;
#[cfg(feature = "read")]
mod open;
#[cfg(feature = "read")]
mod pixels;
mod scale;
#[cfg(feature = "read")]
mod text;
#[cfg(feature = "read")]
mod weigh;

#[cfg(feature = "read")]
pub use error::{PdfError, Result};
#[cfg(feature = "read")]
pub use open::{Document, Pixels, limits};
pub use scale::given as scale_given;
