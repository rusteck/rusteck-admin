use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_users")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(unique)]
    pub username: String,
    /// Argon2 PHC string; never serialized to clients.
    pub password: String,
    pub nickname: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub enabled: bool,
    /// Bumped to end every session of this user (password change, single login).
    #[sea_orm(default_value = 0)]
    pub token_version: i32,
    /// The role a user with several roles is acting as; `None` acts with all of them.
    pub active_role_id: Option<i64>,
    #[sea_orm(indexed)]
    pub dept_id: Option<i64>,
    #[sea_orm(indexed)]
    pub position_id: Option<i64>,
    /// Owning tenant; 0 is the platform.
    #[sea_orm(default_value = 0, indexed)]
    pub tenant_id: i64,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
