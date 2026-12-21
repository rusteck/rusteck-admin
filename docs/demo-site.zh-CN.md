# 公开演示站部署（VPS + Docker）

[English](demo-site.md) | 简体中文

在一台便宜的 Linux VPS 上挂一个公开演示站：访客用公开的账号登录、随便点，数据**每天凌晨清空重建**。
配置文件都在 [`deploy/demo/`](../deploy/demo/)：

| 文件 | 作用 |
|------|------|
| `docker-compose.yml` | Postgres + rusteck（GHCR 镜像，版本固定）+ Caddy（自动 HTTPS）+ 可选 Redis，内存上限按 2 GB 机器配 |
| `.env.example` | 复制为 `.env` 后填写：域名、镜像版本、秘密、公开的演示密码 |
| `Caddyfile` | 反代 + 证书 + 安全头；重置期间返回“正在重置”页 |
| `reset.sh` | 每晚重置，也是首次安装：停服务 → 删库重建 → 清文件 → 启动 → 自动完成初始化 → 校验演示账号能登录 → 拉起全部服务 |
| `update.sh` | 换到另一个固定版本并重置 |
| `systemd/` | 每晚 04:00（北京时间）运行 `reset.sh` 的 timer |

> **镜像版本要求**：至少 **0.1.3**。演示站依赖服务端的 DEMO_MODE 写保护和 `DEMO_ACCOUNTS`（0.1.3 起提供，0.1.2 及更早没有）。不含它们的旧镜像什么都不拦，`reset.sh` 会检测到并拒绝上线。

---

## 1. DEMO_MODE 做了什么

`DEMO_MODE=true` 时：

- 登录页列出 `DEMO_ACCOUNTS` 里的账号和密码（点一下填入）。`DEMO_ACCOUNTS=用户名:密码,用户名:密码`，由 `docker-compose.yml` 从 `.env` 的 `DEMO_ADMIN_USER` / `DEMO_ADMIN_PASSWORD` 拼出，另加 `demo:DEMO_USER_PASSWORD`。
- 以下写操作对**所有人**返回 403「disabled on the public demo」（通过 MCP 端点转发的调用同样经过这道检查）：

| 被拦的操作 | 原因 |
|------------|------|
| `PUT /api/system/config`（系统设置） | 一个访客就能打开“单点登录”互踢、把锁定阈值调成 1、把上传上限调到 4 GB |
| `POST /api/files`、分片上传三个接口、`POST /api/auth/avatar` | 上传的文件挂在演示站域名下可被直接访问（钓鱼 / 违规内容托管），也会写满磁盘 |
| `POST /api/api-tokens` | 长期凭据，方便脚本化滥用 |
| `POST /api/system/mail/test`、`POST /api/ai/codegen`、`POST /api/ai/forms` | 外发邮件、调用付费 AI |
| `POST /api/system/bundle`（导入） | 批量导入菜单（外链 / 内嵌页）和参数 |
| codegen 写文件、模板覆盖、删除模块，`POST /api/plugins/import` | 写仓库目录（本来就要 `CODEGEN_ROOT`，演示站不设；这里再拦一道） |

- 对 `DEMO_ACCOUNTS` 里的账号：不能改自己的密码 / 资料，别人也不能重置其密码、编辑（含改角色、禁用）、删除、批量禁用 / 删除。其他账号（访客自己建的）照常可改可删。

**没拦、靠每晚重置兜底**的：新建 / 编辑 / 删除部门、岗位、角色、菜单、字典、参数、表单、租户、定时任务（只有内置清理任务）、站内通知、导出等普通 CRUD。

## 2. 公开演示站风险清单

