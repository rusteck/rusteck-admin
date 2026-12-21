# 参与贡献

感谢你一起把 **rusteck** 做成可靠的开源管理后台脚手架。

[English](CONTRIBUTING.md) | 简体中文

## 开始之前

1. 按 [README.zh-CN.md](README.zh-CN.md) 快速开始在本地跑起来（Docker，或 Compose + `cargo` / `pnpm`）。
2. 浏览 [业务模块教程](docs/business-module.zh-CN.md)——这是推荐的扩展路径。
3. 提 Issue 前先搜一下是否已有相同问题。

## 本地开发

```bash
docker compose up -d
cd server && cp .env.example .env && cargo run
cd web && pnpm install && pnpm dev
```

提交前请跑通（与 CI 一致）：

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd web && pnpm lint && pnpm test && pnpm build && pnpm check:dist
# 依赖审计（Audit 工作流）：需先安装 cargo-deny
cd server && cargo deny check && cd ../web && pnpm audit --prod --audit-level high
```

## 怎么扩展功能

| 目标 | 优先做法 |
|------|----------|
| 新**业务**功能 | `server/src/plugins/<name>/` + `web/src/pages/plugins/<name>/`，或用代码生成器 |
| 新**核心**管理能力 | `server/src/modules/<name>/` 竖切（`dto` + `service` + 薄 `api`），租户/数据权限走 `crate::scope::*` |
| 只改界面 | `web/src/pages/…`，菜单在界面或 seed 里登记 |

Handler 保持薄，规则放 `service`。有 `scope` 辅助时不要手写散落的 `tenant_id` 过滤。

## Pull Request

- 一个 PR 只做一件事；提交信息用 Conventional Commits（`feat:` / `fix:` / `docs:` / `refactor:` …）。
- 用户可见行为有变时，同步改文档和中英文案。
- 不要提交密钥、`server/.env` 或大二进制。
- OIDC、审批流等大块能力优先做成**插件**或明确可选模块，核心保持精简。

## 安全

漏洞请尽量私下报告（见 [SECURITY.md](SECURITY.md)），不要在公开 Issue 里贴利用细节。
