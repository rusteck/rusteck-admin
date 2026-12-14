use sea_orm::entity::prelude::*;

/// A scheduled task: a registered handler run on a cron schedule.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_jobs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
    /// Key of a handler in the job registry, e.g. `clean_operation_logs`.
    pub handler: String,
    /// Cron expression in server-local time; 5 fields, or 6 with seconds first.
    pub cron: String,
    /// JSON object passed to the handler.
    #[sea_orm(column_type = "Text")]
    pub args: String,
    pub enabled: bool,
    pub description: Option<String>,
    /// When the scheduler runs it next; `None` while disabled.
    #[sea_orm(indexed)]
    pub next_run_at: Option<DateTimeWithTimeZone>,
    pub last_run_at: Option<DateTimeWithTimeZone>,
    pub last_success: Option<bool>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
