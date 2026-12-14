//! Database entities. Each table is the single source of truth for its schema:
//! migrations build tables straight from these definitions (`migration.rs`).

pub mod api;
pub mod dict;
pub mod dict_item;
pub mod file;
pub mod job;
pub mod job_log;
pub mod jwt_blacklist;
pub mod login_log;
pub mod menu;
pub mod operation_log;
pub mod param;
pub mod role;
pub mod role_api;
pub mod role_data_role;
pub mod role_menu;
pub mod seed_history;
pub mod user;
pub mod user_role;
