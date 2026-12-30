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
- `keyide-platform` 定向测试 53 passed（canonical 13、wasm_host 1、contract 2、extension_host 回归、boundary 16；含远程 HTTP 仓库、配置仓库刷新缓存、Windows Job Object 受信任进程与全局并发限制）。
- 组合根 `canonical_plugin_tests` + `p2_2b_tests` + `p2_2c_tests` + `p2_2d_tests` 12 passed（含异步仓库面板、后台 Wasm 命令取消按钮测试）。
- `cargo fmt --all -- --check` 通过；严格 Clippy（`-D warnings`）覆盖 `keyide-plugin-api`、`keyide-plugin-signing`、`keyide-plugin-sdk`、`keyide-plugin-cli`、`keyide-platform`、`keyide-ui`、`keyide` 通过；`python tools/i18n_check.py` 通过（overlay 239 keys）。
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


## 跟进优化（P2.2，2026-12-29）

- 仓库检查与升级包下载移出 UI 线程：`RepositoryClient` 只包含可发送的密钥/缓存路径快照，UI 用后台线程 + GPUI
  定时轮询结果，面板显示「正在检查更新… / 正在下载并校验安装包…」和禁用重复任务提示。
- 已检查成功的仓库保存到 `repositories.json`；应用启动时 `start_background_update_check` 在后台刷新已配置仓库，
  合并去重后的可用更新摘要写入 `updates.json`；插件页打开时展示缓存更新，并可按来源执行升级确认流程。
- 设置页可移除已配置仓库；仓库检查错误写入 `updates.json` 的 `errors` 供诊断（UI 显示最近一次操作结果）。
- 回归：远程 HTTP 仓库测试覆盖更新检查、配置仓库同步刷新、缓存读取与移除仓库；UI 测试覆盖异步仓库错误结果轮询。

## 跟进优化（P2.3，2026-12-29）

- **Wasm 工作进程隔离**：新增 `keyide-plugin-worker` 可执行目标与 `wasm_worker.rs` 协议；父进程为每个插件维护
  可复用的工作子进程，通过带随机令牌的 127.0.0.1 回环 TCP + 长度前缀 JSON 帧通信；工作进程只运行组件，
  文件读取/HTTP/日志全部代理回父进程，由父进程按清单权限逐请求裁决。子进程内保留 Wasmtime fuel/内存/实例限制与
  编译缓存；取消命令直接终止并回收子进程，下一条命令重新拉起；工作进程崩溃/握手失败只标记当前插件 `Failed`。
  停止、禁用、卸载、升级插件会回收工作进程；调试构建找不到 worker 可执行文件时保留进程内回退并记录警告，
  发布构建 fail closed；Windows 打包脚本与 NSIS 安装器新增携带 `keyide-plugin-worker.exe`。
- **仓库小修**：移除仓库时同步修剪 `updates.json` 中该来源的更新与错误并递增更新缓存版本；插件页打开管理面板后
  监听版本变化自动刷新缓存更新/错误；扫描缓存的错误显示到管理面板；仓库包缓存限制 128 MiB、安装升级/卸载后
  清理对应插件缓存，并避免相似插件 id 的前缀误删。
- **测试**：新增 `platform/tests/wasm_worker_process.rs` 集成测试，使用 Cargo 构建的真实 `keyide-plugin-worker`
  验证权限代理、fuel 限额、取消回收与重新拉起；canonical 远程仓库测试补充缓存清理与缓存版本断言。
- **P2.3 验证（2026-12-30）**：`keyide-plugin-api` 18、`keyide-plugin-signing` 3、`keyide-plugin-sdk` 1、`keyide-plugin-cli` 12 passed；`keyide-platform` 定向 lib 测试 53 passed，新增 `wasm_worker_process` 集成测试 1 passed（真实 worker 子进程）；组合根定向 12 passed；`cargo fmt --all -- --check`、严格 Clippy（`-D warnings`，含 `keyide-plugin-worker` bin 与集成测试）与 `python tools/i18n_check.py`（overlay 239 keys）通过。Windows 打包脚本/NSIS 已加入 worker 文件，未在本轮重新执行 `makensis` 安装包构建。

