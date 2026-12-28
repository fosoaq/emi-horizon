//! Pure, game-independent core for EMI for Horizon.
//!
//! Zero external crate dependencies so it compiles fast in both unit tests and Horizon native/wasm builds.

pub mod bom;
pub mod chess;
pub mod config;
pub mod config_screen;
pub mod creative_panel;
pub mod data;
pub mod favorites;
pub mod history;
pub mod layout;
pub mod loot;
pub mod micro_text;
pub mod model;
pub mod net;
pub mod recipes;
pub mod screenshot;
pub mod search;
pub mod sidebar;
pub mod transfer;
