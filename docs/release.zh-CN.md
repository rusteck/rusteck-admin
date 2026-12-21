# 开源发布清单（v0.1）

面向「给别人用」的发布检查，而不是再堆功能。

## 发布前

- [ ] CI 全绿（`main` / PR）
- [ ] `CHANGELOG.md` 写好本版要点
- [ ] `README` / `README.zh-CN` 快速开始可复制即跑
- [ ] Docker：`docker build -t rusteck-admin .` 后 `docker run` 能进初始化向导
- [ ] Compose demo：`docker compose --profile demo up --build`（如已配置）
- [ ] 默认安全：生产说明强调 `JWT_SECRET`；`CODEGEN_ROOT` 仅开发
- [ ] `CONTRIBUTING` / `SECURITY` / Issue · PR 模板齐全
- [ ] 截图与演示账号说明不过期（`admin` / `demo` 或向导）
  - 界面有变化时重拍 `docs/screenshots/`（15 页 × 中英 = 30 张）：先 `cd web && pnpm build`，用新库起服务（`cd server && DATABASE_URL='sqlite:///tmp/rusteck-shots.db?mode=rwc' STATIC_DIR=../web/dist SETUP_TOKEN=screenshots CODEGEN_ROOT=/srv/rusteck cargo run --release`），再 `cd web && pnpm screenshots`（脚本 `web/scripts/screenshots.mjs`：完成初始化向导、灌入 example.com 演示数据，用本机 Google Chrome 按 1440×900 @2x 拍；不开 `DEMO_MODE`，登录页即自部署时的样子）；最后 `oxipng -o max --strip safe docs/screenshots/*.png` 无损压缩

## 打标签

```bash
git checkout main
git pull
# 确认版本号：server/Cargo.toml、web/package.json、CHANGELOG
git tag -a v0.1.0 -m "v0.1.0"
git push origin v0.1.0
```

在 GitHub 用该 tag 建 Release，粘贴 `CHANGELOG` 对应章节。

## 发布后

- [ ] 确认 GHCR 镜像已推送：Actions 里 **Release image** 对该 tag 的运行全绿；`docker buildx imagetools inspect ghcr.io/rusteck/rusteck-admin:<X.Y.Z>` 同时列出 `linux/amd64` 与 `linux/arm64`，`X.Y` 与（非预发布时）`latest` 指向同一 digest；匿名 `docker pull` 成功（包为 public）
  - tag 推送（含 `gh release create` 新建的 tag）会自动触发；没触发或失败时，在 Actions → Release image → Run workflow（分支 `main`）填入该 tag 重跑
- [ ] Render 按钮可用：`render.yaml` 拉的是 `:latest`，新版本发布后点一次 Deploy to Render（或在已有服务上 Manual Deploy）能进入初始化向导
- [ ]（可选）挂演示站：`DEMO_MODE=true`，定期清库
- [ ] Discussions / 文档站点（若有）
- [ ] 用 `scripts/bench.sh` 在发布机跑一轮，结果记入 `docs/benchmark.md` 或 Issue

## 演示站建议环境变量

完整方案（Compose + Caddy + 每晚重置）见 [demo-site.zh-CN.md](demo-site.zh-CN.md) 与 `deploy/demo/`；发版后把 `deploy/demo/.env` 的 `RUSTECK_VERSION` 改到新版本（`./update.sh <X.Y.Z>`）。

```bash
DEMO_MODE=true                 # 拦截改公开账号、系统设置、上传、API token、邮件 / AI 等写操作
DEMO_ACCOUNTS=admin:<公开密码>,demo:<demo 公开密码>   # 登录页展示，且这些账号不能被改密 / 删除
JWT_SECRET=<长随机>
DATABASE_URL=postgres://…
SETUP_TOKEN=<仅运维可知，reset.sh 用它自动完成初始化>
MAX_LOGIN_FAILURES=0           # 公开账号不按用户名锁定（仍按 IP 限制）
# 不要设置 CODEGEN_ROOT、SMTP_*、ANTHROPIC_API_KEY / OPENAI_API_KEY
```
