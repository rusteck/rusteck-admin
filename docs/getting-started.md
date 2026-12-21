# Getting started

Chinese: [getting-started.zh-CN.md](getting-started.zh-CN.md)

## A. Docker demo (try the UI first)

```bash
git clone https://github.com/rusteck/rusteck-admin.git
cd rusteck-admin
docker compose --profile demo up --build
```

Open http://localhost:8080. Read the setup token from:

```bash
docker compose logs admin | grep setup
```

Complete the wizard, then sign in.

## B. Local development

```bash
docker compose up -d
cd server && cp .env.example .env && cargo run
cd web && pnpm install && pnpm dev
```

- UI: http://localhost:5173  
- API / Swagger: http://localhost:8080/swagger-ui  
- Accounts: the first start opens the setup wizard (token in the server log), which replaces the default `admin` / `123456` with the administrator name and password you choose; `demo` (limited) stays only if you keep it there, with a new password you set in the wizard

## C. Production (one binary)

```bash
cd web && pnpm build                # first: the release build embeds web/dist
cd ../server && cargo build --release
JWT_SECRET=… DATABASE_URL=… ./target/release/rusteck-server
```

The front end is compiled into the binary, so that one file is all you deploy and `STATIC_DIR` is not needed; set it only to serve another build from disk instead. See [README · Production](../README.md#33-production).

## D. Deploy to Render

[![Deploy to Render](https://render.com/images/deploy-to-render-button.svg)](https://render.com/deploy?repo=https://github.com/rusteck/rusteck-admin)

The button reads [`render.yaml`](../render.yaml) and creates:

- **rusteck-admin**, a free web service running `ghcr.io/rusteck/rusteck-admin:latest`, health-checked on `/api/healthz`
- **rusteck-db**, a free PostgreSQL whose connection string becomes `DATABASE_URL`
- `JWT_SECRET` and `SETUP_TOKEN`, random values Render generates once

When the deploy is live, open the service URL. The setup wizard asks for the setup token: copy `SETUP_TOKEN` from the service's **Environment** tab in the Render dashboard (the log also prints `/setup?token=…`).

The token you type must be exactly the value of `SETUP_TOKEN` (a long random string, not a password you choose); anything else gets *wrong setup token*. To use your own value instead, edit `SETUP_TOKEN` on the **Environment** tab and pick **Save and deploy**: **Save only** does not reach the running service until its next deploy. The token is read at start and never stored, so the new value works as soon as the deploy is live.

The free plan is for trying it out:

| Limit | What it means |
|-------|---------------|
| Free PostgreSQL expires **30 days** after creation | Upgrade the database plan, or point `DATABASE_URL` at another Postgres, before then, or the data is gone |
| Free web services **sleep after 15 idle minutes** | The next request waits for a cold start (up to about a minute) |
| **No persistent disk** | Files uploaded to local storage (`UPLOAD_DIR`) disappear on every restart or deploy; set `STORAGE=s3` and the `S3_*` variables to keep them |

The Blueprint runs the published image rather than compiling the Rust server on Render's builders (slow and memory-hungry). A fork with its own code changes can build from source instead: in `render.yaml` replace `runtime: image` and `image:` with `runtime: docker` and `dockerfilePath: ./Dockerfile`.

## E. Docker image (GHCR)

Every release tag `vX.Y.Z` publishes `ghcr.io/rusteck/rusteck-admin` for linux/amd64 and linux/arm64, tagged `X.Y.Z`, `X.Y`, `latest` (not for pre-releases) and `sha-<commit>`. By default it uses SQLite in the `/data` volume:

```bash
docker run -d --name rusteck -p 8080:8080 -v rusteck-data:/data \
  -e JWT_SECRET="$(openssl rand -hex 32)" \
  ghcr.io/rusteck/rusteck-admin:0.1
docker logs rusteck 2>&1 | grep setup
```

Pass `-e DATABASE_URL=postgres://…` (or `mysql://…`) to use a database server. With Compose, use the image instead of building it:

```yaml
services:
  app:
    image: ghcr.io/rusteck/rusteck-admin:0.1
    ports: ["8080:8080"]
    environment:
      JWT_SECRET: ${JWT_SECRET:?set a long random value}
      DATABASE_URL: postgres://rusteck:rusteck@postgres:5432/rusteck
    depends_on:
      postgres:
        condition: service_healthy
    volumes:
      - rusteck-data:/data
```

(Add this service to the repository's `docker-compose.yml`, which already defines `postgres` and the `rusteck-data` volume, then `docker compose up -d app`.)

Next: [plugin-5min.md](plugin-5min.md) · [directory.md](directory.md)
