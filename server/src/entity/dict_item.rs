use sea_orm::entity::prelude::*;

/// One option of a dictionary.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_dict_items")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(indexed)]
    pub dict_id: i64,
    pub label: String,
    /// Stored in business tables; unique within the dictionary.
    pub value: String,
    /// Tag tone in the UI: `default`, `blue`, `green`, `amber`, `red`, `violet`.
    pub color: Option<String>,
    pub sort: i32,
    pub enabled: bool,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
