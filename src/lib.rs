//! Local-first genealogy application.
//!
//! Production code carries two compile-enforced promises: no `unsafe` (set in
//! `Cargo.toml`) and no panicking primitives. Tests are exempt from the latter
//! because a failing test should abort its case, not return a `Result`.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable
    )
)]
#![cfg_attr(not(feature = "egui-ui"), allow(dead_code))]

pub mod app;
pub mod backup;
pub mod bridge;
pub mod config;
pub mod connections;
pub mod connectors;
pub mod db;
pub mod dialogs;
pub mod error;
pub mod gedcom;
pub mod geocode;
#[cfg(feature = "egui-ui")]
pub mod gui;
pub mod i18n;
pub mod layout;
pub mod media_copy;
pub mod media_path;
pub mod model;
pub mod report;

pub use error::AppError;
