# Contributing

Thanks for helping make **rusteck** a solid open-source admin scaffold.

English | [简体中文](CONTRIBUTING.zh-CN.md)

## Before you start

1. Read the [README](README.md) quick start and run the app locally (Docker or Compose + `cargo` / `pnpm`).
2. Skim [docs/business-module.md](docs/business-module.md) — that is the intended extension path.
3. Search [issues](https://github.com/rusteck/rusteck-admin/issues) before opening a duplicate.

## Development

```bash
docker compose up -d
cd server && cp .env.example .env && cargo run
cd web && pnpm install && pnpm dev
```

Checks (same as CI):

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd web && pnpm lint && pnpm test && pnpm build && pnpm check:dist
# dependency audit (the Audit workflow): needs cargo-deny installed
cd server && cargo deny check && cd ../web && pnpm audit --prod --audit-level high
```

## How to extend the product

| Goal | Prefer |
|------|--------|
| New **business** feature | Plugin under `server/src/plugins/<name>/` + `web/src/pages/plugins/<name>/`, or the code generator |
| New **core** admin feature | Vertical slice in `server/src/modules/<name>/` (`dto` + `service` + thin `api`), use `crate::scope::*` for tenant / data scope |
| UI only | Page under `web/src/pages/…`, register menu in the UI or seed |

Keep handlers thin. Put rules in `service`. Do not sprinkle `tenant_id` filters by hand when `scope` helpers exist.

## Pull requests

- One concern per PR; Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, …).
- Update docs / i18n when you change user-visible behaviour.
- Do not commit secrets, `server/.env`, or large binaries.
- Optional big features (OIDC, workflow engines, …) should land as **plugins** or clearly gated modules — keep the core lean.

## Security

Report vulnerabilities privately if possible (see [SECURITY.md](SECURITY.md)); do not open a public issue with exploit details.
