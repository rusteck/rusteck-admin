# Repository layout

Chinese (more detail): [directory.zh-CN.md](directory.zh-CN.md)

**Single files at the repo root are normal** for open-source projects (README, LICENSE, Docker, contributing). Application code lives under `server/` and `web/`.

```text
rusteck-admin/
├── README*.md, LICENSE, CHANGELOG, CONTRIBUTING*, SECURITY
├── Dockerfile, docker-compose.yml, render.yaml, .github/
├── deploy/demo/          # public demo site (Compose + Caddy + nightly reset)
├── docs/                 # guides & screenshots
├── scripts/              # helpers (bench)
├── server/               # Rust API
│   └── src/{api,modules,plugins,entity,scope,…}
└── web/                  # React admin
    └── src/{pages,plugins,components,lib,…}
```

| Root file | Why it sits here |
|-----------|------------------|
| `README*` | GitHub landing page |
| `LICENSE` | Required at root |
| `SECURITY.md` / `CONTRIBUTING*` / `CHANGELOG.md` | Community conventions |
| `Dockerfile` / `docker-compose.yml` | One-command run |
| `render.yaml` | One-click Render deploy (Blueprint) |
| `deploy/demo/` | Public demo site on a VPS: [demo-site.md](demo-site.md) |
| `.github/` | CI, dependency audit, release image, issue templates |

Core admin features → `server/src/modules/`. Business plugins → `server/src/plugins/` (+ `web/src/pages/plugins/`).
