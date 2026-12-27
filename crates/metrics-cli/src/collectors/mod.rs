//! Metric collectors. One module per family; each is a pure function of
//! (repo state, recorded upstream, clock) so tests replay fixtures.

pub mod all;
pub mod bench;
pub mod cargo;
pub mod ci;
pub mod code;
pub mod competitors;
pub mod docs;
pub mod git;
pub mod graph;
pub mod platform;
pub mod progress;
pub mod secrets;
pub mod security;
pub mod size;
pub mod timeparse;
