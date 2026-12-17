use sea_orm::entity::prelude::*;

/// An announcement shown at the top of the dashboard while published.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "plugin_notices")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub title: String,
    #[sea_orm(column_type = "Text")]
    pub content: String,
    /// `info`, `success`, `warning` or `danger`.
    pub level: String,
    pub published: bool,
    /// Unpublished by the `notice_expire` job after this time.
    pub expires_at: Option<DateTimeWithTimeZone>,
    pub created_by: Option<i64>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
