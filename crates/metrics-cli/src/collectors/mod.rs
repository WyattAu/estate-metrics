//! Metric collectors. One module per family; each is a pure function of
//! (repo state, recorded upstream, clock) so tests replay fixtures.

pub mod all;
pub mod cargo;
pub mod ci;
pub mod code;
pub mod graph;
pub mod security;
pub mod timeparse;
