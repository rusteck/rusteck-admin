use sea_orm::entity::prelude::*;

/// An uploaded file in the media library.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_files")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Display name (the client's file name, renamable).
    pub name: String,
    /// Path under the upload directory, e.g. `2026/12/<uuid>.png`.
    #[sea_orm(unique)]
    pub path: String,
    pub ext: String,
    /// `image`, `document`, `video`, `audio` or `archive`.
    #[sea_orm(indexed)]
    pub kind: String,
    pub mime: String,
    pub size: i64,
    pub uploader_id: Option<i64>,
    /// Its media library category; `None` is uncategorised.
    #[sea_orm(indexed)]
    pub category_id: Option<i64>,
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
