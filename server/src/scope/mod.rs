//! Cross-cutting visibility: multi-tenancy and row-level data scope.
//!
//! Prefer [`query`] helpers in new code so list/get/update/delete paths do not sprinkle
//! `tenant` / `datascope` filters by hand. Existing modules may keep calling [`tenant`] and
//! [`datascope`] directly until they are migrated.

pub mod datascope;
pub mod query;
pub mod tenant;
