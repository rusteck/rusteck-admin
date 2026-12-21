# 项目目录说明

**根目录下那些单个 `.md` / `Dockerfile` 是正常的**，不是散乱：GitHub / 开源惯例要求把「给人看的」和「一键部署」放在仓库根，方便首页直接展示。真正业务代码在 `server/` 与 `web/` 里。

英文版：[directory.md](directory.md)

---

## 一眼看懂

```text
rusteck-admin/                 ← 仓库根（开源元数据 + 部署入口）
├── README.md / README.zh-CN.md
├── LICENSE / CHANGELOG / CONTRIBUTING* / SECURITY
├── Dockerfile / docker-compose.yml / render.yaml
├── .github/                   ← CI、依赖审计、Issue / PR 模板
├── deploy/demo/               ← 公开演示站（Compose + Caddy + 每晚重置）
├── docs/                      ← 教程、截图、本说明
├── scripts/                   ← 辅助脚本（如压测）
├── server/                    ← 后端（Rust）← 主要改这里
└── web/                       ← 前端（React）← 主要改这里
```

---

## 根目录每个文件是干什么的？

| 路径 | 作用 |
|------|------|
| `README.md` / `README.zh-CN.md` | 仓库首页说明（GitHub 默认展示） |
| `LICENSE` | MIT 开源许可（必须在根目录） |
| `CHANGELOG.md` | 版本更新记录 |
| `CONTRIBUTING.md` / `CONTRIBUTING.zh-CN.md` | 如何提 PR / 本地检查 |
| `SECURITY.md` | 漏洞反馈方式（GitHub Security 会认这个文件名） |
| `Dockerfile` | 打出「单镜像」：前端构建编译进后端二进制，镜像里只有这一个文件 |
| `docker-compose.yml` | 本地 Postgres / Redis，以及 `--profile demo` 演示 |
| `render.yaml` | Render 一键部署（Blueprint） |
| `.gitignore` / `.dockerignore` | 忽略本地与镜像构建无关文件 |
| `deploy/demo/` | VPS 公开演示站部署：见 [demo-site.zh-CN.md](demo-site.zh-CN.md) |
| `.github/` | Actions（CI、依赖审计、发布镜像）、Issue / PR 模板 |

这些**不会**和业务代码搅在一起；克隆下来看到一堆根文件，和 gin-vue-admin、多数开源脚手架一样。

---

## 后端 `server/`

```text
server/
├── Cargo.toml / Cargo.lock    # Rust 依赖
├── .env.example               # 环境变量样例（复制为 .env）
├── rustfmt.toml
├── deny.toml                  # cargo deny：依赖漏洞、许可证、来源检查
├── src/
│   ├── main.rs                # 进程入口
│   ├── lib.rs                 # 组装路由、中间件、队列等
│   ├── api/                   # 路由挂载；部分模块是 modules 的薄封装
│   ├── modules/               # 核心业务竖切（users、roles、forms、departments…）
│   │   └── <name>/{dto,service,api}.rs
│   ├── plugins/               # 业务插件（notice 示例；代码生成也写到这里）
│   ├── entity/                # SeaORM 表定义
│   ├── scope/                 # 租户 + 数据权限
│   ├── middleware/            # 鉴权、权限、操作日志、request-id…
│   ├── codegen/               # 代码生成器与模板
│   ├── queue.rs / jobs/       # 后台任务 / 定时任务
│   ├── migration.rs / seed.rs
│   └── …
└── tests/api/                 # 集成测试
```

日常加**后台核心能力** → `modules/`；加**可插拔业务** → `plugins/` 或代码生成器。

---

## 前端 `web/`

```text
web/
├── package.json / pnpm-lock.yaml
├── vite.config.ts / index.html
└── src/
    ├── main.tsx / router.tsx
    ├── pages/                 # 菜单 component 对应的页面（如 system/users）
    ├── plugins/               # 插件 UI 插槽（如仪表盘卡片）
    ├── components/            # 通用组件与 shadcn/ui
    ├── lib/                   # api 客户端、权限、类型…
    ├── stores/                # 登录态、页签、主题等
    ├── views/                 # 登录、初始化向导等「壳」页面
    └── i18n/                  # 中英文案
```

菜单里填的 `component`（例如 `system/users`）对应文件：`web/src/pages/system/users.tsx`。

---

## `docs/` 与其它

| 路径 | 内容 |
|------|------|
| `docs/getting-started.zh-CN.md` | 使用步骤（本系列入口） |
| `docs/plugin-5min.zh-CN.md` | 5 分钟插件 |
| `docs/business-module.zh-CN.md` | 完整业务模块教程 |
| `docs/screenshots/` | README 截图 |
| `scripts/bench.sh` | 延迟冒烟脚本 |

---

## 和「所有代码都塞根目录」的区别

| 错误印象 | 实际情况 |
|----------|----------|
| 根目录一堆文件 = 结构乱 | 根目录只放**开源/部署入口**；代码在 `server`、`web` |
| 业务 `.rs` / `.tsx` 应散落在根 | **不会**；业务只在子目录里 |
| 应该做成只有一个 `src` | 前后端分离仓库常见双目录：`server` + `web`（与多数全栈脚手架相同） |
