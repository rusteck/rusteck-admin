use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_apis")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Route template exactly as axum matches it, e.g. `/api/users/{id}`.
    #[sea_orm(unique_key = "path_method")]
    pub path: String,
    #[sea_orm(unique_key = "path_method")]
    pub method: String,
    pub api_group: String,
    pub description: String,
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
