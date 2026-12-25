//! The promises of the database, tried against a real PostgreSQL as the two roles of the server (ADR-0009 §4.3, §9.5).
//!
//! Each check is a function that says what is wrong. The tests run it as things are, and `defences.rs` takes each
//! defence out once and expects the same check to fail: a check that cannot fail proves nothing.
//!
//! Run: `bash scripts/test-db.sh run bash scripts/test-scope.sh rust bidcad-server-core`

mod catalogue;
mod deadlocks;
mod defences;
mod money;
mod pens;
mod people;
mod sessions;
mod walls;
mod world;
