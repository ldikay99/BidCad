//! What the BidCad server and the page say to each other (ADR-0009 §8.1).
//!
//! This crate depends on no other crate of ours, so the server never gets the engine through it (R-90).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]

pub mod api;
pub mod socket;
