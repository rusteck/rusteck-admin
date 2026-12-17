use sea_orm::entity::prelude::*;

/// One login attempt, successful or not.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_login_logs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Set when the username matched an account.
    pub user_id: Option<i64>,
    pub username: String,
    pub success: bool,
    /// Why it failed, or `ok`.
    pub message: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    #[sea_orm(indexed)]
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
