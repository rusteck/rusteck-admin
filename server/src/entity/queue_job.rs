use sea_orm::entity::prelude::*;

/// A background task waiting, running or finished; see [`crate::queue`].
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_queue_jobs")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Key of the [`crate::queue::Task`] that runs it.
    #[sea_orm(indexed)]
    pub task: String,
    /// JSON handed to the task; emptied once finished when `sensitive`.
    #[sea_orm(column_type = "Text")]
    pub payload: String,
    /// The payload holds a secret: never shown, and gone once the job ends.
    pub sensitive: bool,
    /// `pending`, `running`, `done` or `failed`.
    #[sea_orm(indexed)]
    pub status: String,
    /// Times it was started. Only grows, so it also tells one run from a later one.
    pub attempts: i32,
    pub max_attempts: i32,
    /// Higher runs first when several jobs are due.
    #[sea_orm(default_value = 0)]
    pub priority: i32,
    /// Not before this time (a delay, or the wait before a retry).
    #[sea_orm(indexed)]
    pub run_at: DateTimeWithTimeZone,
    /// A running job whose worker stopped renewing this is taken over.
    pub lease_until: Option<DateTimeWithTimeZone>,
    /// The task's summary, or the last error.
    #[sea_orm(column_type = "Text", nullable)]
    pub message: Option<String>,
    /// Who caused it, if a user did.
    pub user_id: Option<i64>,
    pub created_at: DateTimeWithTimeZone,
    pub started_at: Option<DateTimeWithTimeZone>,
    #[sea_orm(indexed)]
    pub finished_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
