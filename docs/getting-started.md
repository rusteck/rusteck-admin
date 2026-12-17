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
- Accounts: `admin` / `123456` (full), `demo` / `123456` (limited)

## C. Production (one binary)

```bash
cd web && pnpm build
cd ../server && cargo build --release
STATIC_DIR=../web/dist JWT_SECRET=… DATABASE_URL=… ./target/release/rusteck-server
```

Next: [plugin-5min.md](plugin-5min.md) · [directory.md](directory.md)
