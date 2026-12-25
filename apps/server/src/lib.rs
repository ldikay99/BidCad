//! The BidCad server: HTTP routes, the socket of a tab, `/mcp`, configuration and jobs, in one process (ADR-0009 §8).
//!
//! It does nothing in 2D or 3D: no engine, no conversion, no picture, no other program (R-90, ADR-0009 §8.5).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]

pub mod config;
pub mod mcp;
pub mod middleware;
pub mod oauth;
pub mod openapi;
pub mod routes;
pub mod ws;
