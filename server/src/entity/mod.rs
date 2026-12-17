//! Database entities. Each table is the single source of truth for its schema:
//! migrations build tables straight from these definitions (`migration.rs`).

pub mod api;
pub mod api_token;
pub mod department;
pub mod dict;
pub mod dict_item;
pub mod error_log;
pub mod export;
pub mod export_template;
pub mod file;
pub mod file_category;
pub mod form;
pub mod form_submission;
pub mod job;
pub mod job_log;
pub mod jwt_blacklist;
pub mod login_log;
pub mod menu;
pub mod notification;
pub mod operation_log;
pub mod param;
pub mod position;
pub mod queue_job;
pub mod role;
pub mod role_api;
pub mod role_data_role;
pub mod role_menu;
pub mod seed_history;
pub mod tenant;
pub mod user;
pub mod user_role;
