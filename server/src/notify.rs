//! In-app notifications: a message lands in each recipient's notification centre and, when they
//! have the admin open, on their screen at once (`GET /api/notifications/stream`).
//!
//! ```ignore
//! notify::send(&state, &[user_id], Message::new("Stock is low").level(Level::Warning).link("/plugins/stock")).await?;
//! ```

use chrono::Utc;
use sea_orm::{EntityTrait, Set};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use utoipa::ToSchema;

use crate::{entity::notification, kv::Event, state::AppState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Message {
    level: Level,
    title: String,
    body: Option<String>,
    link: Option<String>,
    subject: Option<String>,
    sender: Option<String>,
}

impl Message {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), ..Default::default() }
    }

    pub fn level(mut self, level: Level) -> Self {
        self.level = level;
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// A page of the admin to open, e.g. `/system/jobs`.
    pub fn link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    /// What it is about, e.g. `export:12`.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    pub fn sender(mut self, sender: impl Into<String>) -> Self {
        self.sender = Some(sender.into());
        self
    }
}

/// Above this many recipients, every open stream is told to look instead of each by name.
const BY_NAME: usize = 50;

/// Tells open streams whose notifications changed: one user's, or possibly anyone's (`None`).
pub struct Hub(broadcast::Sender<Option<i64>>);

impl Default for Hub {
    fn default() -> Self {
        Self(broadcast::channel(256).0)
    }
}

impl Hub {
    pub fn subscribe(&self) -> broadcast::Receiver<Option<i64>> {
        self.0.subscribe()
    }

    /// On this instance only; [`changed`] reaches the others too.
    pub fn tell(&self, user: Option<i64>) {
        // No one listening is fine.
        let _ = self.0.send(user);
    }
}

/// Announces that these users' notifications changed, on every instance.
pub fn changed(state: &AppState, users: &[i64]) {
    let who: Vec<Option<i64>> =
        if users.len() > BY_NAME { vec![None] } else { users.iter().copied().map(Some).collect() };
    for user in who {
        state.hub.tell(user);
        state.kv.publish(Event::Notify(user));
    }
}

/// Sends `message` to each of `users`.
pub async fn send(state: &AppState, users: &[i64], message: Message) -> Result<(), sea_orm::DbErr> {
    let now = Utc::now();
    for some in users.chunks(500) {
        let rows = some.iter().map(|&user_id| notification::ActiveModel {
            user_id: Set(user_id),
            level: Set(message.level.name().into()),
            title: Set(message.title.clone()),
            body: Set(message.body.clone()),
            link: Set(message.link.clone()),
            subject: Set(message.subject.clone()),
            sender: Set(message.sender.clone()),
            read_at: Set(None),
            created_at: Set(now.into()),
            ..Default::default()
        });
        notification::Entity::insert_many(rows).exec(&state.db).await?;
    }
    changed(state, users);
    Ok(())
}