## 跟进优化（P2.3.1，2026-12-30）

- **Wasm worker 收尾**：空闲超时（默认 60s，`KEYIDE_WASM_WORKER_IDLE_MS` 可调）自动回收子进程，最多保留 8 个空闲
  worker；取消命令后工作线程快速返回，HTTP 父进程代理改为可取消等待（20ms 轮询）；worker 侧日志发送上限 512 条；
  worker 被外部终止时通过 `try_wait` 检测并在下一条命令重新拉起。
- **仓库缓存小修**：移除仓库修剪缓存更新/错误并递增版本；插件页管理面板打开即监听版本刷新；缓存错误显示；仓库包
  缓存 128 MiB 上限与安装/升级/卸载清理；相似插件 id 前缀不误删。
- **集成测试**：`platform/tests/wasm_worker_process.rs` 覆盖真实 worker 子进程权限代理、fuel、取消回收、外部
  `taskkill` 终止后重新拉起、空闲超时回收、持久化日志/审计与权限拒绝审计。
- **验证**：开发构建 worker 集成测试 1 passed（6.2s）；`cargo build --release -p keyide-platform --bin keyide-plugin-worker`
  通过（release worker 生成于 `target/release/keyide-plugin-worker.exe`）；`package-windows.ps1` PowerShell 语法解析通过；
  `makensis` 在本机不可用，未实际生成 NSIS 安装包。

## 跟进优化（P3，2026-12-30）

- **P3-1 周期更新与 UX**：`start_repository_scheduler` 启动后立即刷新并按间隔（默认 15 分钟，
  `KEYIDE_PLUGIN_REFRESH_INTERVAL_SECS` 可配）周期检查；共享刷新互斥锁避免与手动检查重叠；全部仓库失败时
  指数退避（上限 4×间隔）；`stop_repository_scheduler`/`Inner` drop 通过原子标志退出。插件详情列表显示
  `Update X available` 更新徽标；插件页初始化即监听更新缓存版本自动刷新。
- **P3-2 审计/持久化日志/存储清理**：`audit.log` 追加 JSONL 审计记录（4 MiB 轮转），覆盖安装/升级/卸载、启停、
  发布者添加/轮换/吊销、仓库增删/检查失败、Wasm worker 启动/取消/权限拒绝、受信任进程启停、插件数据清理、存储清理、
  旧清单迁移与官方市场添加；插件日志持久化到 `logs/<id>.log`（1 MiB 轮转）；插件详情提供清理数据/导出日志，
  管理面板提供清理存储/导出审计日志；`cleanup_storage` 清理 `.staging-*`/`.backup-*`、孤儿 cache 与仓库缓存超限。
- **P3-3 旧 Extension Host 收口**：弃用窗口至 **2027-06-30**；设置页「签名与仓库」列出 `config/plugins` 与
  `config/extensions` 下旧清单及状态（待迁移/已生成迁移包/已安装规范插件/解析错误）并提供生成迁移包向导，
  固定提示动态 JSON-RPC/UI API 无法自动迁移；转换实现移入共享 crate `foundation/plugin-migrate`
  （`keyide-plugin-migrate`），CLI `migrate` 与平台向导共用。
- **P3-4 发布者与官方市场**：受信任发布者文件升级为 schema v2（每个发布者多个活跃公钥 + 吊销列表，兼容 v1 读取）；
  新增轮换（追加新公钥重叠）与吊销 API/UI；`RepositoryClient` 支持多公钥校验与仓库目录浏览；插件页可浏览仓库
  目录并触发安装/升级。新建公开 GitHub 市场仓库
  <https://github.com/Key-rs/keyide-plugin-marketplace>（签名 `index.json`/`index.json.sig` + 示例
  `com.keyide.marketplace.todo-0.1.0.keyplugin` 及签名），固定信任根公钥随平台常量提供，插件页「添加官方市场」
  可一键写入信任发布者与仓库 URL。私钥仅保存在本地 `.scratch/marketplace/keys/private.key`（未提交、未推送到仓库）。
