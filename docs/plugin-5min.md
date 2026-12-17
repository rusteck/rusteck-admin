# Add a business plugin in 5 minutes

Full walkthrough: [business-module.md](business-module.md). Chinese: [plugin-5min.zh-CN.md](plugin-5min.zh-CN.md).

## 1. Generate

```bash
cd server && CODEGEN_ROOT=.. cargo run
```

Open **Codegen**, fill a name (e.g. `loan`) and fields → **Write to project**.

You get:

- `server/src/plugins/<name>/{mod,api,dto,service,entity}.rs`
- `web/src/pages/plugins/<name>/index.tsx`
- registration in `server/src/plugins/mod.rs`

## 2. Restart the server

```bash
cargo run
```

Sign in as admin and grant the new menus / APIs on a role.

## 3. Custom rules

Put domain logic in `service.rs`; keep `api.rs` thin. Use `crate::scope::tenant` for tenancy.

## Rule of thumb

- **Business** → plugin  
- **Every install needs it** → `server/src/modules/`  
- Visibility → `scope` helpers, not copy-pasted `tenant_id` filters  
