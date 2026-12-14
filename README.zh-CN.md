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
- **操作日志**：记录所有写请求的用户、方法、路径、状态码、耗时、IP。
- **JWT 登录**，密码使用 Argon2 哈希。
- **生产环境单个二进制**：服务端可直接托管前端构建产物。

## 快速开始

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

见英文 README 的 Configuration 一节（`DATABASE_URL`、`SERVER_ADDR`、`JWT_SECRET`、`JWT_EXPIRE_HOURS`、`STATIC_DIR`、`RUST_LOG`）。
生产环境务必设置 `JWT_SECRET`。

## 权限模型

```
请求 ─▶ require_auth ─▶ 操作日志 ─▶ require_permission ─▶ handler
        （JWT、用户已启用） （仅写请求）  （admin 角色，或某角色被授予 方法+路由）
```

路由分三层（见 `server/src/api/mod.rs`）：公开（登录）、会话（登录即可，如菜单、仪表盘）、受保护（需授权）。
只有受保护路由会出现在可分配的 API 列表中。

## 新增功能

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

集成测试使用内存 SQLite，无需启动数据库。

## 路线图

- [ ] CRUD 代码生成器（实体 → 接口 → 页面），对标 gin-vue-admin 的「自动化代码」
- [ ] 字典、文件上传、系统配置
- [ ] 修改密码 / 退出时吊销 token
- [ ] 权限缓存（替代每次请求查库）
- [ ] 国际化（English / 简体中文）
- [ ] Dockerfile 单镜像部署

欢迎贡献，提 PR 前请先跑通上面的检查。

## 许可证

[MIT](LICENSE)