- **验证**：`keyide-plugin-api` 18、`keyide-plugin-signing` 3、`keyide-plugin-sdk` 1、`keyide-plugin-cli` 12 passed；
  `keyide-platform` 定向 lib 测试 56 passed（canonical 16，含周期调度启动/停止、发布者轮换/吊销、官方市场、旧清单向导、
  审计/清理）；`wasm_worker_process` 集成测试 1 passed；组合根定向 12 passed；`cargo fmt --all -- --check`、严格 Clippy
  （`-D warnings`，含新 crate `keyide-plugin-migrate`）与 `python tools/i18n_check.py`（overlay 268 keys）通过；
  `https://raw.githubusercontent.com/Key-rs/keyide-plugin-marketplace/main/index.json` 与示例包可公开读取。
- 已知边界：旧 Extension Host 兼容链路在弃用窗口内保留，动态 JSON-RPC/UI API 仍需人工改写；本机无 `makensis`
  未生成安装包；私钥需由维护者离线保存以发布后续市场版本。

## 跟进优化（P4，2026-12-30）

- **P4-1 Secrets API 与沙箱设计**：`plugin-api` 新增 `secrets` 权限（必须声明非空 `keys` 白名单），WIT/SDK
  新增 `get-secret`/`set-secret`/`delete-secret`，父进程通过 `DirectHostBridge` 调用应用 `CredentialStore`
  （service `keyide.plugin.secret.<plugin-id>`，单值 16 KiB，未授权返回 `permission denied`）；宿主不记录明文，
  读写/删除与拒绝写审计日志。管理面板新增插件密钥保存/轮换/删除入口（按已授权键）。新增
  `docs/plugins/adr-002-trusted-process-sandbox.md`：保留 `trusted_process` 非沙箱语义，Phase 5 新增
  `sandboxed_process`（Windows AppContainer/受限令牌），禁止静默降级。
- **P4-2 市场运营与发布链路**：CLI 新增 `publish <plugin-dir> --key-file <file> --repository <dir>`（打包+签名+
  重建签名索引）；官方市场仓库新增第二插件 `com.keyide.marketplace.notes` 与 `com.keyide.marketplace.todo`
  0.2.0 升级包，加入 Node 校验脚本 `scripts/verify-index.mjs` 与 GitHub Actions `validate-marketplace`；
  插件页仓库目录支持按页面搜索框过滤、展示多版本并触发安装/升级。市场仓库已推送为公开仓库，索引/包原始 URL 可访问。
- **P4-3 可观测性/设置/诊断**：管理面板新增审计日志筛选查看（最近 12 条）、自动检查间隔输入并持久化到
  `repositories.json`（0 关闭，5..=86400 秒，运行中调整会重起调度）、插件密钥管理；插件详情卡显示最近持久日志；
  日志/审计大小上限与保留天数支持环境变量 `KEYIDE_PLUGIN_LOG_MAX_BYTES`/`KEYIDE_PLUGIN_AUDIT_MAX_BYTES`/
  `KEYIDE_PLUGIN_RETENTION_DAYS`；`cleanup_storage` 清理超期导出与轮转日志；诊断包新增 `canonical_plugins`
  快照（调度状态、审计尾行、各插件日志大小/近期条数）。
- **P4-4 旧 Extension Host 使用提示**：旧插件详情卡显示弃用/移除日期提示（2027-06-30）；迁移向导与 CLI 共用
  `keyide-plugin-migrate` 的回归保持通过。
