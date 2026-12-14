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
    /// Set on a button: an action inside its parent page, e.g. `system:user:create`.
    /// Buttons have no route; the front end hides the action unless the user holds the code.
    pub permission: Option<String>,
    /// Keep the page mounted while its tab is open, so switching tabs keeps its state.
    #[sea_orm(default_value = false)]
    pub keep_alive: bool,
    /// External address (`https://…`) or same-origin path (`/…`) this entry opens.
    pub link: Option<String>,
    /// With `link`: show it inside the app in a frame instead of a new browser tab.
    #[sea_orm(default_value = false)]
    pub embed: bool,
    /// Query string added when the page is opened, e.g. `status=1&type=a`.
    pub query: Option<String>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
