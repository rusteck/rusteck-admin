use sea_orm::entity::prelude::*;

/// A request the server failed: an internal error (500) or a panic.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_error_logs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// `error` or `panic`.
    pub level: String,
    /// What went wrong, as the server sees it (never shown to the caller).
    #[sea_orm(column_type = "Text")]
    pub message: String,
    pub method: String,
    pub path: String,
    pub user_id: Option<i64>,
    pub resolved: bool,
    /// What was done about it.
    #[sea_orm(column_type = "Text", nullable)]
    pub note: Option<String>,
    pub resolved_at: Option<DateTimeWithTimeZone>,
    #[sea_orm(indexed)]
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
