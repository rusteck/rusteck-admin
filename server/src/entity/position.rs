use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_positions")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Owning tenant; 0 is the platform.
    #[sea_orm(default_value = 0, indexed)]
    pub tenant_id: i64,
    pub name: String,
    /// Unique within its tenant (index [`crate::migration::POSITION_CODE_INDEX`]).
    pub code: String,
    pub sort: i32,
    pub enabled: bool,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
