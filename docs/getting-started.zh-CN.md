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

首次启动会先进入初始化向导（令牌见后端日志里的 `open /setup?token=…`，或预先设置 `SETUP_TOKEN`），它会把默认的 `admin` / `123456` 换成你设置的管理员账号和密码，完成后再登录：

| 账号 | 密码 | 权限 |
|------|------|------|
| `admin`（或向导里改的名字） | 向导里设置的密码 | 全部 |
| `demo` | 向导里为它设置的新密码 | 仅仪表盘与个人中心；仅当向导里勾选「保留演示账号」时存在 |

### 6. 常用入口

| 用途 | 地址 |
|------|------|
| 管理界面（开发） | http://localhost:5173 |
| API / Swagger | http://localhost:8080/swagger-ui |
| 健康检查 | http://localhost:8080/api/healthz |

---

## 方式 C：生产部署（单二进制）

1. 构建前端：`cd web && pnpm build`（必须先做：release 构建会把 `web/dist` 编进二进制）
2. 构建后端：`cd server && cargo build --release`
3. 运行（只需这一个文件，无需设置 `STATIC_DIR`；只有想改用磁盘上的另一份前端时才设它）：

```bash
export JWT_SECRET='请换成足够长的随机串'
export DATABASE_URL='postgres://…'
./server/target/release/rusteck-server
```

一个端口同时提供页面、API 与 Swagger。更细的环境变量见仓库根目录 [README.zh-CN.md](../README.zh-CN.md) 配置表，或英文 [README.md#configuration](../README.md#configuration)。

---

## 方式 D：一键部署到 Render

[![Deploy to Render](https://render.com/images/deploy-to-render-button.svg)](https://render.com/deploy?repo=https://github.com/rusteck/rusteck-admin)

按钮读取仓库根目录的 [`render.yaml`](../render.yaml)，创建：

- **rusteck-admin**：免费 Web 服务，运行 `ghcr.io/rusteck/rusteck-admin:latest`，健康检查 `/api/healthz`
- **rusteck-db**：免费 PostgreSQL，连接串注入为 `DATABASE_URL`
- `JWT_SECRET`、`SETUP_TOKEN`：由 Render 一次性随机生成

部署完成后打开服务地址，初始化向导会要求填写令牌：在 Render 控制台该服务的 **Environment** 页复制 `SETUP_TOKEN`（日志里也会打印 `/setup?token=…`）。

填写的令牌必须与 `SETUP_TOKEN` 的值完全一致（一串很长的随机字符，不是自己设的密码），否则会提示 *wrong setup token*。想改用自己的值：在 **Environment** 页修改 `SETUP_TOKEN` 后选 **Save and deploy**；只选 **Save only** 时，运行中的服务要等下次部署才会用新值。令牌在启动时读取、不落库，部署完成后新值即生效。

免费套餐只适合试用：

| 限制 | 影响 |
|------|------|
| 免费 PostgreSQL 创建 **30 天**后过期 | 到期前升级数据库套餐，或把 `DATABASE_URL` 换成别的 Postgres，否则数据丢失 |
| 免费 Web 服务**空闲 15 分钟休眠** | 下一次请求要等冷启动（最长约一分钟） |
| **没有持久磁盘** | 上传到本地存储（`UPLOAD_DIR`）的文件在每次重启或部署后消失；要保留请设 `STORAGE=s3` 及 `S3_*` 变量 |

Blueprint 直接拉取已发布的镜像，而不是在 Render 的构建机上编译 Rust（慢且吃内存）。改过代码的 fork 想从源码构建：把 `render.yaml` 里的 `runtime: image` 和 `image:` 换成 `runtime: docker` 与 `dockerfilePath: ./Dockerfile`。

---

## 方式 E：Docker 镜像（GHCR）

每个发布 tag `vX.Y.Z` 都会推送 `ghcr.io/rusteck/rusteck-admin`（linux/amd64 + linux/arm64），标签为 `X.Y.Z`、`X.Y`、`latest`（预发布版除外）和 `sha-<commit>`。默认使用 `/data` 卷里的 SQLite：

```bash
docker run -d --name rusteck -p 8080:8080 -v rusteck-data:/data \
  -e JWT_SECRET="$(openssl rand -hex 32)" \
  ghcr.io/rusteck/rusteck-admin:0.1
docker logs rusteck 2>&1 | grep setup
```

要用数据库服务器，加 `-e DATABASE_URL=postgres://…`（或 `mysql://…`）。Compose 里直接用镜像、不再构建：

```yaml
services:
  app:
    image: ghcr.io/rusteck/rusteck-admin:0.1
    ports: ["8080:8080"]
    environment:
      JWT_SECRET: ${JWT_SECRET:?请设置足够长的随机串}
      DATABASE_URL: postgres://rusteck:rusteck@postgres:5432/rusteck
    depends_on:
      postgres:
        condition: service_healthy
    volumes:
      - rusteck-data:/data
```

（把这个服务加进仓库的 `docker-compose.yml`——`postgres` 服务和 `rusteck-data` 卷已在其中定义——再执行 `docker compose up -d app`。）

---

## 接下来做什么

| 目标 | 文档 |
|------|------|
| 5 分钟加一个业务插件 | [plugin-5min.zh-CN.md](plugin-5min.zh-CN.md) |
| 完整模块（动作 / 队列 / 通知 / 测试） | [business-module.zh-CN.md](business-module.zh-CN.md) |
| 看懂仓库目录 | [directory.zh-CN.md](directory.zh-CN.md) |
