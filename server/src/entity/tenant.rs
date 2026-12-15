use sea_orm::entity::prelude::*;

/// A tenant: an organization sharing this installation, whose users, roles, forms, files and
/// generated records are kept apart from every other tenant's. Tenant 0 is the platform itself.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_tenants")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique)]
    pub code: String,
    pub name: String,
    pub enabled: bool,
    /// Its users can't sign in after this.
    pub expires_at: Option<DateTimeWithTimeZone>,
    /// Most users it may have; `None` for no limit.
    pub max_users: Option<i32>,
    pub remark: Option<String>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
