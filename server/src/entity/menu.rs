use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "sys_menus")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// 0 for a top-level entry.
    #[sea_orm(indexed)]
    pub parent_id: i64,
    pub title: String,
    /// Absolute front-end route, e.g. `/system/users`.
    pub path: String,
    /// Page module under `web/src/pages`, e.g. `system/users`; `None` for a directory.
    pub component: Option<String>,
    /// lucide-react icon name, e.g. `Users`.
    pub icon: Option<String>,
    pub sort: i32,
    /// Routable but not shown in the sidebar.
    pub hidden: bool,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
