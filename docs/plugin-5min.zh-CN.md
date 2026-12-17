# 5 分钟：加一个业务插件

完整版见 [业务模块教程](business-module.zh-CN.md)。这里只记最短路径。

## 1. 生成

```bash
cd server && CODEGEN_ROOT=.. cargo run
```

打开 **编程辅助 → 代码生成器**，填名称（如 `loan`）和字段 → **生成到项目**。

得到：

- `server/src/plugins/<name>/{mod,api,dto,service,entity}.rs`
- `web/src/pages/plugins/<name>/index.tsx`
- 自动登记进 `server/src/plugins/mod.rs`

## 2. 重启后端

```bash
cargo run
```

用管理员登录，在 **角色** 里勾选新菜单和 API。

## 3. 自定义规则

在 `service.rs` 里写业务（归还、审批状态等），`api.rs` 只做路由；租户用 `crate::scope::tenant`。

需要后台任务或通知时，按完整教程第 3 节注册 `queue::Task` / `notify`。

## 原则

- **业务** → 插件；**所有安装都要有的能力** → `server/src/modules/`
- 列表/读写的可见性走 `scope`，不要复制粘贴 `tenant_id` 过滤
