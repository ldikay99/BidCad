//! What the BidCad server does, without HTTP (ADR-0009 §8).
//!
//! It stores, orders and passes on bytes and never reads a drawing: nothing here depends on the engine (R-90).
//! The hard promises (one place, one pen, both walls, nothing twice) are kept by the database, see `migrations/`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]

pub mod accounts;
pub mod blobs;
pub mod clock;
pub mod companies;
pub mod connect;
pub mod db;
pub mod drawings;
pub mod history;
pub mod ids;
pub mod mail;
pub mod memberships;
pub mod once;
pub mod permissions;
pub mod places;
pub mod problem;
pub mod schema;
pub mod tenant;
#[cfg(feature = "testing")]
pub mod testing;
pub mod values;
