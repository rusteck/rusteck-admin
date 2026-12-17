# 教程：新增一个业务模块

以“设备借用”为例，从建表到上线走完一遍：生成增删改查，再加上生成器不会替你写的部分：一个业务动作、
一个后台任务、一条站内通知、一个定时任务和一个测试。文中代码都实际编译并跑过测试。

[English](business-module.md)

## 1. 生成基础代码

以开发模式启动后端，让生成器可以写入项目：

```bash
cd server && CODEGEN_ROOT=.. cargo run
```

打开 *编程辅助 → 代码生成器*，名称填 `loan`，标题填“设备借用”，字段如下：

| 字段 | 标题 | 类型 | 选项 |
|---|---|---|---|
| `item` | 设备 | string | 必填、可搜索 |
| `borrower_id` | 借用人 ID | big_int | 必填、筛选 |
| `due_on` | 应还日期 | date | 必填、筛选 |
| `returned` | 已归还 | bool | 筛选 |

点「生成到项目」，得到三个文件，并自动登记到 `server/src/plugins/mod.rs`：

- `server/src/plugins/loan/entity.rs`：表结构，建表也以它为准
- `server/src/plugins/loan/mod.rs`：接口、菜单和按钮
- `web/src/pages/plugins/loan/index.tsx`：列表页

**先别重启**。菜单和按钮只在插件第一次启动时写入，写完第 2 步再启动，新按钮才会一起进库
（已经启动过的话，到 *菜单管理* 里手动添加按钮即可）。

## 2. 加一个业务动作

“归还”不是普通编辑：它有自己的规则，也该有自己的权限。以下都改 `server/src/plugins/loan/mod.rs`。

在 `pub use self::entity…` 上方加入后面要用的引用：

```rust
use crate::{
    jobs::{Handler, JobResult},
    notify::{self, Level, Message},
    queue::{Push, Task, TaskResult},
};
use serde_json::{Value, json};
use std::time::Duration;
```

在 `PAGES` 的按钮列表里加一项。前端用这个标识决定是否显示按钮：

```rust
("Return", "plugin:loan:return"),
```

在文件末尾加接口：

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

在 `routes()` 里登记：

```rust
.routes(routes!(give_back))
```

三点说明：

- 放进 `routes()` 的接口按“方法 + 路由”校验权限；放进 `session_routes()` 则登录即可访问。
- `ensure_own` 让其他租户的记录表现为不存在。凡是按 ID 读取记录的接口都要调用它。
- `///` 的第一行会成为角色授权界面和 Swagger 里的接口名称。

## 3. 后台任务与通知

逾期提醒不该让请求等待，也不该因为一次数据库抖动就丢掉，所以放进队列。在 `impl Plugin` 里加：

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

在文件末尾加实现：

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

写任务时要记住：

- **任务可能执行不止一次**：报错会重试，执行它的服务器宕机后会被其他实例接手。执行前重新读取数据，并保证重复执行无害。
- 重试没有意义的错误，返回 `queue::Permanent`，任务会直接失败，不再重试。
- 任务必须和业务数据一起成功时，用 `Push::…insert(&state, &txn)` 写进同一个事务，提交后调用 `state.queue.wake()`。
- 参数里有密码、验证码等内容时加 `.sensitive()`：队列页面不显示，任务结束后清空。
- `borrower_id` 需要是真实用户的 ID，通知会出现在该用户右上角的铃铛里，在线时立即弹出。

失败的任务保留在 *运维监控 → 任务队列*，可查看原因并重试。

## 4. 前端按钮

改 `web/src/pages/plugins/loan/index.tsx`，在 `columns` 上方加：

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

在操作列的编辑按钮前加，并从 `lucide-react` 引入 `Undo2`：

```tsx
          {can('plugin:loan:return') && !r.returned && (
            <Button variant="ghost" size="icon-sm" aria-label="Return" title="Return" disabled={giveBack.isPending} onClick={() => giveBack.mutate(r.id)}><Undo2 /></Button>
          )}
```

导出按钮已经是后台导出：`exportInBackground('/plugins/loan/export', params)` 适用于任何以 `/export` 结尾的接口，
快的直接下载，慢的完成后发通知。

## 5. 写测试

新建 `server/tests/api/loan.rs`，并在 `server/tests/api/main.rs` 里加一行 `mod loan;`：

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

每个测试都有自己的内存数据库，内容和全新安装一样，互不影响。

## 6. 启动并授权

重启后端。数据表、菜单、按钮和接口会自动登记，然后：

1. *权限管理 → 角色管理*：给角色勾选“设备借用”菜单、需要的按钮，以及 `plugin: loan` 下的接口。按钮只控制显示，接口权限才是真正的限制。
2. *运维监控 → 定时任务*：新建任务，处理器选 `loan_overdue`，cron 填 `0 9 * * *`（每天 9 点，按服务器本地时间）。

提交前跑一遍检查：

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm lint && pnpm test && pnpm build
```

## 继续深入

- 以后改表结构：改 `entity.rs`，再在 `migrate()` 里补上升级已有表的语句（参考 `plugins::add_tenant_column`）。它每次启动都会执行，必须可重复运行。
- 往仪表盘等位置插入组件、提供登录即可访问的接口、写入初始数据：参考示例插件 `server/src/plugins/notice/`。
- 拿到别的项目用：在 *插件* 页面打包成 zip，再到另一个项目导入。
