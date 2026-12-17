# Tutorial: add a business module

We build "equipment loans" from table to production: generate the CRUD, then add what a generator
can't write for you: a business action, a background task, a notification, a scheduled job and a
test. All the code here has been compiled and its test run.

[简体中文](business-module.zh-CN.md)

## 1. Generate the base

Start the server so the generator may write to the project:

```bash
cd server && CODEGEN_ROOT=.. cargo run
```

Open *Developer Tools → Code Generator*, name it `loan`, title it "Equipment loans", and add:

| Field | Title | Kind | Options |
|---|---|---|---|
| `item` | Item | string | required, searchable |
| `borrower_id` | Borrower ID | big_int | required, filter |
| `due_on` | Due | date | required, filter |
| `returned` | Returned | bool | filter |

Write it to the project. You get three files, registered in `server/src/plugins/mod.rs`:

- `server/src/plugins/loan/entity.rs`: the table; it is also created from this
- `server/src/plugins/loan/mod.rs`: routes, menu and buttons
- `web/src/pages/plugins/loan/index.tsx`: the list page

**Don't restart yet.** Menus and buttons are added only the first time a plugin starts, so do step 2
first and the new button goes in with them. (Already started it? Add the button under *Menus*.)

## 2. Add a business action

Returning an item isn't an ordinary edit: it has its own rule and deserves its own permission. All of
this goes in `server/src/plugins/loan/mod.rs`.

Above `pub use self::entity…`, the imports the rest needs:

```rust
use crate::{
    jobs::{Handler, JobResult},
    notify::{self, Level, Message},
    queue::{Push, Task, TaskResult},
};
use serde_json::{Value, json};
use std::time::Duration;
```

One more button in `PAGES`; the page shows it by this code:

```rust
("Return", "plugin:loan:return"),
```

The route, at the end of the file:

```rust
/// Mark an item returned
#[utoipa::path(post, path = "/plugins/loan/items/{id}/return", tag = "plugin: loan", security(("bearer" = [])))]
async fn give_back(State(state): State<AppState>, current: CurrentUser, Path(id): Path<i64>) -> ApiResult<()> {
    let found = Entity::find_by_id(id).one(&state.db).await?.ok_or_else(|| AppError::not_found("record"))?;
    crate::tenant::ensure_own(&current, found.tenant_id, "record")?;
    if found.returned {
        return Err(AppError::bad_request("already returned"));
    }
    let mut am = found.into_active_model();
    am.returned = Set(true);
    am.updated_at = Set(Utc::now().into());
    am.update(&state.db).await?;
    ok_empty()
}
```

And register it in `routes()`:

```rust
.routes(routes!(give_back))
```

Worth knowing:

- Routes in `routes()` are checked per role by method and path; those in `session_routes()` are open to any signed-in user.
- `ensure_own` makes another tenant's record look absent. Call it wherever a record is read by id.
- The first `///` line names the route in the role editor and in Swagger.

## 3. Background task and notification

A reminder shouldn't keep a request waiting, nor be lost to a database hiccup, so it goes in the
queue. In `impl Plugin`:

```rust
    fn tasks(&self) -> Vec<Task> {
        vec![Task {
            key: "loan_remind",
            description: "Tell a borrower that an item is overdue: {id}.",
            max_attempts: 3,
            timeout: Duration::from_secs(30),
            run: |state, _, args| -> TaskResult { Box::pin(remind(state, args)) },
            on_failed: None,
        }]
    }

    fn jobs(&self) -> Vec<Handler> {
        vec![Handler {
            key: "loan_overdue",
            description: "Remind everyone with an overdue item.",
            args_example: "{}",
            run: |state, _| -> JobResult { Box::pin(remind_all(state)) },
        }]
    }
```

At the end of the file:

```rust
/// One reminder. Runs in the queue: an error is retried.
async fn remind(state: AppState, args: Value) -> anyhow::Result<String> {
    let id = args["id"].as_i64().unwrap_or_default();
    // Read again: it may have been returned, or deleted, since the task was queued.
    let Some(loan) = Entity::find_by_id(id).one(&state.db).await?.filter(|l| !l.returned) else {
        return Ok("nothing to remind".into());
    };
    let message = Message::new(format!("{}: please return it", loan.item))
        .level(Level::Warning)
        .body(format!("It was due on {}.", loan.due_on));
    notify::send(&state, &[loan.borrower_id], message).await?;
    Ok(format!("reminded user {}", loan.borrower_id))
}

/// Queues a reminder for each overdue loan.
async fn remind_all(state: AppState) -> anyhow::Result<String> {
    let overdue = Entity::find()
        .filter(Column::Returned.eq(false))
        .filter(Column::DueOn.lt(Utc::now().date_naive()))
        .all(&state.db)
        .await?;
    for loan in &overdue {
        Push::new("loan_remind", &json!({"id": loan.id})).dispatch(&state).await?;
    }
    Ok(format!("{} reminders queued", overdue.len()))
}
```