| # | 风险 | 处理 |
|---|------|------|
| 1 | 访客改掉公开账号密码、禁用 / 删除公开账号，其他人都登录不了 | **已修复**：服务端拦截（见上） |
| 2 | 系统设置被改：单点登录互踢、锁定阈值、会话时长、上传上限 | **已修复**：拦截 `PUT /system/config` |
| 3 | 上传文件被当作免费图床 / 钓鱼托管；磁盘被写满 | **已修复**：上传全部拦截；Caddy 再把请求体限制在 4 MB；`UPLOAD_MAX_MB=2` |
| 4 | 签发 API token 做自动化滥用、MCP 端点 | **已修复**：拦截签发；MCP 转发的每个调用同样过拦截 |
| 5 | 邮件 / AI 被刷（垃圾邮件、费用） | **已修复**：接口拦截；并且**不要**在 `.env` 里配 `SMTP_*`、`ANTHROPIC_API_KEY`、`OPENAI_API_KEY`（不配时“找回密码”也关闭） |
| 6 | codegen / 插件导入写服务器文件 | 不设 `CODEGEN_ROOT` 时本来就只读；演示模式下再拦一道 |
| 7 | 任何人用错误密码把公开用户名锁住（用户名锁定 DoS） | 配置处理：`MAX_LOGIN_FAILURES=0`（不按用户名锁），仍按 IP 限制失败次数并出验证码 |
| 8 | 登录日志 / 操作日志 / 错误日志里能看到其他访客的 IP 和 UA | 文档说明：超级管理员能看日志是功能本身。每晚清空；可在页面 / README 提示“演示站会记录访问 IP，每日清除” |
| 9 | 访客建一个外链 / 内嵌菜单指向钓鱼站、发全站通知、改站点名等“涂鸦” | 文档说明：普通 CRUD 不拦，最长存活到当晚重置；发现恶意内容可随时手动 `./reset.sh` |
| 10 | 删除“普通用户”角色、改角色菜单，`demo` 账号登录后什么都看不到 | 同上，重置恢复；`admin` 角色本身受保护不能删改 code |
| 11 | 初始化窗口被抢（v0.1.1 起 setup 前所有接口 403） | `SETUP_TOKEN` 只在 `.env` 里；`reset.sh` 在 Caddy 对外之前（首次）或带令牌（每晚）完成初始化 |
| 12 | 弱 / 公开的 `JWT_SECRET` 可伪造会话 | `.env.example` 要求 `openssl rand -hex 32`；服务端拒绝已知占位值 |
| 13 | 刷接口 / 爬虫拖垮小机器 | 容器内存 / CPU 上限；Caddy `X-Robots-Tag: noindex`；需要时在 Caddy 前加 Cloudflare 等 |
| 14 | 数据泄露 | 演示站不存真实数据，**不需要备份**；数据每天清空 |

## 3. 需要准备的东西

- **VPS**：Ubuntu 24.04 LTS，**2 vCPU / 2 GB 内存 / 20 GB SSD** 足够（1 GB 也能跑，但要加 swap）；x86_64 或 arm64 都行（镜像是多架构的）。带公网 IPv4。
- **域名**：一个子域名，例如 `demo.example.com`。
- 本机的 **SSH 公钥**。

## 4. 从全新 Ubuntu 开始

以下命令在 VPS 上执行（`root` 或 sudo 用户）。

### 4.1 DNS

在域名服务商处给 `demo.example.com` 加一条 **A 记录**指向 VPS 的 IPv4（有 IPv6 再加 AAAA）。如果用 Cloudflare，先设为“仅 DNS”（灰云），证书签好后再决定是否开代理。

```bash
dig +short demo.example.com   # 应返回 VPS 的 IP
```

### 4.2 系统基础

```bash
# 建一个日常用户，用密钥登录
adduser deploy && usermod -aG sudo deploy
mkdir -p /home/deploy/.ssh && cp ~/.ssh/authorized_keys /home/deploy/.ssh/ && chown -R deploy:deploy /home/deploy/.ssh

# 关闭密码登录和 root 登录（确认 deploy 能用密钥登录后再做）
sudo sed -i -E 's/^#?PasswordAuthentication .*/PasswordAuthentication no/; s/^#?PermitRootLogin .*/PermitRootLogin no/' /etc/ssh/sshd_config
sudo systemctl restart ssh

sudo apt update && sudo apt -y upgrade
sudo apt -y install unattended-upgrades ca-certificates curl git
sudo timedatectl set-timezone Asia/Shanghai

# 2 GB 机器建议加 2 GB swap
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile && sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
```

### 4.3 防火墙：只开 22 / 80 / 443

```bash
sudo ufw default deny incoming
sudo ufw default allow outgoing
sudo ufw allow 22/tcp
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw allow 443/udp     # HTTP/3，可选
sudo ufw enable
sudo ufw status
```

> Docker 发布的端口会绕过 ufw。本方案只有 Caddy 发布 80/443，Postgres / Redis / 服务端都不对外发布端口，所以没问题；**不要**给它们加 `ports:`。云厂商的“安全组”也同样只放行 22/80/443。

### 4.4 安装 Docker