- **P4-0 验收**：`keyide-plugin-api` 18 passed、`keyide-plugin-signing` 3、`keyide-plugin-sdk` 1、
  `keyide-plugin-cli` 13 passed；`keyide-platform` 定向 lib 57 passed（canonical 17 + wasm_host 1 + contract 2 +
  extension_host 回归 + boundary 16）+ `wasm_worker_process` 集成 1 passed + `extension_host_process` 3 passed；
  全 workspace `keyide-platform` lib 468 passed / 5 ignored；组合根定向 12 passed；`cargo fmt --all -- --check`、
  严格 Clippy（`-D warnings`）与 `python tools/i18n_check.py`（overlay 284 keys）、`settings_placeholder_scan.py`
  （0 unreviewed / 4 reviewed）通过。`cargo test --workspace --no-fail-fast` 发现 10 条既有失败
  （`keyide` 587 passed / 9 failed：LSP diagnostics、VCS Restricted Mode、action popup/carrier、minimal product panel count、
  p2_3 updater feed、workspace home item；`keyide-ui` 249 passed / 1 failed：`boundary_tests` 依赖清单包含 `futures`），
  均不在本轮改动模块；本轮定向测试全部通过。Release 构建通过：
  `cargo build --release -p keyide -p keyide-updater -p keyide-platform --bin keyide --bin keyide-updater --bin keyide-plugin-worker`
  生成 `target/release/keyide.exe`、`keyide-updater.exe`、`keyide-plugin-worker.exe`；`package-windows.ps1` PowerShell
  语法解析通过；本机无 `makensis`，未生成 NSIS 安装包。官方市场仓库 `scripts/verify-index.mjs` 本地校验通过
  （3 个包条目 / 2 个插件），raw 索引与包 URL 返回 200。

## Phase 5（2026-12-30）

