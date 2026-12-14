use sea_orm::entity::prelude::*;

/// One run of a job.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_job_logs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    #[sea_orm(indexed)]
    pub job_id: i64,
    /// `schedule` or `manual`.
    pub trigger: String,
    pub success: bool,
    /// The handler's summary, or the error.
    #[sea_orm(column_type = "Text")]
    pub message: String,
    pub duration_ms: i64,
    #[sea_orm(indexed)]
    pub started_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