```bash
curl -fsSL https://get.docker.com | sudo sh
sudo usermod -aG docker deploy     # 重新登录后生效
docker compose version             # 需要 v2
```

### 4.5 放置部署文件

```bash
sudo mkdir -p /opt/rusteck-demo && sudo chown deploy:deploy /opt/rusteck-demo
git clone --depth 1 https://github.com/rusteck/rusteck-admin.git /tmp/rusteck-admin
cp -r /tmp/rusteck-admin/deploy/demo/. /opt/rusteck-demo/
cd /opt/rusteck-demo
cp .env.example .env && chmod 600 .env
```

### 4.6 填写 `.env`

```bash
# 生成三个秘密（十六进制，Postgres 密码会拼进连接串）
for k in POSTGRES_PASSWORD JWT_SECRET SETUP_TOKEN; do
  sed -i "s/^$k=.*/$k=$(openssl rand -hex 32)/" .env
done
nano .env
```

必须改的：

| 变量 | 说明 |
|------|------|
| `DEMO_DOMAIN` | `demo.example.com` |
| `CADDY_TLS` | 接收 Let's Encrypt 通知的邮箱 |
| `RUSTECK_VERSION` | 固定版本，**至少 `0.1.3`**（首个带演示保护的版本，不要 `latest`）；0.1.3 发布前演示站无法上线 |
| `DEMO_ADMIN_PASSWORD` | **公开**的演示管理员密码：≥ 8 位，不能是 `123456`，不能等于用户名，不含 `,` `$` 引号 反斜杠 空格。例如 `Rusteck-Demo-2026` |
| `DEMO_USER_PASSWORD` | **公开**的受限账号 `demo` 的密码（初始化不再保留种子密码 `123456`），规则同上且不能与管理员密码相同。例如 `Demo-User-2026` |

`docker-compose.yml` 已把 `TRUSTED_PROXIES` 设为 Caddy 所在的内网网段，服务端据此采信 Caddy 追加的 `X-Forwarded-For`，日志与登录限流看到的是访客地址。

`POSTGRES_PASSWORD` / `JWT_SECRET` / `SETUP_TOKEN` 只有运维知道；`DEMO_ADMIN_*` 会显示在登录页和 README 上。
**不要**添加 `CODEGEN_ROOT`、`SMTP_*`、`ANTHROPIC_API_KEY`、`OPENAI_API_KEY`、`STORAGE=s3`。

### 4.7 首次启动与初始化

```bash
./reset.sh
```

v0.1.1 起，初始化向导完成前，除 `/api/setup`、健康检查等公开接口外**所有接口一律 403**（默认 `admin/123456` 无法绕过）。`reset.sh` 的流程：

1. 拉取固定版本镜像；停掉服务端；
2. 在 Postgres 里 `DROP DATABASE … WITH (FORCE)` 后重建，清空 `/data`（上传、导出文件），如启用 Redis 则 `FLUSHALL`；
3. 启动服务端，等待健康检查通过（迁移 + 种子数据：`admin/123456`、`demo/123456`）；
4. 确认镜像带演示保护（`/api/auth/options` 返回 `demo_accounts`），否则停止并报错；
5. 在容器内 `POST /api/setup`，携带 `.env` 里的 `SETUP_TOKEN`：把 `admin` 改为 `DEMO_ADMIN_USER` / `DEMO_ADMIN_PASSWORD`，站点名 `DEMO_SITE_NAME`，`keep_demo: true` 并以 `DEMO_USER_PASSWORD` 作为 `demo_password` 保留 `demo`（“普通用户”角色，只有仪表盘和个人中心）；
6. 用两个公开账号各登录一次，失败即退出非 0；
7. `docker compose up -d` 拉起全部服务（首次会启动 Caddy 并申请证书）。

首次运行时 Caddy 在第 7 步才启动，所以初始化窗口从未对外暴露；之后每晚重置时 Caddy 一直在，但没有 `SETUP_TOKEN` 谁也完成不了初始化。

打开 `https://demo.example.com`，登录页会显示：`演示账号（点击填入）： admin / <DEMO_ADMIN_PASSWORD>  demo / <DEMO_USER_PASSWORD>`。

### 4.8 每晚自动重置

