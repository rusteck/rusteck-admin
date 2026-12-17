//! Form designer: schema in the admin, answers at `/f/<key>`.

mod api;
mod dto;
mod service;

pub use api::{routes, session_routes};
pub use dto::*;
pub use service::validate;
