//! Core Aglaia painting engine: brush physics, sparse tile documents,
//! undoable editing sessions, tile compositing, configuration, and project I/O.
//!
//! Kept strictly free of Xilem widget views and `App` state so engine math
//! stays optimized (`opt-level = 2`) in dev builds while UI iterations compile
//! cleanly at `opt-level = 0`.

pub mod brush;
pub mod config;
pub mod document;
pub mod editor;
pub mod render;
pub mod workspace;
