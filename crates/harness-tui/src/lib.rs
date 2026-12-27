//! The review cockpit (docs/TUI-DESIGN.md): a read-mostly view of a target's
//! migration ledger that spawns the `harness` CLI for every write.
//!
//! Without the `tui` feature the crate is what any client of the CLI needs
//! and nothing terminal-bound — the READ MODEL ([`model`], [`pairs`],
//! [`display`]), the `ruharness-events` reader ([`events`]), the read
//! preflight ([`preflight`]), the untrusted-value fence ([`fence`]) and the
//! child process a client spawns ([`spawn`]) — so other clients (harness-mcp)
//! reuse it with `default-features = false`. The `tui` feature adds the
//! terminal front end (`highlight`, `view`, `app`) and the `harness-tui`
//! binary.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod display;
pub mod events;
pub mod featmap;
pub mod fence;
pub mod files;
pub mod inputs;
pub mod load;
pub mod model;
pub mod own_tests;
pub mod pairs;
pub mod parts;
pub mod perfread;
pub mod preflight;
pub mod rust_program;
pub mod spawn;
pub mod speed;

#[cfg(feature = "tui")]
pub mod adoption;
#[cfg(feature = "tui")]
pub mod app;
#[cfg(feature = "tui")]
pub mod background;
#[cfg(feature = "tui")]
pub mod both_programs;
#[cfg(feature = "tui")]
pub mod chat;
#[cfg(feature = "tui")]
pub mod chooser;
#[cfg(feature = "tui")]
pub mod dialog;
#[cfg(feature = "tui")]
pub mod explain;
#[cfg(feature = "tui")]
pub mod frames;
#[cfg(feature = "tui")]
pub mod handedit;
#[cfg(feature = "tui")]
pub mod highlight;
#[cfg(feature = "tui")]
pub mod journey;
#[cfg(feature = "tui")]
pub mod menu;
#[cfg(feature = "tui")]
pub mod narrate;
#[cfg(feature = "tui")]
pub mod next;
#[cfg(feature = "tui")]
pub mod project;
#[cfg(feature = "tui")]
pub mod runlog;
#[cfg(feature = "tui")]
pub mod start;
#[cfg(feature = "tui")]
pub mod termguard;
#[cfg(feature = "tui")]
pub mod theme;
#[cfg(feature = "tui")]
pub mod tree;
#[cfg(feature = "tui")]
pub mod view;

#[cfg(all(test, feature = "tui"))]
mod testutil;
