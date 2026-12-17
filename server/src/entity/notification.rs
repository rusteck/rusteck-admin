use sea_orm::entity::prelude::*;

/// A message in one user's notification centre; see [`crate::notify`].
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_notifications")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(indexed)]
    pub user_id: i64,
    /// `info`, `success`, `warning` or `error`.
    pub level: String,
    pub title: String,
    #[sea_orm(column_type = "Text", nullable)]
    pub body: Option<String>,
    /// Page of the admin it opens, e.g. `/system/jobs`.
    pub link: Option<String>,
    /// What it is about, e.g. `export:12`, so it can be found again.
    #[sea_orm(indexed)]
    pub subject: Option<String>,
    /// Who sent it; empty for the system.
    pub sender: Option<String>,
    pub read_at: Option<DateTimeWithTimeZone>,
    #[sea_orm(indexed)]
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
