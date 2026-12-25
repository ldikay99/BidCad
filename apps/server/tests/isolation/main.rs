//! Nobody reaches what belongs to another (R-64, ADR-0009 §4.3): one file per area, one row per operation, message
//! and tool. P15.2b fills this frame; each area fills its own file.

mod accounts;
mod ai;
mod assets;
mod company;
mod drawings;
mod membership;
mod place;
