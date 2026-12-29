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

- `keyide-plugin-api` 18 passed；`keyide-plugin-signing` 3 passed；`keyide-plugin-sdk` 1 passed；`keyide-plugin-cli` 集成测试 12 passed（含 `migrate` 测试）。
- `keyide-platform` 定向测试 53 passed（canonical 13、wasm_host 1、contract 2、extension_host 回归、boundary 16；含远程 HTTP 仓库、Windows Job Object 受信任进程与全局并发限制）。
- 组合根 `canonical_plugin_tests` + `p2_2b_tests` + `p2_2c_tests` + `p2_2d_tests` 12 passed（含签名与仓库面板、后台 Wasm 命令取消按钮测试）。
- `cargo fmt --all -- --check` 通过；严格 Clippy（`-D warnings`）覆盖 `keyide-plugin-api`、`keyide-plugin-signing`、`keyide-plugin-sdk`、`keyide-plugin-cli`、`keyide-platform`、`keyide-ui`、`keyide` 通过；`python tools/i18n_check.py` 通过（overlay 231 keys）。
- 手工验证 `scaffold --wasm` 模板可离线构建为 `wasm32-wasip2` 并通过 `keyide-plugin pack` 打包。

## 跟进优化（P2.1，2026-12-29）

- 插件页「签名与仓库」面板：添加/移除受信任发布者公钥（持久化到 `trusted-publishers.json`），输入本地
  `index.json` 目录/路径或 HTTP(S) 仓库索引 URL 检查更新；升级按钮生成权限确认计划后走原有确认与回滚流程。
- 仓库支持远程 HTTP(S)：索引与 `.sig` 拉取（15s 超时、最多 3 次重定向、1 MiB/64 KiB 上限）、相对包 URL 解析、
  包下载 64 MiB 上限与 SHA-256/签名/清单元数据校验；本地与远程共用签名验证路径。
- 受信任进程 Windows 隔离改为 Job Object：`KILL_ON_JOB_CLOSE` 保证句柄关闭时清理进程树，停止/卸载使用
  `TerminateJobObject`（Job 不可用时回退 `taskkill /T /F`）；最小环境策略保留。
- Wasm 全局并发上限 4（单插件仍为 1 个在途命令），超限返回明确错误。
- `keyide-plugin migrate <legacy.json> -o <dir>`：将旧 Extension Host 静态清单转换为规范
  `trusted_process` 清单，复制包内相对入口，映射权限/贡献/依赖/激活，生成 `MIGRATION_NOTES.md`；
  对无法安全映射的网络/文件系统约束报错拒绝。

## 已知边界

- 仓库检查/升级为手动触发；尚无定时自动更新调度、市场 UI。
- 受信任发布者公钥管理位于插件页「签名与仓库」面板与 `trusted-publishers.json`，无独立密钥管理页。
- Wasm 执行仍有全局并发限制，但各命令运行在应用进程的独立工作线程中；独立 OS 进程隔离尚未实现。
- `keyide-plugin migrate` 仅处理静态清单；旧 JSON-RPC 动态握手/任意 UI API 仍需人工改写。
