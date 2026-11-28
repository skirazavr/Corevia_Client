//! GUI logging facade re-exporting structured logging helpers from `corevia_core::logging`.
//!
//! Provides `init`, `flush`, level helpers (`info`, `warn`, `error`, `debug`, `trace`), and
//! log macros across the `corevia-gui` crate.

pub use corevia_core::logging::*;