- **P5-1 契约、打包与 UI**：`plugin-api` 新增独立运行模型 `PluginRuntime::SandboxedProcess` 及 JSON Schema
  `sandboxed_process` 分支；校验要求 `runtime.program` 为包内 `./`/`.\` 相对路径、声明精确匹配的 `process`
  权限，并拒绝 `filesystem`/`network`/`secrets` 权限声明；包资产校验要求该程序存在于包内。新增
  `docs/plugins/examples/sandboxed-process.json` 并与 Rust 校验器/JSON Schema/CLI 示例校验交叉验证；
  CLI 摘要与插件页运行类型标签支持 `sandboxed_process`，安装确认卡与插件详情卡显示 AppContainer 默认拒绝提示。
- **P5-2 Windows AppContainer 沙箱运行时**：`platform/src/extension_host/canonical/sandboxed.rs` 创建/派生
  AppContainer profile SID，使用句柄 `GetSecurityInfo` + `SetFileSecurityW` 仅对插件包目录递归授予 AppContainer
  SID 只读/执行 ACL（不修改用户父目录 ACL）；`CreateProcessW` 使用 `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`
  零能力 + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 最小标准句柄列表；环境变量仅最小系统白名单（含 Windows 创建所需
  `LOCALAPPDATA`）与清单 `env`，不继承父进程敏感变量；Job Object 设置
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `ActiveProcessLimit = 1` 拒绝子进程并在停止/关闭时清理。非 Windows
  明确拒绝而不回退 `trusted_process`；管理器统一进程句柄并区分受信任/沙箱日志与审计事件
  （`sandboxed_process_started`/`stopped`/`exited`/`failed`）。
- **P5-3 集成验证**：`platform/tests/sandboxed_process.rs` 使用真实 fixture 二进制在 Windows AppContainer 中验证
 清单 env 可见、父进程 `KEYIDE_PARENT_SECRET` 不泄漏、包外文件读/写与包内写入被拒绝、子进程被 Job Object 拒绝（错误 1816）、
 输出捕获与退出码 0、审计记录 `sandboxed_process_started`。fixture 以包内携带 MSVC 运行库 DLL 的方式验证
  AppContainer 可加载包内运行库；真实插件建议静态链接 CRT 或在包内携带运行库。
- **P5-0 验收**：`keyide-plugin-api` 20 passed、`keyide-plugin-signing` 3、`keyide-plugin-sdk` 1、
  `keyide-plugin-cli` 13 passed；`keyide-platform` 定向 lib `extension_host::` 74 passed + `boundary_tests` 16 passed、
  集成 `sandboxed_process` 1 passed、`extension_host_process` 3 passed；组合根 `consent_shows` UI 2 passed
  （新增 sandboxed 提示 + 既有 trusted 非沙箱警告）；`cargo fmt --all -- --check`、严格 Clippy（`-D warnings`，
  `keyide-plugin-api`/`keyide-plugin-cli`/`keyide-platform`/`keyide-ui`/`keyide` all-targets）、
 `python tools/i18n_check.py`（overlay 285 keys）与 `python tools/settings_placeholder_scan.py`
 （0 unreviewed / 4 reviewed）通过；`cargo build --release --offline -j 2 -p keyide -p keyide-updater -p keyide-platform
 --bin keyide --bin keyide-updater --bin keyide-plugin-worker` 通过，生成 `target/release/keyide.exe`、
 `keyide-updater.exe`、`keyide-plugin-worker.exe`。未重跑全 workspace 测试；P4 记录的 10 条既有失败（`keyide` 9 条 +
 `keyide-ui` `futures` 依赖白名单 1 条）均为改动外模块，本轮定向测试全部通过。
- **P5 已知边界**：`sandboxed_process` 当前不提供文件系统/网络/凭据能力代理（清单拒绝对应权限）；Linux/macOS
  沙箱实现留待后续 ADR；AppContainer profile 隔离存储由 Windows 管理；本机无 `makensis`，未生成 NSIS 安装包。

## Phase 6（2026-12-30）

- **P6-1 契约与文档**：`sandboxed_process` 允许声明只读 `filesystem`（`write: true` 校验拒绝）、`network` 与
  `secrets`，仍要求匹配 `process` 权限；新增 `keyide_plugin_api::native_broker` v1（长度前缀 JSON、请求/响应/
  错误码与帧上限）。新增示例 `docs/plugins/examples/sandboxed-process-capabilities.json` 与协议文档
  `docs/plugins/native-broker-v1.md`，同步更新 ADR、清单规范、安全模型与插件页沙箱提示。
- **P6-2 宿主能力代理**：`platform/src/extension_host/canonical/sandbox_broker.rs` 复用 `DirectHostBridge` 的
  权限实现，为 `sandboxed_process` 启用 `sandbox_*` 审计前缀、HTTPS-only 网络与错误码映射；`sandboxed.rs` 在
  最小 `HANDLE_LIST` 中增加两条继承匿名管道（请求/响应句柄经环境变量提供），代理线程随进程停止/退出/禁用/
  卸载/升级回收；`canonical/mod.rs` 传递可信项目根、项目根变化时重启沙箱进程，并新增
  `stop_sandboxed_processes_for_root`；UI 工作区信任撤销时调用该清理入口。成功读取/HTTPS 请求与 secrets 操作
  写入审计，拒绝与协议错误同样记录且不写明文。
- **P6-3 验证**：`keyide-plugin-api` 21 passed；`keyide-plugin-cli` 13 passed；`keyide-platform`
  `extension_host::` 76 passed + 真实 Windows 集成 `sandboxed_process` 3 passed（P5 默认拒绝、P6 工作区只读/
  HTTPS 策略/secrets/审计、根撤销回收代理）；组合根 `sandboxed_process_consent_shows_sandbox_info_before_install`
  1 passed；`cargo fmt --all -- --check`、严格 Clippy（`-D warnings`，受影响 crate all-targets）、
  `python tools/i18n_check.py`（overlay 285 keys）与 `python tools/settings_placeholder_scan.py`
  （0 unreviewed / 4 reviewed）通过。未重跑全 workspace 测试；P4/P5 记录的既有失败仍在改动外模块。
- **P6 已知边界**：`sandboxed_process` 仍不支持 `filesystem.write = true`、HTTP/重定向或未授权主机、直接子进程
  与其他能力；Linux/macOS 原生沙箱实现留待后续 ADR；本机无 `makensis`，未生成 NSIS 安装包。

## 已知边界

- 已配置仓库在启动时后台检查一次并缓存更新摘要，手动检查/下载在后台线程执行；尚无定时周期刷新与市场 UI。
- 受信任发布者公钥管理位于插件页「签名与仓库」面板与 `trusted-publishers.json`，无独立密钥管理页。
- Wasm 执行有全局并发限制；P2.2 时为应用进程内工作线程，已在 P2.3 改为独立 `keyide-plugin-worker` 进程。
- `keyide-plugin migrate` 仅处理静态清单；旧 JSON-RPC 动态握手/任意 UI API 仍需人工改写。
