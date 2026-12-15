use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_roles")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
    /// Stable identifier. The role whose code is `admin` bypasses API checks.
    #[sea_orm(unique)]
    pub code: String,
    pub description: Option<String>,
    /// Whose records the role sees in lists: `all`, `roles` (users holding the roles in
    /// `sys_role_data_roles`, plus oneself) or `self`.
    #[sea_orm(default_value = "all")]
    pub data_scope: String,
    /// Page opened after sign-in while this role is active.
    #[sea_orm(default_value = "/dashboard")]
    pub home_path: String,
    /// Owning tenant; 0 is the platform.
    #[sea_orm(default_value = 0, indexed)]
    pub tenant_id: i64,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
