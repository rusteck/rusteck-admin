# rusteck

[English](README.md) | 简体中文

参考 [gin-vue-admin](https://github.com/flipped-aurora/gin-vue-admin) 思路的后台管理脚手架：
后端 **Rust（Axum + SeaORM）**，前端 **React + shadcn/ui**。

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
- **代码生成器**：描述一张表（或直接选已有数据表），生成插件：实体、CRUD 接口、菜单、按钮权限、
  带搜索和表单的列表页。可预览，也可直接写入项目；生成的插件可一键回滚。
- **插件机制**：`Plugin` trait 打包数据表、接口、菜单、初始数据和定时任务处理器；前端页面和界面插槽
  （如仪表盘）按目录自动识别。`notice`（公告）为示例插件。
- **定时任务**：cron 表达式（支持秒）、立即执行、执行记录，处理器在代码中注册。
- **字典与参数**：字典项带颜色标签，用于表单与表格；键值参数，部分可公开（站点名称、页脚）。
- **文件 / 媒体库**：类型白名单和大小限制，网格 / 列表视图，头像上传。
- **Excel 导入导出**：用户、日志。
- **安全**：登录失败后验证码、账号锁定、退出和改密码时吊销 token、可选单点登录。
- **初始化向导**：首次启动时替换默认管理员密码并设置站点名称。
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

## 用 Docker 试用

```bash
docker build -t rusteck-admin .
```

```bash
docker run --rm -p 8080:8080 -v rusteck-data:/data rusteck-admin
```

打开 http://localhost:8080 ，用 **admin / 123456** 登录。镜像默认使用 `/data` 卷里的 SQLite，不需要其他依赖。
设置 `JWT_SECRET` 可让重启后登录状态不失效；设置 `DATABASE_URL` 可改用 PostgreSQL 或 MySQL。

## 本地开发

需要 Rust（stable）、Node 24 + pnpm、Docker（运行 PostgreSQL）。

```bash
docker compose up -d
```

```bash
cd server && cp .env.example .env && cargo run
```

```bash
cd web && pnpm install && pnpm dev
```

打开 http://localhost:5173 ，用 **admin / 123456**（全部权限）或 **demo / 123456**（仅仪表盘和个人中心）登录。
首次启动会进入初始化向导，替换默认管理员密码（并可删除 `demo` 账号）。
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

完整列表见英文 README 的 Configuration 一节。常用项：`DATABASE_URL`、`JWT_SECRET`（生产环境务必设置）、
`STATIC_DIR`、`UPLOAD_DIR` / `UPLOAD_MAX_MB`、`CAPTCHA_AFTER_FAILURES`、`SINGLE_LOGIN`、`SCHEDULER`（默认开启定时任务）、
`CODEGEN_ROOT`（代码生成器写入的仓库根目录，不设则只能预览；**仅用于开发环境**）。

## 权限模型

```
请求 ─▶ require_auth ─▶ 操作日志 ─▶ require_permission ─▶ handler
        （JWT、用户已启用） （仅写请求）  （admin 角色，或某角色被授予 方法+路由）
```

路由分三层（见 `server/src/api/mod.rs`）：公开（登录）、会话（登录即可，如菜单、仪表盘）、受保护（需授权）。
只有受保护路由会出现在可分配的 API 列表中。

## 新增功能

**用代码生成器**（*系统管理 → 代码生成器*，以 `CODEGEN_ROOT=..` 启动后端）：填写字段或从数据表导入，预览后
点「生成到项目」，再重启 `cargo run`。会生成 `server/src/plugins/<name>/` 和 `web/src/pages/plugins/<name>/index.tsx`，
自动登记到 `server/src/plugins/mod.rs`，菜单和按钮只初始化一次。生成的代码可以随意修改。

**手写插件**：实现 `Plugin`（参考 `server/src/plugins/notice/`），登记到 `plugins::installed()`。`migrate` 建表，
`pages` 加菜单，`routes` / `session_routes` 加接口，`jobs` 加任务处理器。页面放在 `web/src/pages/plugins/<name>/`；
要往界面插槽注入组件，在 `web/src/plugins/<name>/index.tsx` 导出 `slots`。

**在核心中新增**：

1. **后端**：在 `server/src/api/` 新建模块，handler 加 `#[utoipa::path]`，把 `routes()` 合并进 `api/mod.rs` 的受保护路由；
   新表放在 `server/src/entity/`，并在 `server/src/migration.rs` 加迁移。
2. 重启服务，新路由自动登记。
3. **前端**：新增 `web/src/pages/<name>.tsx`（default export）。
4. 界面中：*System → Menus* 新增菜单、component 填 `<name>`，再到 *System → Roles* 给角色分配菜单和 API。

## 开发

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm build
```

集成测试默认使用内存 SQLite，无需启动数据库。要在 PostgreSQL 或 MySQL 上跑（CI 也会跑），设置 `TEST_DATABASE_URL`，
每个测试会在该服务器上新建一个 `rusteck_t_*` 数据库：

```bash
cd server && TEST_DATABASE_URL=postgres://rusteck:rusteck@localhost:5432/postgres cargo test --test rbac
```

## 路线图

- [x] 代码生成器、插件机制、定时任务
- [x] 字典、参数、媒体库、Excel 导入导出
- [x] token 吊销、验证码与账号锁定、权限缓存
- [x] 数据权限、角色切换、初始化向导
- [ ] 媒体库对象存储（S3 / OSS）
- [ ] 代码生成器：表关联、按字段筛选
- [ ] 多租户

欢迎贡献，提 PR 前请先跑通上面的检查。

## 许可证

[MIT](LICENSE)
