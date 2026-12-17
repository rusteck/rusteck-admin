//! Tasks that ship with the server.

use std::time::Duration;

use serde_json::Value;

use super::{Permanent, Task, TaskResult};
use crate::{api::exports, state::AppState};

pub fn tasks() -> Vec<Task> {
    vec![
        Task {
            key: "send_mail",
            description: "Send one mail: {to, subject, body}.",
            max_attempts: 4,
            timeout: Duration::from_secs(60),
            run: |state: AppState, _, mail: Value| -> TaskResult {
                Box::pin(async move {
                    let field = |k: &str| mail[k].as_str().unwrap_or_default().to_owned();
                    let Some(mailer) = state.mailer.clone() else {
                        return Err(Permanent("mail is not set up (SMTP_HOST)".into()).into());
                    };
                    let to = field("to");
                    mailer.send(&to, &field("subject"), field("body")).await?;
                    Ok(format!("sent to {to}"))
                })
            },
            on_failed: None,
        },
        Task {
            key: "export",
            description: "Make a spreadsheet a user asked for: {id}.",
            max_attempts: 2,
            timeout: Duration::from_secs(600),
            run: |state, _, args| Box::pin(exports::make(state, args)),
            on_failed: Some(|state, args, error| Box::pin(exports::failed(state, args, error))),
        },
    ]
}