When writing tasks, remember:

- **A task may run more than once**: errors are retried, and when its server dies another takes over. Read the data again first, and make repeating it harmless.
- For an error that trying again won't fix, return `queue::Permanent`: the task fails at once.
- If the task must exist exactly when your data does, add it in the same transaction with `Push::…insert(&state, &txn)`, then call `state.queue.wake()` after the commit.
- Payload holds a password or code? Add `.sensitive()`: the queue page hides it, and it is erased when the task ends.
- `borrower_id` must be a real user's id. The notification appears under the bell, at once if they are online.

Tasks that fail for good stay under *Operations → Task Queue*, with the reason and a retry button.

## 4. The button

In `web/src/pages/plugins/loan/index.tsx`, above `columns`:

```tsx
  const giveBack = useMutation({
    mutationFn: (id: number) => api.post(`${API}/${id}/return`),
    onSuccess: () => {
      toast.success(t.common.updated)
      queryClient.invalidateQueries({ queryKey: ['loan'] })
    },
    onError: (e) => toast.error(errorMessage(e)),
  })
```

In the actions column, before the edit button (import `Undo2` from `lucide-react`):

```tsx
          {can('plugin:loan:return') && !r.returned && (
            <Button variant="ghost" size="icon-sm" aria-label="Return" title="Return" disabled={giveBack.isPending} onClick={() => giveBack.mutate(r.id)}><Undo2 /></Button>
          )}
```

The export button already works in the background: `exportInBackground('/plugins/loan/export', params)`
takes any route ending in `/export`. A quick one downloads at once; a slow one sends a notification.

## 5. Test it

Create `server/tests/api/loan.rs`, and add `mod loan;` to `server/tests/api/main.rs`:

```rust
//! The loan module.

use std::time::Duration;

use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn overdue_loans_are_reminded_until_returned() {
    let app = app().await;
    let admin = login(&app, "admin").await;
    let demo = login(&app, "demo").await;
    let (_, me) = call(&app, Method::GET, "/api/auth/me", Some(&demo), None).await;

    let loan = json!({"item": "ThinkPad", "borrower_id": me["data"]["id"], "due_on": "2020-01-01", "returned": false});
    let (status, created) = call(&app, Method::POST, "/api/plugins/loan/items", Some(&admin), Some(loan)).await;
    assert_eq!(status, StatusCode::OK, "{created}");

    let job =
        json!({"name": "Overdue", "handler": "loan_overdue", "cron": "0 9 * * *", "args": "{}", "enabled": false});
    let (_, job) = call(&app, Method::POST, "/api/jobs", Some(&admin), Some(job)).await;
    call(&app, Method::POST, &format!("/api/jobs/{}/run", job["data"]), Some(&admin), None).await;
    // The job queues a task, and the task sends the notification: wait for it.
    let mut unread = json!(null);
    for _ in 0..50 {
        unread = call(&app, Method::GET, "/api/notifications?unread=true", Some(&demo), None).await.1;
        if unread["data"]["total"] == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(unread["data"]["list"][0]["title"], "ThinkPad: please return it", "{unread}");

    // Without the permission it is refused; done twice it is an error.
    let uri = format!("/api/plugins/loan/items/{}/return", created["data"]);
    assert_eq!(call(&app, Method::POST, &uri, Some(&demo), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, Method::POST, &uri, Some(&admin), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, Method::POST, &uri, Some(&admin), None).await.0, StatusCode::BAD_REQUEST);
}
```

```bash
cd server && cargo test --test api loan
```

Each test has its own in-memory database, seeded like a fresh install.

## 6. Start it and grant access

Restart the server. The table, menu, buttons and routes register themselves. Then:

1. *Access Control → Roles*: give a role the menu, the buttons it needs, and the routes under `plugin: loan`. Buttons only show or hide; the route permission is the real limit.
2. *Operations → Jobs*: add a job with the handler `loan_overdue` and the cron `0 9 * * *` (daily at 9:00, server time).

Before committing:

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm lint && pnpm test && pnpm build
```

## Going further

- Changing the table later: edit `entity.rs`, and upgrade existing tables in `migrate()` (see `plugins::add_tenant_column`). It runs at every start, so it must be repeatable.
- Dashboard widgets, routes for every signed-in user, initial data: see the example plugin in `server/src/plugins/notice/`.
- Using it in another project: pack it as a zip on the *Plugins* page and import it there.
