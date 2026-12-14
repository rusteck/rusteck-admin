//! Database entities. Each table is the single source of truth for its schema:
//! the initial migration builds tables straight from these definitions.

pub mod api;
pub mod menu;
pub mod operation_log;
pub mod role;
pub mod role_api;
pub mod role_menu;
pub mod user;
pub mod user_role;
