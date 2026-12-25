//! The HTTP routes, one file per area. Each is registered through the OpenAPI router only (ADR-0009 §4.3).

pub mod ai;
pub mod assets;
pub mod auth;
pub mod company;
pub mod drawings;
pub mod health;
pub mod payments;
pub mod place;