```bash
sudo cp systemd/rusteck-demo-reset.service systemd/rusteck-demo-reset.timer /etc/systemd/system/
# 若不在 /opt/rusteck-demo，先改 service 里的 ExecStart 路径
sudo systemctl daemon-reload
sudo systemctl enable --now rusteck-demo-reset.timer
systemctl list-timers rusteck-demo-reset.timer   # 看下次触发时间
sudo systemctl start rusteck-demo-reset.service  # 立即手动跑一次
journalctl -u rusteck-demo-reset -n 50           # 看结果
```

不想用 systemd 也可以用 cron（`crontab -e`，用户需在 docker 组）：

```cron
0 4 * * * /opt/rusteck-demo/reset.sh >> /opt/rusteck-demo/reset.log 2>&1
```

重置期间（约半分钟）访问会看到“演示站正在每日重置”的 503 页面；已登录的会话全部失效。

### 4.9 验证

```bash
D=https://demo.example.com
curl -s $D/api/auth/options        # "demo":true 和 demo_accounts
TOKEN=$(curl -s -X POST -H 'Content-Type: application/json' \
  -d "{\"username\":\"demo\",\"password\":\"$DEMO_USER_PASSWORD\"}" $D/api/auth/login | sed -E 's/.*"token":"([^"]+)".*/\1/')
curl -s -X PUT -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d "{\"old_password\":\"$DEMO_USER_PASSWORD\",\"new_password\":\"something-else\"}" $D/api/auth/password
# → {"code":403,"msg":"disabled on the public demo (DEMO_MODE)"}
```

## 5. 升级

```bash
cd /opt/rusteck-demo
./update.sh 0.1.4      # 先 docker pull 验证 tag 存在，再改 .env 的 RUSTECK_VERSION（旧文件存为 .env.bak），然后重置
```

演示数据会被重置（反正每天都清）。部署文件本身有更新时（例如新的 `docker-compose.yml`），从仓库对应 tag 重新复制 `deploy/demo/` 里除 `.env` 以外的文件。

回滚：`./update.sh <旧版本>`。

## 6. 日志

```bash
cd /opt/rusteck-demo
docker compose logs -f admin        # 服务端
docker compose logs -f caddy        # 访问日志（JSON）、证书申请
docker compose logs --tail 100 postgres
docker compose ps                   # 健康状态
docker stats --no-stream            # 内存 / CPU
journalctl -u rusteck-demo-reset    # 每晚重置的记录
```

容器日志已限制为每个服务 3 × 10 MB。

## 7. 数据与备份

**不做备份。** 演示站的数据库和文件每天清空重建，不要在上面放任何需要保留的东西。建议在 README / 登录页附近说明“数据每天北京时间 04:00 重置，请勿填写真实信息；访问 IP 会记录在日志中，随重置一并清除”。

需要保留的只有 `/opt/rusteck-demo/.env`（自己留一份到密码管理器即可）。Caddy 证书在 `caddy-data` 卷里，重置不会清。

## 8. 资源占用（2 GB 机器）

| 服务 | `mem_limit` | 空闲实测 |
|------|-------------|----------|
| postgres | 512 MB（`shared_buffers=96MB`） | ~55 MB |
| admin | 384 MB | ~35 MB |
| caddy | 128 MB | ~15 MB |
| redis（可选） | 96 MB（`maxmemory 48mb`，`volatile-ttl`：先淘汰最快过期的键，验证码不会挤掉登录失败计数） | – |

单实例不需要 Redis；要试多实例共享状态时在 `.env` 里加 `COMPOSE_PROFILES=redis` 和 `REDIS_URL=redis://redis:6379/0`。

## 9. 故障排查

| 现象 | 检查 |
|------|------|
| 证书申请失败 | `dig` 是否指向本机；80/443 是否在 ufw 和云安全组放行；`docker compose logs caddy` |
| `reset.sh` 报 `POST /api/setup failed` | `SETUP_TOKEN` 是否与 `.env` 一致；`DEMO_ADMIN_PASSWORD` 是否满足规则；`docker compose logs admin` |
| `reset.sh` 报 `no DEMO_MODE guard` | `RUSTECK_VERSION` 太旧，换成包含演示保护的版本 |
| 所有人登录提示失败过多 | 访客 IP 都显示成同一个内网地址（多见于 IPv6 + Docker userland-proxy）：看 `docker compose logs caddy` 里的 `client_ip`；必要时只用 IPv4（删 AAAA 记录） |
| 内存不足被 OOM | `docker stats`；确认 swap 已开启 |

## 10. 下线

```bash
sudo systemctl disable --now rusteck-demo-reset.timer
cd /opt/rusteck-demo && docker compose down -v
```
