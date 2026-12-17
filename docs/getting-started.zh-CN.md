# 使用步骤

从零跑起来 → 登录 → 开始加业务。英文版见 [getting-started.md](getting-started.md)。

---

## 方式 A：Docker 一键试用（推荐先看效果）

适合：先体验界面，暂不改代码。

### 步骤

1. 安装 [Docker Desktop](https://www.docker.com/products/docker-desktop/)（或 Docker Engine + Compose）。
2. 克隆仓库：

```bash
git clone https://github.com/rusteck/rusteck-admin.git
cd rusteck-admin
```

3. 构建并启动演示容器：

```bash
docker compose --profile demo up --build
```

4. 打开浏览器：[http://localhost:8080](http://localhost:8080)
5. 在终端查看初始化令牌：

```bash
docker compose logs admin | grep setup
```

找到含 `/setup?token=…` 的一行，把令牌填进页面上的初始化向导（设置管理员密码、站点名称等）。
6. 完成后用新密码登录，即可浏览菜单与功能。

### 停止

```bash
docker compose --profile demo down
```

数据在 Docker 卷 `rusteck-data` 里；删卷会清空演示库。

---

## 方式 B：本地开发（改代码 / 二次开发）

适合：要写业务、调插件、跑测试。

### 1. 准备环境

| 工具 | 版本建议 |
|------|----------|
| Rust | stable（`rustup`） |
| Node.js | 24+ |
| pnpm | 与 `web/package.json` 一致即可 |
| Docker | 用于启动 PostgreSQL（推荐） |

### 2. 启动数据库

```bash
cd rusteck-admin
docker compose up -d
```

需要多实例 / Redis 时：

```bash
docker compose --profile redis up -d
```

### 3. 启动后端

```bash
cd server
cp .env.example .env
# 按需编辑 .env：DATABASE_URL、JWT_SECRET …
cargo run
```

默认监听 [http://localhost:8080](http://localhost:8080)。  
首次启动会建表、写入种子数据，并在**终端日志**打印初始化令牌。

### 4. 启动前端

另开一个终端：

```bash
cd web
pnpm install
pnpm dev
```

打开 [http://localhost:5173](http://localhost:5173)（开发时由 Vite 代理 API 到后端）。

### 5. 登录

| 账号 | 密码 | 权限 |
|------|------|------|
| `admin` | `123456` | 全部 |
| `demo` | `123456` | 仅仪表盘与个人中心 |

若启用了初始化向导，需先完成向导再按新密码登录。**请尽快改掉默认密码。**

### 6. 常用入口

| 用途 | 地址 |
|------|------|
| 管理界面（开发） | http://localhost:5173 |
| API / Swagger | http://localhost:8080/swagger-ui |
| 健康检查 | http://localhost:8080/api/healthz |

---

## 方式 C：生产部署（单二进制）

1. 构建前端：`cd web && pnpm build`
2. 构建后端：`cd server && cargo build --release`
3. 运行：

```bash
export STATIC_DIR=../web/dist
export JWT_SECRET='请换成足够长的随机串'
export DATABASE_URL='postgres://…'
./server/target/release/rusteck-server
```

一个端口同时提供页面、API 与 Swagger。更细的环境变量见仓库根目录 [README.zh-CN.md](../README.zh-CN.md) 配置表，或英文 [README.md#configuration](../README.md#configuration)。

---

## 接下来做什么

| 目标 | 文档 |
|------|------|
| 5 分钟加一个业务插件 | [plugin-5min.zh-CN.md](plugin-5min.zh-CN.md) |
| 完整模块（动作 / 队列 / 通知 / 测试） | [business-module.zh-CN.md](business-module.zh-CN.md) |
| 看懂仓库目录 | [directory.zh-CN.md](directory.zh-CN.md) |
