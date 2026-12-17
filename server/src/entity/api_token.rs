use sea_orm::entity::prelude::*;

/// A long-lived token for scripts and other systems. It acts as its user, with that user's roles
/// at the time of each request. Only a hash of the token is stored.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_api_tokens")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(indexed)]
    pub user_id: i64,
    pub name: String,
    /// SHA-256 of the token, hex.
    #[sea_orm(unique)]
    pub token_hash: String,
    /// The token's first characters, to recognise it in the list.
    pub prefix: String,
    /// Never expires when unset.
    pub expires_at: Option<DateTimeWithTimeZone>,
    pub last_used_at: Option<DateTimeWithTimeZone>,
    /// JSON array of `sys_apis` ids the token may call; `None` for everything its user may.
    #[sea_orm(column_type = "Text", nullable)]
    pub scopes: Option<String>,
    /// Requests per minute; `None` for no limit.
    pub rate_limit: Option<i32>,
    pub created_by: i64,
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
