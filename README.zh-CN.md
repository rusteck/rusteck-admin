# rusteck

<p align="center">
  <strong>Rust + React 的开源管理后台脚手架</strong><br/>
  前后端分离 · 权限完善 · 插件可扩展 · 单二进制部署
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Axum%20%2B%20SeaORM-dea584?logo=rust" />
  <img alt="React" src="https://img.shields.io/badge/React-19%20%2B%20shadcn%2Fui-61dafb?logo=react" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue" />
</p>

<p align="center">
  <a href="README.md">English</a> | 简体中文
</p>

---

Rust 生态里长期缺少一套「权限、菜单、代码生成、插件、租户、队列」真正打通的管理后台底座；业务团队往往要自己从零拼。  
**rusteck** 就是为此而生：开箱可跑，扩展路径清晰，方便你把时间花在业务上，也方便开源给更多人复用。

| 文档 | 链接 |
|------|------|
| 5 分钟加业务插件 | [docs/plugin-5min.zh-CN.md](docs/plugin-5min.zh-CN.md) |
| 完整业务模块教程 | [docs/business-module.zh-CN.md](docs/business-module.zh-CN.md) |
| 参与贡献 | [CONTRIBUTING.zh-CN.md](CONTRIBUTING.zh-CN.md) |
| 更新日志 | [CHANGELOG.md](CHANGELOG.md) |
| 安全说明 | [SECURITY.md](SECURITY.md) |
| 发布清单 | [docs/release.zh-CN.md](docs/release.zh-CN.md) |

## 一分钟试用

```bash
docker compose --profile demo up --build
```

浏览器打开 [http://localhost:8080](http://localhost:8080)，按初始化向导操作（令牌在 `docker compose logs admin` 中，含 `/setup?token=`）。

```bash
# 或直接跑镜像
docker build -t rusteck-admin .
docker run --rm -p 8080:8080 -e JWT_SECRET=change-me -v rusteck-data:/data rusteck-admin
```

| 探针 | 地址 |
|------|------|
| 存活 | `GET /api/healthz` |
| 就绪 | `GET /api/readyz` |
| 指标 | `GET /api/metrics` |
| 接口文档 | [http://localhost:8080/swagger-ui](http://localhost:8080/swagger-ui) |

> 对外演示请更换真实 `JWT_SECRET`；生产建议使用 PostgreSQL / MySQL。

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

### 3.1 环境要求

- Rust（stable）
- Node.js 24 + pnpm
- Docker（本地开发用 PostgreSQL；可选 Redis）

### 3.2 本地开发

```bash
# 启动 PostgreSQL（可选：再加 --profile redis）
docker compose up -d

# 后端
cd server && cp .env.example .env && cargo run

# 前端（另开终端）
cd web && pnpm install && pnpm dev
```

打开 [http://localhost:5173](http://localhost:5173)。

| 账号 | 密码 | 说明 |
|------|------|------|
| `admin` | `123456` | 全部权限 |
| `demo` | `123456` | 仅仪表盘与个人中心 |

首次启动会建表并创建上述账号，并进入**初始化向导**（需服务端日志中的 `SETUP_TOKEN`）。请尽快修改默认密码。

### 3.3 生产部署

```bash
cd web && pnpm build
cd ../server && cargo build --release
```

运行 `server/target/release/rusteck-server`，并设置：

- `STATIC_DIR=../web/dist`
- `JWT_SECRET`（必填）
- `DATABASE_URL`（推荐 Postgres / MySQL）

一个端口同时提供界面、API 与 Swagger。

### 3.4 常用配置

| 变量 | 说明 |
|------|------|
| `DATABASE_URL` | Postgres / MySQL / SQLite；未设时可在浏览器 `/setup` 选库 |
| `JWT_SECRET` | **生产必填**；不设则重启后会话失效 |
| `REDIS_URL` | 多实例时共享验证码、失败次数与配置失效 |
| `STORAGE` / `S3_*` | `s3` 时使用任意 S3 兼容存储 |
| `SMTP_*` | 邮件找回密码 |
| `DEMO_MODE` | 登录页展示演示账号 |
| `QUEUE_WORKERS` | 本进程后台任务并发；`0` 表示本机不跑队列 |
| `CODEGEN_ROOT` | 代码生成写入仓库根；**仅开发环境** |
| `SETUP_TOKEN` | 初始化向导令牌；不设则启动时随机打印 |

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

```text
rusteck/
├── server/                 # Rust API
│   ├── src/
│   │   ├── api/            # 路由装配与兼容 shim
│   │   ├── modules/        # 核心竖切（users / roles / forms / …）
│   │   ├── plugins/        # 业务插件（notice 示例 + 生成结果）
│   │   ├── scope/          # 租户与数据权限
│   │   ├── queue.rs        # 后台任务
│   │   ├── jobs/           # 定时任务
│   │   ├── codegen/        # 代码生成器
│   │   └── …
│   └── tests/
├── web/                    # React 管理端
│   └── src/
│       ├── pages/          # 菜单对应的页面组件
│       ├── plugins/        # 插件 UI 插槽
│       ├── components/
│       └── …
├── docs/                   # 教程与截图
├── scripts/bench.sh        # 延迟冒烟
└── docker-compose.yml      # Postgres / Redis / demo
```

### 权限请求链路

```text
请求 → require_auth → 操作日志(写) → require_permission → handler
```

路由分三层：**公开**（登录等）→ **会话**（登录即可）→ **受保护**（需授予 API）。只有受保护路由进入可分配 API 列表。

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
cd web && pnpm lint && pnpm test && pnpm build
```

延迟冒烟：`./scripts/bench.sh`（说明见 [docs/benchmark.md](docs/benchmark.md)）。

## 8. 参与贡献

欢迎 Issue / PR。规范见 [CONTRIBUTING.zh-CN.md](CONTRIBUTING.zh-CN.md)。

漏洞请按 [SECURITY.md](SECURITY.md) 私下反馈，勿在公开 Issue 贴利用细节。

## 9. 许可证

[MIT](LICENSE)
