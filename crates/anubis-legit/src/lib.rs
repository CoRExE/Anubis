//! anubis-legit — detects storage devices that lie about their capacity
//! (spoofed USB keys / drives) with a non-destructive spot check.
//!
//! Originally the DiskLegit CLI; the CLI front-end now lives in `main.rs`
//! behind the `cli` feature, and this library is shared with the Anubis app.
//! Devices are listed by the `anubis-disk` crate.

pub mod checker;
pub mod io;
