use sea_orm::entity::prelude::*;

/// A spreadsheet being made, or ready to download, for one user; see [`crate::api::exports`].
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_exports")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(indexed)]
    pub user_id: i64,
    /// The export route, with its query: `/api/users/export?status=1`.
    #[sea_orm(column_type = "Text")]
    pub uri: String,
    /// `pending`, `done` or `failed`.
    pub status: String,
    pub filename: Option<String>,
    pub size: i64,
    #[sea_orm(column_type = "Text", nullable)]
    pub error: Option<String>,
    /// Where the file is kept (private storage).
    pub storage_id: String,
    #[sea_orm(indexed)]
    pub created_at: DateTimeWithTimeZone,
    pub finished_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
