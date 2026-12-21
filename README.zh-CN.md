# rusteck

**开源 Rust 管理后台脚手架** — 后端 **Axum + SeaORM**，前端 **React 19 + shadcn/ui**。  
JWT **RBAC**、动态菜单、插件、代码生成、多租户；发布时 **一个二进制** 同时提供 API + 前端 + Swagger。

<p align="center">
  <a href="https://github.com/rusteck/rusteck-admin/releases/tag/v0.1.4"><img alt="Release" src="https://img.shields.io/github/v/release/rusteck/rusteck-admin?include_prereleases&sort=semver" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Axum%20%2B%20SeaORM-dea584?logo=rust" />
  <img alt="React" src="https://img.shields.io/badge/React-19%20%2B%20shadcn%2Fui-61dafb?logo=react" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue" />
  <a href="https://github.com/rusteck/rusteck-admin/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/rusteck/rusteck-admin?style=social" /></a>
</p>

<p align="center">
  <a href="README.md">English</a> | 简体中文
  · <a href="https://github.com/rusteck/rusteck-admin/releases/tag/v0.1.4">v0.1.4</a>
  · <a href="docs/getting-started.zh-CN.md">使用步骤</a>
</p>

---

Rust 生态里长期缺少一套「权限、菜单、代码生成、插件、租户、队列」真正打通的管理后台底座；业务团队往往要自己从零拼。  
**rusteck**（仓库 [`rusteck-admin`](https://github.com/rusteck/rusteck-admin)）就是为此而生：开箱可跑，扩展路径清晰，把时间花在业务上。

| 开箱即有 | |
|---------|--|
| **技术栈** | Rust / Axum / SeaORM · React / TypeScript / Vite / shadcn/ui |
| **权限** | JWT + Argon2 · RBAC · 按钮权限 · 数据范围 · 部门岗位 |
| **扩展** | 编译期插件 · 代码生成（`dto` / `service` / `api`）· `modules/` |
| **运维** | Docker 演示 · healthz/readyz/metrics · Postgres / MySQL / SQLite |

| 文档 | 链接 |
|------|------|
| **使用步骤（分步）** | [docs/getting-started.zh-CN.md](docs/getting-started.zh-CN.md) |
| **项目目录说明** | [docs/directory.zh-CN.md](docs/directory.zh-CN.md) |
| 5 分钟加业务插件 | [docs/plugin-5min.zh-CN.md](docs/plugin-5min.zh-CN.md) |
| 完整业务模块教程 | [docs/business-module.zh-CN.md](docs/business-module.zh-CN.md) |
| 参与贡献 | [CONTRIBUTING.zh-CN.md](CONTRIBUTING.zh-CN.md) |
| 更新日志 | [CHANGELOG.md](CHANGELOG.md) |
| 安全说明 | [SECURITY.md](SECURITY.md) |

## 在线演示

> 即将上线——以下为占位，上线后填写（[部署方式](docs/demo-site.zh-CN.md)）。

| | |
|---|---|
| 地址 | `https://<演示站域名>` |
| 超级管理员 | `admin` / `<演示密码>` |
| 普通用户 | `demo` / `<demo 用户密码>` |

数据每天北京时间 04:00 清空重置，请勿填写真实信息；演示站关闭了上传、系统设置和修改上述账号等操作。

## 一分钟试用

> 更细的分步说明（Docker / 本地开发 / 生产）见 **[使用步骤](docs/getting-started.zh-CN.md)**。

```bash
git clone https://github.com/rusteck/rusteck-admin.git
cd rusteck-admin
docker compose --profile demo up --build
```

1. 打开 [http://localhost:8080](http://localhost:8080)  
2. 终端执行 `docker compose logs admin | grep setup`，复制初始化令牌  
3. 完成向导后登录  

| 探针 | 地址 |
|------|------|
| 存活 / 就绪（公开） | `/api/healthz` · `/api/readyz` |
| 指标（需鉴权） | `/api/metrics` — 需带权限的 Bearer Token |
| 接口文档 | [http://localhost:8080/swagger-ui](http://localhost:8080/swagger-ui) |

> 对外演示请更换真实 `JWT_SECRET`；生产建议使用 PostgreSQL / MySQL。

### 预构建镜像（GHCR）

每个发布 tag 都会推送 `ghcr.io/rusteck/rusteck-admin`（linux/amd64 + linux/arm64；标签 `X.Y.Z`、`X.Y`、`latest`、`sha-…`）：

```bash
docker run -d --name rusteck -p 8080:8080 -v rusteck-data:/data \
  -e JWT_SECRET="$(openssl rand -hex 32)" ghcr.io/rusteck/rusteck-admin:latest
docker logs rusteck 2>&1 | grep setup   # 初始化向导的令牌
```

Compose 里把 `build: .` 换成 `image: ghcr.io/rusteck/rusteck-admin:latest` 即可。正式部署请固定版本（如 `:0.1`）。

### 一键部署到 Render

<a href="https://render.com/deploy?repo=https://github.com/rusteck/rusteck-admin"><img alt="Deploy to Render" src="https://render.com/images/deploy-to-render-button.svg" /></a>

按 [`render.yaml`](render.yaml) 一键创建 Web 服务（GHCR 镜像）和免费 PostgreSQL；`JWT_SECRET`、`SETUP_TOKEN` 自动生成——在服务的 **Environment** 页查看 `SETUP_TOKEN`，用它完成初始化向导。免费套餐仅适合试用：数据库 30 天后过期，服务空闲 15 分钟休眠，本地上传的文件重启即丢。详见 [使用步骤](docs/getting-started.zh-CN.md#方式-d一键部署到-render)。

## 1. 项目介绍

**rusteck** 是一套基于 **Rust（Axum + SeaORM）** 与 **React + shadcn/ui** 的全栈管理后台脚手架，集成：

- JWT 登录与 Argon2 密码哈希  
- 动态菜单 / 路由、按接口的 RBAC、按钮权限、数据权限  
- 代码生成器与编译期插件  
- 多租户、组织架构（部门 / 岗位）  
- 任务队列、定时任务、站内通知  
- 媒体库、Excel、表单设计器、系统配置  

目标：**克隆即可开发中后台业务**，而不是再拼一套权限与基础设施。

### 为什么选 rusteck

| | |
|---|---|
| **性能** | Tokio / Axum 异步栈，内存占用低，适合多租户与多实例 |
| **部署简单** | 一个 release 二进制同时提供 API、前端静态资源与 Swagger |
| **好扩展** | 插件 + 代码生成（`dto` / `service` / `api`）+ `modules/` 竖切 |
| **后台能力全** | 权限、租户、队列、通知、媒体、导入导出、可观测性一次配齐 |

## 2. 在线能力速览（截图）

| | |
|---|---|
| ![仪表盘](docs/screenshots/dashboard.zh-CN.png) | ![用户管理](docs/screenshots/users.zh-CN.png) |
| ![菜单与按钮](docs/screenshots/menus.zh-CN.png) | ![角色权限](docs/screenshots/role-permissions.zh-CN.png) |
| ![代码生成器](docs/screenshots/codegen.zh-CN.png) | ![定时任务](docs/screenshots/jobs.zh-CN.png) |
| ![插件](docs/screenshots/plugins.zh-CN.png) | ![文件管理](docs/screenshots/files.zh-CN.png) |
| ![字典管理](docs/screenshots/dicts.zh-CN.png) | ![操作日志](docs/screenshots/logs.zh-CN.png) |
| ![服务器状态](docs/screenshots/server.zh-CN.png) | ![暗色主题](docs/screenshots/dashboard-dark.zh-CN.png) |
| ![系统配置](docs/screenshots/settings.zh-CN.png) | ![登录](docs/screenshots/login.zh-CN.png) |

## 3. 使用说明

完整分步：**[docs/getting-started.zh-CN.md](docs/getting-started.zh-CN.md)**（Docker 试用 / 本地开发 / 生产部署）。

### 3.1 环境要求

- Rust（stable）、Node.js 24 + pnpm  
- Docker（本地 PostgreSQL；可选 Redis）

### 3.2 本地开发（五步）

```bash
# ① 数据库
docker compose up -d

# ② 后端
cd server && cp .env.example .env && cargo run

# ③ 前端（另开终端）
cd web && pnpm install && pnpm dev
```

4. 打开 [http://localhost:5173](http://localhost:5173)  
5. 完成初始化向导：首次启动会自动打开，填入后端日志里打印的初始化令牌（`open /setup?token=…`，或预先设置 `SETUP_TOKEN`）。向导会把默认的 `admin` / `123456` 换成你设置的管理员账号和密码（至少 8 位），之后用新账号登录  

| 账号 | 密码 | 说明 |
|------|------|------|
| `admin`（或向导里改的名字） | 向导里设置的密码 | 全部权限 |
| `demo` | 向导里设置的密码 | 仅仪表盘与个人中心；仅当向导里勾选「保留演示账号」时存在，此时须为它设新密码（种子密码 `123456` 是公开的） |

### 3.3 生产部署

```bash
cd web && pnpm build                # 先构建前端：release 构建会把 web/dist 编进二进制
cd ../server && cargo build --release
JWT_SECRET=… DATABASE_URL=… ./target/release/rusteck-server
```

二进制就是整个应用：`web/dist` 已编译进去，部署只需拷贝 `target/release/rusteck-server`，无需设置 `STATIC_DIR`，旁边也不用带 `web/dist`（0.2.0 之前需要）。带 hash 的 `assets/` 缓存一年（浏览器支持时直接发送 `pnpm build` 预先生成的 `.br` / `.gz`），`index.html` 为 `no-cache`，其余页面路径都返回 `index.html` 交给前端路由。没有 `web/dist` 也能编译，只是只提供 API（cargo 会给出警告）；debug 构建不内嵌，运行时从磁盘读取 `web/dist`。设置 `STATIC_DIR` 可在不重新编译的情况下改用磁盘上的另一份前端。

页面响应带有 Content-Security-Policy（脚本只允许本站，`index.html` 的内联主题脚本按 hash 放行，不允许 `eval`）、`X-Frame-Options: SAMEORIGIN` / `frame-ancestors 'self'`、`X-Content-Type-Options: nosniff`、`Referrer-Policy: strict-origin-when-cross-origin`，以及关闭摄像头、麦克风、定位等能力的 `Permissions-Policy`。登录令牌保存在 `localStorage`，CSP 是 XSS 的兜底：注入的 `<script>` 或 `onerror=` 无法执行，也就读不到令牌。`/swagger-ui` 使用单独放宽的策略（允许内联样式与 `data:` 图片）。具体策略与理由见 `server/src/web.rs`。

### 3.4 常用配置

| 变量 | 说明 |
|------|------|
| `DATABASE_URL` | Postgres / MySQL / SQLite；未设时可在浏览器 `/setup` 选库 |
| `JWT_SECRET` | **生产必填**；不设则重启后会话失效 |
| `REDIS_URL` | 多实例时共享验证码、失败次数与配置失效 |
| `STORAGE` / `S3_*` | `s3` 时使用任意 S3 兼容存储 |
| `SMTP_*` | 邮件找回密码 |
| `DEMO_MODE` | 公开演示站：登录页展示 `DEMO_ACCOUNTS`，并拦截上传、系统设置、API token、邮件 / AI、修改公开账号等写操作；见 [demo-site.zh-CN.md](docs/demo-site.zh-CN.md) |
| `DEMO_ACCOUNTS` | `用户名:密码,…`，演示站登录页公开的账号 |
| `QUEUE_WORKERS` | 本进程后台任务并发；`0` 表示本机不跑队列 |
| `CODEGEN_ROOT` | 代码生成写入仓库根；**仅开发环境**：非 debug 构建或未设 `RUSTECK_DEV=1` 时启动日志醒目告警，服务器监控页也会显示 |
| `TRUSTED_PROXIES` | 可信反向代理（CIDR / 地址，逗号分隔），只有直接对端在列表内才采信 `X-Forwarded-For`（取最右侧非可信一跳）；默认空 = 不信任。**在反代后面必须设置**，否则所有访客都显示为代理地址（日志、登录与验证码限流都按它算） |
| `SETUP_TOKEN` | 初始化向导令牌；不设则启动时随机打印 |
| `STATIC_DIR` | 一般不用设：release 二进制自带前端。只有想改用磁盘上的另一份前端构建（而不是编译进二进制的那份）时才设置 |

更完整列表见 [英文 README · Configuration](README.md#configuration)。

## 4. 技术选型

| 层次 | 技术 |
|------|------|
| 后端 | Axum 0.8、SeaORM 2、utoipa、jsonwebtoken、Argon2 |
| 数据库 | PostgreSQL（推荐）；MySQL / SQLite 可用 |
| 缓存 / 多实例 | 可选 Redis |
| 前端 | Vite、React 19、TypeScript、Tailwind CSS v4、shadcn/ui、TanStack Query、React Router、Zustand |
| 文档 | Swagger UI（`/swagger-ui`） |

## 5. 项目结构

> **根目录那些单独的 `README` / `LICENSE` / `Dockerfile` 是正常的**（开源仓库惯例），不是结构散乱。  
> 业务代码只在 `server/` 和 `web/`。逐项说明见 **[docs/directory.zh-CN.md](docs/directory.zh-CN.md)**。

```text
rusteck-admin/
├── README*.md / LICENSE / CHANGELOG / CONTRIBUTING* / SECURITY   ← 给人看的入口
├── Dockerfile / docker-compose.yml / .github/                    ← 部署与 CI
├── docs/          教程、截图、目录说明
├── scripts/       辅助脚本
├── server/        后端 Rust（主要改这里）
│   └── src/{api,modules,plugins,entity,scope,codegen,…}
└── web/           前端 React（主要改这里）
    └── src/{pages,plugins,components,lib,…}
```

| 你要改什么 | 去哪里 |
|------------|--------|
| 用户 / 角色等核心后台 | `server/src/modules/` |
| 可插拔业务模块 | `server/src/plugins/` + `web/src/pages/plugins/` |
| 菜单对应的页面 | `web/src/pages/…`（与菜单 `component` 同名） |
| 租户 / 数据权限规则 | `server/src/scope/` |

### 权限请求链路

```text
请求 → require_auth → 演示站拦截(仅 DEMO_MODE) → 操作日志(写) → require_permission → handler
```

路由分三层：**公开** → **会话**（登录即可）→ **受保护**（需授予 API）。

## 6. 主要功能

### 权限与组织

- 用户 / 角色 / 菜单 / API 权限；按钮级权限；`admin` 旁路  
- 数据范围：`all` / `roles` / `self` / `dept` / `dept_and_below`  
- 部门、岗位；多角色切换与角色首页  
- 多租户（`tenant_id`）、租户导出与销毁  

### 开发提效

- 代码生成器（实体、CRUD、菜单、列表页；可自定义模板）  
- 编译期插件（表、路由、菜单、任务、打包导入）  
- 表单设计器、AI 辅助起草、MCP 接口调用  

### 运维与安全

- 操作 / 登录 / 错误日志；验证码与账号锁定；API 令牌  
- 任务队列（重试、优先级）、定时任务、SSE 站内通知  
- 媒体库（本地 / S3、分片上传）、Excel 导入导出与导出模板  
- `healthz` / `readyz` / `metrics`、请求 ID  

### 界面

- 动态侧边栏、页签、⌘K、主题与字号、中英文  
- 仪表盘、服务器状态、系统配置在线修改  

## 7. 如何扩展业务

| 场景 | 做法 |
|------|------|
| 第一次加业务 | 跟 [业务模块教程](docs/business-module.zh-CN.md) 或 [5 分钟插件](docs/plugin-5min.zh-CN.md) |
| 代码生成 | `CODEGEN_ROOT=.. cargo run` → 界面生成 → 重启 |
| 手写插件 | 实现 `Plugin`，见 `server/src/plugins/notice/` |
| 核心能力 | `server/src/modules/<name>/`（`dto` + `service` + 薄 `api`），可见性走 `crate::scope::*` |

```bash
# 提交前检查（与 CI 一致）
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd web && pnpm lint && pnpm test && pnpm build && pnpm check:dist
# 依赖审计（Audit 工作流）：需先安装 cargo-deny
cd server && cargo deny check && cd ../web && pnpm audit --prod --audit-level high
```

延迟冒烟：`./scripts/bench.sh`（需鉴权的接口如 `/api/metrics` 要设置 `BENCH_TOKEN` 才会压测；说明见 [docs/benchmark.md](docs/benchmark.md)）。

## 8. 参与贡献

欢迎 Issue / PR。规范见 [CONTRIBUTING.zh-CN.md](CONTRIBUTING.zh-CN.md)。

漏洞请按 [SECURITY.md](SECURITY.md) 私下反馈，勿在公开 Issue 贴利用细节。

## 9. 许可证

[MIT](LICENSE)
