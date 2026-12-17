# rusteck

[English](README.md) | 简体中文

面向开源的管理后台脚手架，思路参考 [gin-vue-admin](https://github.com/flipped-aurora/gin-vue-admin)：
后端 **Rust（Axum + SeaORM）**，前端 **React + shadcn/ui**。适合 fork、用插件扩展、单二进制部署。

[一分钟试用](#一分钟试用) · [参与贡献](CONTRIBUTING.zh-CN.md) · [Changelog](CHANGELOG.md) · [安全](SECURITY.md) · [5 分钟插件](docs/plugin-5min.zh-CN.md)

### 为什么选 rusteck

| | |
|---|---|
| **性能** | Tokio / Axum 异步栈，内存占用低，适合多租户密集部署 |
| **部署简单** | 一个 release 二进制同时提供 API、前端和 Swagger |
| **好扩展** | 编译期插件、代码生成（`dto` / `service` / `api`）、`modules/` 竖切 |
| **后台能力全** | RBAC、数据权限、租户、队列、定时任务、媒体库、Excel、通知…… |

### 一分钟试用

```bash
docker compose --profile demo up --build
```

打开 http://localhost:8080 → 完成初始化向导（令牌见 `docker compose logs admin`）。
也可：`docker build -t rusteck-admin . && docker run --rm -p 8080:8080 -v rusteck-data:/data rusteck-admin`。

健康检查：`GET /api/healthz` · 就绪：`GET /api/readyz` · 指标：`GET /api/metrics`。

---

## 功能

- **RBAC**：用户 ↔ 角色 ↔ 菜单 / API，全部可在界面中管理。
- **按路由的 API 权限**：每个受保护请求按「路由模板 + 方法」（如 `PUT /api/users/{id}`）校验调用者角色；
  `admin` 角色不受限制。
- **动态菜单与路由**：侧边栏和可访问页面由服务端下发，菜单的 `component` 对应 `web/src/pages/<component>.tsx`。
- **API 自动登记**：handler 用 `utoipa` 标注，启动时（或界面点 *Sync*）自动登记所有受保护路由，供分配权限；
  Swagger UI 在 `/swagger-ui`。
- **按钮权限**：页面内的操作（新增、编辑、删除……）是带权限标识的菜单项（如 `system:user:create`），
  和菜单一样分配给角色。前端用 `<Can code="…">` / `usePermission()` 隐藏无权操作，服务端仍由上面的 API 权限把关。
- **数据权限与角色切换**：角色可看全部数据、指定角色的用户数据或仅本人数据；多角色用户可切换当前角色，
  每个角色有自己的默认首页。
- **操作日志与登录日志**：记录所有写请求（请求/响应体脱敏）和每次登录尝试，支持筛选与导出。
- **错误日志**：服务端的 500 错误与 panic 连同请求、用户一起记录（调用方只看到通用提示），可标记已解决并填写备注。
- **API 令牌**：供脚本使用的长期令牌（`rtk_…`），以指定用户的身份和角色访问接口；只显示一次、哈希存储、
  吊销立即生效。令牌不能再签发令牌，也不能修改密码。可限定令牌只能调用指定接口，并限制每分钟请求数（多实例共享计数）。
- **多租户**：多个组织共用一套系统和数据表（`tenant_id` 隔离）。新建租户时自动创建管理员角色和首个用户，
  可设用户上限和到期日；租户用户只能看到本租户的用户、角色、表单、文件、日志和生成模块的数据，不能调用
  系统运维类接口，给角色授权也不能超出自己拥有的权限。平台用户可看全部租户。停用或到期后租户用户立即下线。
- **表单设计器**：把字段（文本、数字、单选/多选/下拉（自定义选项或字典）、开关、日期、分节标题……）拖到画布，
  设置必填、范围、宽度，预览后分享 `/f/<key>` 链接；提交内容在服务端校验，可查看并导出 Excel。
- **AI 辅助**：用一句话让 AI 起草表单或代码生成模块。默认使用 Claude（`ANTHROPIC_API_KEY`，结构化 JSON 输出），
  也兼容任意 OpenAI 接口；AI 结果与手工填写一样经过校验，不合格会带着错误重试一次。
- **MCP 服务**：`POST /api/mcp` 让 AI 客户端（Claude Code、Claude Desktop 等）凭 API 令牌查看和调用管理接口，
  权限、令牌范围和限流与该用户一致。
- **代码生成器**：描述一张表（或直接选已有数据表），生成插件：实体、CRUD 接口、菜单、按钮权限、
  带搜索和表单的列表页。字段可设为筛选条件（精确、包含或范围），可关联另一张生成的表（表单里是下拉选择，
  列表里显示其名称），列表可导出 Excel。可预览，也可直接写入项目；删除生成的插件会一并清理其菜单、接口，
  并可选择删除数据表。生成模板可在界面中按项目自定义（保存在 `server/codegen-templates/`），可用自定义模板额外生成文件，
  模块的数据表也可放在另一个数据库。
- **插件机制**：`Plugin` trait 打包数据表、接口、菜单、初始数据和定时任务处理器；前端页面和界面插槽
  （如仪表盘）按目录自动识别。`notice`（公告）为示例插件。插件可打包成 zip，在另一个项目的界面中导入。
- **定时任务**：cron 表达式（支持秒）、立即执行、执行记录，处理器在代码中注册。
- **任务队列**：邮件和导出在后台执行，任务存在数据库里，重启不丢；失败后逐次延长间隔重试，服务器宕机时由其他实例接手，
  最终失败的任务可查看原因并重试。插件可以注册自己的任务。
- **站内通知**：右上角铃铛显示未读数，新消息实时弹出（SSE），并有通知中心；可发给所有人、指定角色或选中的用户，代码中也可发送。
- **字典与参数**：字典项带颜色标签，用于表单与表格；键值参数，部分可公开（站点名称、页脚）。
- **文件 / 媒体库**：类型白名单和大小限制，网格 / 列表视图，头像上传，多级分类与批量移动；存本地磁盘或
  任意 S3 兼容存储；大文件分片上传，可断点续传。
- **Excel 导入导出**：用户、日志；以及**导出模板**：在界面中为任意数据表选择列、表头、筛选条件和排序，
  按模板导出，并可按同一版式导入（密码哈希等敏感字段不会出现）。模板会出现在对应的业务页面（用户、生成的模块），
  并可限定可用角色。
- **多实例部署**：设置 `REDIS_URL` 后验证码、登录失败次数、找回密码验证码共享，权限与系统配置的修改
  即时同步到所有实例；定时任务只执行一次。
- **安全**：登录失败后验证码、账号锁定、退出和改密码时吊销 token、可选单点登录，配置 SMTP 后可通过
  邮件验证码找回密码。
- **系统配置**：验证码与锁定阈值、单点登录、会话时长、上传上限在界面修改、立即生效；邮件测试发送；
  菜单、字典和参数可打包成一个 JSON 文件在环境间迁移（导入前先预览变更）。
- **初始化向导**：首次启动时替换默认管理员密码并设置站点名称，需凭服务端日志中的初始化令牌完成。
- **菜单增强**：外链、内嵌页面（iframe）、路由参数、页面缓存（keep-alive）。
- **管理界面**：带操作趋势的仪表盘、访问页签（右键关闭其他）、⌘K 页面搜索、面包屑、明暗主题、主题色、
  中英文切换，以及带筛选、列设置、批量操作和分页的表格。
- **服务器状态**：实时查看主机 CPU、内存、磁盘和进程信息。
- **JWT 登录**，密码使用 Argon2 哈希。
- **生产环境单个二进制**：服务端可直接托管前端构建产物。


## 截图

| | |
|---|---|
| ![仪表盘](docs/screenshots/dashboard.zh-CN.png) | ![用户管理](docs/screenshots/users.zh-CN.png) |
| ![菜单与按钮](docs/screenshots/menus.zh-CN.png) | ![角色权限](docs/screenshots/role-permissions.zh-CN.png) |
| ![代码生成器](docs/screenshots/codegen.zh-CN.png) | ![定时任务](docs/screenshots/jobs.zh-CN.png) |
| ![插件](docs/screenshots/plugins.zh-CN.png) | ![文件管理](docs/screenshots/files.zh-CN.png) |
| ![字典管理](docs/screenshots/dicts.zh-CN.png) | ![操作日志](docs/screenshots/logs.zh-CN.png) |
| ![服务器状态](docs/screenshots/server.zh-CN.png) | ![暗色主题](docs/screenshots/dashboard-dark.zh-CN.png) |
| ![系统配置](docs/screenshots/settings.zh-CN.png) | ![登录](docs/screenshots/login.zh-CN.png) |

## 用 Docker 试用

**Compose 演示**（构建并启动，SQLite 卷，`DEMO_MODE=true`）：

```bash
docker compose --profile demo up --build
```

**直接跑镜像**：

```bash
docker build -t rusteck-admin .
docker run --rm -p 8080:8080 -e JWT_SECRET=change-me -v rusteck-data:/data rusteck-admin
```

打开 http://localhost:8080 ，首次访问会进入初始化向导（令牌在容器日志里含 `/setup?token=` 的那一行）。
对外演示务必换真实 `JWT_SECRET`；生产可设 `DATABASE_URL` 使用 PostgreSQL / MySQL。
公开演示检查项见 [docs/release.zh-CN.md](docs/release.zh-CN.md)。

## 本地开发

需要 Rust（stable）、Node 24 + pnpm、Docker（运行 PostgreSQL）。

```bash
docker compose up -d
```

加上 `--profile redis` 会同时启动 Redis，用于试用 `REDIS_URL` 和多实例部署。

```bash
cd server && cp .env.example .env && cargo run
```

```bash
cd web && pnpm install && pnpm dev
```

打开 http://localhost:5173 ，用 **admin / 123456**（全部权限）或 **demo / 123456**（仅仪表盘和个人中心）登录。
首次启动会进入初始化向导，替换默认管理员密码（并可删除 `demo` 账号）。向导需要服务端日志里的初始化令牌，
只有能看到服务器日志的人才能认领管理员账号。
首次启动会自动建表并创建这两个账号，请及时修改密码。

接口文档：http://localhost:8080/swagger-ui

### 生产部署

```bash
cd web && pnpm build
```

```bash
cd server && cargo build --release
```

运行 `server/target/release/rusteck-server`，设置 `STATIC_DIR=../web/dist`、正式的 `JWT_SECRET` 和 `DATABASE_URL`，
一个端口同时提供界面、API 和 Swagger。

## 配置

完整列表见英文 README 的 Configuration 一节。常用项：`DATABASE_URL`（不设且 `DATABASE_FILE`（默认 `data/database.url`）里也没有时，服务端以“选择数据库”模式启动，在浏览器 `/setup` 里选择数据库、测试连接、自动建库并保存）、`DATABASE_URL_<别名>`（更多数据库，如 `DATABASE_URL_REPORTS`；代码生成时可让模块的表放在该库）、`JWT_SECRET`（生产环境务必设置）、
`STATIC_DIR`、`UPLOAD_DIR` / `UPLOAD_MAX_MB`、`CAPTCHA_AFTER_FAILURES`、`SINGLE_LOGIN`、`SCHEDULER`（默认开启定时任务）、`QUEUE_WORKERS`（本进程同时执行的后台任务数，默认 4；设为 0 则交给其他实例，至少要有一个实例执行）、
`STORAGE=s3` 加 `S3_BUCKET` / `S3_ENDPOINT` / `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY`（上传文件存到任意 S3 兼容存储：AWS S3、MinIO、RustFS、R2、阿里云 OSS、腾讯云 COS，OSS/COS 需 `S3_VIRTUAL_HOSTED=true`）、
`SMTP_HOST` / `SMTP_FROM` / `SMTP_USER` / `SMTP_PASSWORD`（发信，用于找回密码验证码；465 端口设 `SMTP_SECURITY=tls`）、`DEMO_MODE`（公开演示站：登录页显示演示账号）、
`REDIS_URL`（多实例部署时必填：验证码、登录失败次数、找回密码验证码共享，权限与系统配置的修改即时同步到所有实例；使用 S3 类存储时分片上传的临时分片也存在桶里，各实例共用；本地存储则需把 `UPLOAD_DIR` 和 `UPLOAD_DIR.parts` 放在共享磁盘上）、`SETUP_TOKEN`（初始化令牌，不设则每次启动随机生成并打印在日志里）、`ANTHROPIC_API_KEY`（开启 AI 辅助，默认模型 `claude-opus-5-5`，`ANTHROPIC_BASE_URL` 可指向代理）、`OPENAI_API_KEY` / `OPENAI_BASE_URL` / `AI_MODEL`（改用任意 OpenAI 兼容接口；两种密钥都设时用 `AI_PROVIDER=anthropic|openai` 指定）、`CODEGEN_ROOT`（代码生成器写入的仓库根目录，不设则只能预览；**仅用于开发环境**）。

## 权限模型

```
请求 ─▶ require_auth ─▶ 操作日志 ─▶ require_permission ─▶ handler
        （JWT、用户已启用） （仅写请求）  （admin 角色，或某角色被授予 方法+路由）
```

路由分三层（见 `server/src/api/mod.rs`）：公开（登录）、会话（登录即可，如菜单、仪表盘）、受保护（需授权）。
只有受保护路由会出现在可分配的 API 列表中。

## 新增功能

**第一次使用？跟着[业务模块教程](docs/business-module.zh-CN.md)做一遍**：从建表到上线的完整示例，包含业务动作、后台任务、通知、定时任务和测试。

**用代码生成器**（*系统管理 → 代码生成器*，以 `CODEGEN_ROOT=..` 启动后端）：填写字段或从数据表导入，预览后
点「生成到项目」，再重启 `cargo run`。会生成 `server/src/plugins/<name>/` 和 `web/src/pages/plugins/<name>/index.tsx`，
自动登记到 `server/src/plugins/mod.rs`，菜单和按钮只初始化一次。生成的代码可以随意修改。

**手写插件**：实现 `Plugin`（参考 `server/src/plugins/notice/`），登记到 `plugins::installed()`。`migrate` 建表，
`pages` 加菜单，`routes` / `session_routes` 加接口，`jobs` 加定时任务处理器，`tasks` 加后台任务。页面放在 `web/src/pages/plugins/<name>/`；
要往界面插槽注入组件，在 `web/src/plugins/<name>/index.tsx` 导出 `slots`。

**在核心中新增**：

1. **后端（推荐竖切）**：参考 `server/src/modules/users/`（`dto` + `service` + 薄 `api`），列表/读写走 `crate::scope::query`
   （租户 + 数据权限统一入口），再把 `routes()` 合并进 `api/mod.rs`；新表放在 `server/src/entity/`，并在
   `server/src/migration.rs` 加迁移。过渡期也可仍写在 `server/src/api/`，但新逻辑请优先放进 `modules/`。
2. 重启服务，新路由自动登记。
3. **前端**：新增 `web/src/pages/<name>.tsx`（default export）。
4. 界面中：*System → Menus* 新增菜单、component 填 `<name>`，再到 *System → Roles* 给角色分配菜单和 API。

## 开发

前端 TypeScript 类型写在 `web/src/lib/types.ts` 与各页面接口中，不从 OpenAPI 自动生成。改 API 时请对照
`/api-docs/openapi.json`（或 Swagger UI）手工更新类型；约定见 `web/src/lib/types.generated.ts`。

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm lint && pnpm test && pnpm build
```

集成测试默认使用内存 SQLite，无需启动数据库。要在 PostgreSQL 或 MySQL 上跑（CI 也会跑），设置 `TEST_DATABASE_URL`，
每个测试会在该服务器上新建一个 `rusteck_t_*` 数据库：

```bash
cd server && TEST_DATABASE_URL=postgres://rusteck:rusteck@localhost:5432/postgres cargo test --test api
```

## 路线图

- [x] 代码生成器、插件机制、定时任务
- [x] 字典、参数、媒体库、Excel 导入导出
- [x] token 吊销、验证码与账号锁定、权限缓存
- [x] 数据权限、角色切换、初始化向导
- [x] 对象存储（S3 兼容）与分片断点续传
- [x] 代码生成器：表关联、按字段筛选、Excel 导出
- [x] 界面化系统配置、邮件找回密码、配置导入导出
- [x] Redis 多实例、API 令牌、错误日志、媒体分类、导出模板、自定义生成模板
- [x] 多租户、表单设计器、AI 辅助（Claude / OpenAI 兼容）、MCP 服务、插件打包、令牌范围与限流、多数据库与浏览器中选择数据库
- [x] 任务队列与失败重试、后台导出、实时站内通知
- [x] 架构竖切（`modules/` + `scope::query`）、codegen 生成 service/api/dto
- [x] 组织架构（部门/岗位）、数据范围 `dept` / `dept_and_below`
- [x] 字段级校验 422、`/api/healthz` `/api/readyz` `/api/metrics`、请求 ID
- [x] 队列优先级、租户导出与销毁
- [x] 开源配套：贡献指南、安全策略、Changelog、Issue/PR 模板、压测脚本、Compose demo

欢迎贡献，见 [CONTRIBUTING.zh-CN.md](CONTRIBUTING.zh-CN.md)。提 PR 前请先跑通上面的检查。

延迟冒烟： [docs/benchmark.md](docs/benchmark.md) / `./scripts/bench.sh`。

## 许可证

[MIT](LICENSE)
