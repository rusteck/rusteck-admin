use sea_orm::entity::prelude::*;

/// A folder of the media library. Categories nest; a file is in at most one.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_file_categories")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// `None` at the top level.
    #[sea_orm(indexed)]
    pub parent_id: Option<i64>,
    pub name: String,
    pub sort: i32,
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
