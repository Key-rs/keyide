# Phase 2 验收记录：运行时加固、SDK 与分发

- 状态：已完成（2026-12-29）
- 前置：[phase-1-acceptance.md](phase-1-acceptance.md)

## 交付表

| 编号 | 能力 | 实现与验收 |
| --- | --- | --- |
| P2-1 | 包完整性锁定 | 安装时对包目录逐文件计算 SHA-256 与聚合摘要，写入 `state.json` v2；加载、贡献装配、命令执行与受信任进程启动前重验；篡改/新增/缺失文件进入 `blocked`/`Failed`。v1 状态在首次加载时建立基线并迁移到 v2。 |
| P2-1 | Wasm 后台执行与取消 | `spawn_command` 在独立工作线程执行组件；`poll_background` 回收日志/结果；同插件单命令并发上限；取消通过 wasmtime epoch 中断（5ms 回调检查）；fuel/内存/实例限制保留。无限循环与取消均有平台测试。 |
| P2-1 | 受信任进程加固 | 去除父进程环境继承，仅保留最小系统环境与清单 `env`；Windows 停止/卸载使用 `taskkill /T /F` 清理进程树；stdout/stderr 仍进入日志。 |
| P2-2 | 官方 SDK | 新增 `foundation/plugin-sdk`（`keyide-plugin-sdk`）：WIT 绑定、`Plugin` trait、`export_plugin!`、`log`/`read_file`/`http_get`；示例 guest 改用 SDK 并重建 fixture。 |
| P2-2 | 可构建脚手架 | `keyide-plugin scaffold --wasm` 生成 `Cargo.toml`、`src/lib.rs`、随附 `sdk/` 与 WIT；离线 `cargo build --target wasm32-wasip2` 后复制 `plugin.wasm` 即可打包；CLI 测试覆盖文件结构。 |
| P2-3 | 语言服务/调试适配器 | 规范清单的 `./` 相对 server/debugAdapter 入口解析到已安装包目录绝对路径；清单校验强制匹配 `process` 权限；测试覆盖绝对路径与扩展点注册。 |
| P2-4 | 签名与仓库 | 新增 `foundation/plugin-signing`（Ed25519 + SHA-256）；CLI 新增 `keygen`/`sign`/`verify`/`repo`；`.keyplugin.sig` 侧车签名、`index.json` + `index.json.sig` 仓库索引；管理器支持受信任发布者、签名包验证、仓库更新检查与 `prepare_repository_install` 升级计划（权限确认与回滚沿用 Phase 1）；插件页签名确认行与失败回滚可见。 |
| P2-5 | 目录统一与迁移 | `ExtensionHostService::unified_catalog` 合并规范插件（去重时规范插件优先），插件页移除手工拼接；新增 `migration.md` 说明旧 JSON-RPC 迁移路径与边界。 |

## 验证记录（2026-12-29）

- `keyide-plugin-api` 18 passed；`keyide-plugin-signing` 3 passed；`keyide-plugin-sdk` 1 passed；`keyide-plugin-cli` 集成测试 10 passed。
- `keyide-platform` 定向测试 51 passed（canonical 11、wasm_host 1、contract 2、extension_host 回归 + boundary 16）。
- 组合根 `canonical_plugin_tests` + `p2_2b_tests` + `p2_2c_tests` + `p2_2d_tests` 11 passed（含后台 Wasm 命令的 UI 取消按钮测试）。
- `cargo fmt --all -- --check` 通过；严格 Clippy（`-D warnings`）覆盖 `keyide-plugin-api`、`keyide-plugin-signing`、`keyide-plugin-sdk`、`keyide-plugin-cli`、`keyide-platform`、`keyide-ui`、`keyide` 通过；`python tools/i18n_check.py` 通过（overlay 215 keys）。
- 手工验证 `scaffold --wasm` 模板可离线构建为 `wasm32-wasip2` 并通过 `keyide-plugin pack` 打包。

## 已知边界

- 仓库目前仅支持本地目录/索引文件；尚未实现远程 HTTP 仓库拉取、定时自动更新检查与市场 UI。
- 受信任发布者公钥通过 `CanonicalPluginManager::add_trusted_publisher`/`trusted-publishers.json` 管理，尚无专门设置页。
- Wasm 执行是一插件单任务后台线程；尚无跨插件全局并发配额或独立 OS 进程隔离。
- 旧 JSON-RPC Extension Host 迁移需人工按 `migration.md` 改写，未提供自动转换工具。
