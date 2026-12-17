use sea_orm::entity::prelude::*;

/// A spreadsheet layout for one table: which columns, under which headers, filtered how.
/// Exports and imports run through it by `key`.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_export_templates")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Used in URLs: `/api/export-templates/{key}/export`.
    #[sea_orm(unique)]
    pub key: String,
    pub name: String,
    pub table_name: String,
    /// JSON: `[{"column", "header", "import"}]`, in sheet order.
    #[sea_orm(column_type = "Text")]
    pub columns: String,
    /// JSON: `[{"column", "op", "param"}]`; each applies when the request carries `param`.
    #[sea_orm(column_type = "Text")]
    pub conditions: String,
    /// Column to sort by, `-` first for descending.
    pub order_by: Option<String>,
    pub import_enabled: bool,
    /// JSON array of role ids that may use it; empty for every role granted the export APIs.
    // Not `Text`: MySQL can't give a TEXT column a default.
    #[sea_orm(column_type = "String(StringLen::N(2000))", default_value = "[]")]
    pub role_ids: String,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
