//! End-to-end checks of the whole API, one module per area, against an in-memory SQLite database
//! seeded exactly as a fresh install (or a real server, see [`common::test_db`]).
//!
//! One binary on purpose: every file directly under `tests/` would link the server again.

mod ai;
mod auth;
mod bundle;
mod chunked;
mod common;
mod demo;
mod export_templates;
mod files;
mod forms;
mod health;
mod jobs;
mod logs;
mod permissions;
mod plugins;
mod positions;
mod privileges;
mod queue;
mod recover;
mod switch_role;
mod sysconfig;
mod system;
mod tenants;
mod users;
mod web;
