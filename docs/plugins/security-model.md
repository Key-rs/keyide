# 第三方插件安全模型（v1）

- 状态：Phase 0 契约冻结；Phase 1 实现本地安装/升级/卸载、权限确认与三类运行模型；Phase 2 增加包完整性锁定、Wasm 工作进程隔离与取消、签名/仓库校验、受信任进程环境清理与目录统一；P4 增加 Secrets API；Phase 5 实现 Windows AppContainer `sandboxed_process`；Phase 6 为其增加宿主能力代理
- 关联：[ADR-001](adr-001-runtime-and-trust.md)、[manifest-v1.md](manifest-v1.md)、[phase-1-acceptance.md](phase-1-acceptance.md)

## 1. 信任模型

| 类型 | 代码执行 | 信任假设 | 必须的宿主措施 |
| --- | --- | --- | --- |
| `declarative` | 否 | 不执行代码 | 仅读取清单并注册贡献；宿主启动的语言服务器/调试适配器必须匹配 `process` 权限并在安装时展示 |
| `wasm` | Wasm component | 不可信 | Wasmtime 组件沙箱；所有文件/网络能力经宿主代理并按权限约束逐请求裁决 |
| `trusted_process` | 独立进程 | 当前用户权限，非沙箱 | 显式信任警告；用户确认后才可安装/启动；可随时禁用/卸载 |
| `sandboxed_process` | 独立进程 | 不可信（Windows AppContainer 零能力） | AppContainer 无网络/零能力；包目录只读执行；Job Object 禁止子进程；授权能力仅经宿主 broker 代理；非 Windows 拒绝启动 |

**关键边界：** 清单只能“请求”权限。真正的强制点在宿主 API：

1. 插件无法绕过宿主直接进行文件、网络或进程操作（Wasm 只能调用 `keyide:plugin/host` 的 import；
   `sandboxed_process` 只能使用宿主继承的 native broker 管道）。
2. 宿主在每次能力请求处检查权限种类与结构化约束；超出约束返回 `permission denied`，不得降级放行。
3. `trusted_process` 不具备上述技术隔离，只能依赖安装审批、进程管理和用户可见的风险提示；界面持续标明“非沙箱”。

## 2. 权限目录（v1）

| 权限 | 约束 | 实施方式 |
| --- | --- | --- |
| `commands` | 可选 `ids` | 只允许执行/贡献声明的命令；`ids` 限制 id |
| `settings` | 无 | 只允许声明设置 schema；不授予任意配置读写 |
| `language` | 可选 `ids` | 只允许贡献语言/文件类型；`ids` 限制语言 id |
| `debug_adapter` | 无 | 只允许贡献调试适配器声明；真正启动进程仍需 `process` |
| `filesystem` | `roots`, `read`, `write` 必填 | 只允许访问 `workspace` / `workspace:<相对路径>` 范围内路径，并受读写位限制 |
| `network` | `hosts` 必填 | 只允许连接列出主机/子域；当前宿主 `http-get` 禁止重定向（`max_redirects = 0`） |
| `process` | `program` + 可选 `args` 必填 | 只允许启动指定程序（PATH 命令或包内 `./` 相对路径）；如声明 args 则需匹配 |
| `secrets` | `keys` 必填 | 只允许读写列出的凭据键名；值存于系统凭据库（service `keyide.plugin.secret.<id>`，16 KiB 上限），读写/删除写审计 |

`sandboxed_process` 接受受限的 `filesystem`（仅 `read: true`，`write: true` 在清单校验阶段拒绝）、`network`
与 `secrets`；请求经 [native-broker-v1.md](native-broker-v1.md) 由宿主按清单逐请求裁决，直接系统访问仍被
AppContainer 与 Job Object 拒绝。

## 3. 约束语义

### 文件系统

- 所有 root 必须可移植：`workspace` 或 `workspace:<相对路径>`。
- 宿主在运行时把 `workspace` 解析为当前工程根（多根工程按各根解析）；`workspace:src` 解析为各根下的 `src`。
- 禁止绝对路径与 `..`；规范化后必须仍位于允许根内，防止符号链接/目录穿越。
- Wasm `read-file` 与 `sandboxed_process` native broker `read-file` 都只能读取工程根内、命中 `roots` 且
  `read = true` 的普通文件；单次响应上限 1 MiB。native broker 不接受 `write` 为 true 的声明，也不提供写入 API。
- 插件自己的数据/缓存目录由管理器提供，不通过 `filesystem` 权限暴露给其他插件或任意插件代码。

### 网络

- `hosts` 支持精确主机与 `*.` 前缀的单层或多层子域通配；禁止裸 `*`。
- 禁止在 manifest 中写协议、端口或 URL 路径；当前 `http-get` 仅接受 `http`/`https` 且限制目标主机。
- Wasm `http-get`：连接前校验主机约束，超时 5s，禁止重定向（`max_redirects = 0`），响应体上限 512 KiB；未匹配返回 `permission denied`。
- `sandboxed_process` native broker `http-get` 进一步只允许 `https`；`http`、未列入 `hosts` 的主机与重定向均拒绝。

### 进程

- `program` 为 PATH 裸命令名或包内 `./` 相对路径；禁止绝对路径、盘符和 `..`。
- `args` 如声明必须精确匹配；如未声明，同一 program 的任意参数均允许（在授权页明确提示）。
- `trusted_process` 清单必须同时声明匹配的 `process` 权限，否则清单校验失败。
- `sandboxed_process` 的 `runtime.program` 必须是包内 `./`（或 `.\`）相对路径，并声明精确匹配的 `process` 权限；
  可声明只读 `filesystem`、`network` 与 `secrets`（均需匹配约束），但不能声明 `filesystem.write = true`。
- 任何清单声明的语言服务器/调试适配器均视为进程启动，必须匹配 `process` 权限。

## 4. 安装与升级授权（Phase 1 已实现）

1. **安装前展示**：`CanonicalPluginManager::prepare_install` 只读取/校验来源并生成 `InstallPlan`；不会写安装目录或状态。
   插件页展示 id、名称、版本、发布者、运行类型、全部权限及约束、声明的可执行文件、依赖与许可证；
   `trusted_process` 额外显示“等同本机程序”的显著警告。
2. **用户确认**：`install_confirmed` 重新检查来源，若清单在确认前后发生变化则拒绝；用户取消/关闭不会留安装记录或目录。
3. **升级权限差异**：新版本新增权限、扩大约束、把运行类型升级为 `trusted_process` 或新增可执行声明时，
   `InstallPlan` 标记 `requires_reconfirmation` 并列出新增权限；确认前旧包与旧记录保持完整，确认失败会回滚到旧包。
4. **启用/禁用/卸载**：禁用后停止受信任/沙箱进程及其能力代理线程、撤回贡献并阻止自动激活；卸载删除插件包与专属缓存、
   保留插件数据与设置，并撤回全部贡献，不影响其他插件。升级或停止会先终止旧进程与代理线程；撤回项目信任时管理器
   停止绑定到该工程根的沙箱进程。
5. **首次激活**：代码插件必须命中声明的 `activation` 规则才启动；用户禁用后不得因命令/语言事件自动复活。

## 5. 隔离、资源与审计

- **Wasm 运行时**（`platform/src/extension_host/wasm_host.rs` + `wasm_worker.rs`，Wasmtime component model）：
  - 组件在独立 `keyide-plugin-worker` 子进程中执行（每插件复用一个工作进程）；父进程通过带随机令牌的本地回环
    连接发送命令与接收事件，工作进程不持有清单权限，`read-file`/`http-get` 全部发回父进程由 `DirectHostBridge`
    按清单逐请求裁决。
  - 每次命令调用 fuel 上限 `1_500_000`，内存上限 64 MiB，实例上限 8；无限循环/递归触发 trap 并标记插件失败，
    不拖垮 IDE 或其他插件（已编译组件按内容哈希缓存在工作进程内，循环 trap 实测为毫秒级）。
  - 最小 WASI P2 上下文：无预打开目录，文件/网络只能走宿主 import 代理。
  - 取消命令终止并回收工作进程，下一次命令重新拉起；同插件单任务并发，全局并发上限 4，执行线程/工作进程不持有 UI 状态。
  - 工作进程崩溃或握手失败使当前命令失败并只标记该插件 `Failed`，不传播到 IDE；调试构建缺少 worker 可执行文件时
    保留进程内回退并记录警告，发布构建 fail closed（打包脚本与 NSIS 会携带同目录 `keyide-plugin-worker.exe`）。
  - 宿主调用限额：文件读取 1 MiB，HTTP 5s/512 KiB/禁重定向，单条日志 4 KiB；日志写入应用日志与插件环形日志（120 条）。
  - **Secrets**：`secrets` 权限必须带非空 `keys` 白名单；`get-secret`/`set-secret`/`delete-secret` 经父进程
    转发到 `CredentialStore`（Windows 默认系统凭据库/可按应用注入），service 为 `keyide.plugin.secret.<id>`，
    单值 16 KiB，未授权键返回 `permission denied` 并写审计；界面管理面板可按已授权键保存/轮换/删除，宿主不记录明文。
  - 工作进程编译缓存仅在进程内；空闲 60s（`KEYIDE_WASM_WORKER_IDLE_MS` 可调）自动退出，最多保留 8 个空闲
    worker；停止/禁用/卸载/升级插件时回收工作进程，进程异常退出时由父进程检测并在下一条命令重新拉起。
  - HTTP 代理在父进程线程中等待并可被取消标志中断；worker 侧最多发送 512 条日志，单次执行父进程同样限流。
- **受信任进程**（`platform/src/extension_host/canonical/trusted.rs`）：包内/ PATH 程序按清单参数启动，
   stdout/stderr 进入插件日志；记录退出码/退出原因；禁止继承不必要的环境变量（仅保留最小系统变量与清单
   `env`）；Windows 使用 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `TerminateJobObject`）绑定并终止
   整个进程树，Job Object 不可用时回退 `taskkill /T /F`。界面持续提示非沙箱。
- **沙箱原生进程**（Phase 5，`platform/src/extension_host/canonical/sandboxed.rs`，Windows）：
  `CreateAppContainerProfile`/派生 SID + `CreateProcessW`（`PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` 与
  `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`）启动零能力 AppContainer 子进程。仅向 AppContainer SID 授予插件包目录递归
  只读/执行 ACL（使用句柄 `GetSecurityInfo` + `SetFileSecurityW`，失败即拒绝启动）；包目录不可写、包外用户文件
  与网络默认拒绝（AppContainer 自身隔离存储除外）。Job Object 设置 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` 与
  `ActiveProcessLimit = 1` 拒绝子进程并在停止/关闭时清理。环境变量仅传最小白名单（含 Windows 创建所需
  `LOCALAPPDATA`）与清单 `env`，不继承父进程敏感变量；stdin/stdout/stderr 经最小句柄列表重定向到插件日志。
  非 Windows 明确拒绝而不回退 `trusted_process`；启动/ACL 失败标记插件 `Failed` 并写审计。MSVC 动态运行库 DLL
  需静态链接 CRT 或在包内携带（部分系统 `System32\VCRUNTIME140.dll` 缺少 `ALL APPLICATION PACKAGES` ACE）。
  审计事件：`sandboxed_process_started`/`stopped`/`exited`/`failed`。
- **原生能力代理**（Phase 6，`platform/src/extension_host/canonical/sandbox_broker.rs` + `sandboxed.rs`）：
  子进程通过 `KEYIDE_SANDBOX_BROKER_V1_REQUEST` / `KEYIDE_SANDBOX_BROKER_V1_RESPONSE` 两条继承匿名管道发送
  4 字节长度前缀 JSON 请求；宿主线程按清单裁决只读工作区文件（≤1 MiB）、HTTPS GET（5s/512 KiB/禁重定向）与
  白名单 secrets（≤16 KiB，经 `CredentialStore`），拒绝或越界返回错误码并写审计；成功文件读取与 HTTPS GET
  分别记录 `sandbox_file_read`/`sandbox_http_get`（只记路径/主机）。代理线程随进程停止/退出、
  禁用、卸载、升级与项目根切换回收；协议与事件详见 [native-broker-v1.md](native-broker-v1.md)。
- **失败隔离**：Wasm trap、组件编译失败、工作进程启动/通信失败、受信任/沙箱进程启动失败只把该插件标记为 `Failed`
  并保留错误与日志；工作进程与 IDE 不在同一 OS 进程，组件/运行时崩溃不能直接破坏主进程内存；
  安装前校验与解压均在 staging 目录完成，失败不会覆盖旧包。
- **持久化状态**：`<config_dir>/plugin-manager/state.json`（v2）保存清单、已授权权限与逐文件 SHA-256
  完整性基线；加载、贡献装配、命令执行与进程启动前重新校验，篡改/新增/缺失文件会标记失败并阻止执行。
  v1 状态在首次加载时建立基线并迁移到 v2；不匹配授权的记录不会激活。
- **签名与仓库**（Phase 2）：`.keyplugin.sig` 是 Ed25519 包签名（绑定 id/version/publisher/包 SHA-256）；
  受信任发布者公钥存于 `<config_dir>/plugin-manager/trusted-publishers.json`（schema v2：每个发布者可保存多个
  活跃公钥与吊销列表）；支持轮换（先追加新公钥重叠）与吊销（移除活跃公钥并记入吊销列表），旧 v1 单公钥文件可读取。
  官方插件市场使用固定信任根 `KeyIDE Marketplace` 公钥（见 `OFFICIAL_MARKETPLACE_PUBLIC_KEY`），只有用户点击
  「添加官方市场」时才写入本地受信任列表。仓库索引 `index.json` 使用
  `index.json.sig` 独立签名；仓库索引源支持本地路径或 HTTP(S) URL（15s 超时、最多 3 次重定向、索引
  1 MiB / 签名 64 KiB / 包 64 MiB 读取上限）；安装前校验索引签名、包摘要与包签名，确认时再次校验包摘要。
  未提供有效签名/受信任公钥的签名包会被拒绝；未签名本地目录/包仍允许安装但不会标记为已验证。
  已配置仓库保存在 `repositories.json`，应用启动时在后台线程刷新索引并只缓存可用更新摘要到 `updates.json`；
  插件页的仓库检查/下载在后台线程执行（UI 线程只轮询结果），远程包在写入仓库缓存前完成大小、摘要、签名和
  清单元数据校验。窗口打开期间监听更新缓存版本并刷新显示；移除仓库会同步修剪该来源的 `updates.json`
  更新/错误；仓库包缓存按 128 MiB 上限淘汰并在安装升级/卸载后清理对应插件缓存。
- **周期调度与审计/日志**：应用启动后启动仓库调度线程，默认每 15 分钟（`KEYIDE_PLUGIN_REFRESH_INTERVAL_SECS`
  可配）刷新已配置仓库，串行互斥避免与手动检查重叠，全部仓库失败时指数退避；插件页可浏览仓库目录并安装未安装插件。
  `<config_dir>/plugin-manager/audit.log` 追加 JSONL 审计记录（安装/升级/卸载、启停、发布者添加/轮换/吊销、
  仓库增删/检查失败、Wasm worker 启动/取消/权限拒绝/secret 读写删除、受信任/沙箱进程启停与退出、插件数据/存储清理、
  旧清单迁移、官方市场添加，默认 4 MiB 上限可经 `KEYIDE_PLUGIN_AUDIT_MAX_BYTES` 调整）；
  插件日志持久化到 `logs/<id>.log`（默认 1 MiB 上限可经 `KEYIDE_PLUGIN_LOG_MAX_BYTES` 调整），详情卡显示持久日志
  并可导出日志/清理数据；管理面板可筛选查看最近审计、配置自动检查间隔（持久化到 `repositories.json`，
  0 关闭）、清理临时目录/孤儿缓存/超期导出与轮转日志（保留天数 `KEYIDE_PLUGIN_RETENTION_DAYS` 默认 30）并导出审计日志。
  诊断包新增 `canonical_plugins` 字段（调度状态、审计尾行、各插件日志大小与近期条数）。
- **并发限制**：Wasm 全局最多同时执行 4 个插件命令（每个插件自身同时只允许 1 个），超限返回明确错误。

## 6. 当前实现边界（Phase 2–6）

- 已实现：`keyide-plugin-api` 清单/权限/贡献/包内容校验与 JSON Schema；`keyide-plugin` CLI
  （含 `keygen`/`sign`/`verify`/`repo`）；规范插件管理器（安装/升级/卸载/启用/禁用、依赖诊断、权限差异、
  状态 v2 完整性基线、受信任发布者、签名包/仓库更新计划）；插件页安装/签名/取消执行/日志流程；
  声明式贡献适配；Wasm 组件宿主（独立工作进程、父进程权限代理、取消/reaped、崩溃隔离）；受信任进程生命周期与进程树清理；
  Windows AppContainer `sandboxed_process`（零能力、包内只读/执行、Job Object 禁子进程、最小环境与审计，
  Phase 6 宿主 broker 代理只读文件/HTTPS/secrets）；
  官方 guest SDK 与统一插件目录（规范插件 + 旧 Extension Host）。
- 仍不包含：旧 JSON-RPC 动态协议/任意 UI API 的自动迁移（迁移工具仅处理静态清单；旧 Extension Host 兼容路径已弃用，
  计划 2027-06-30 后移除，设置页提供清单状态、迁移向导与插件卡弃用提示）。Secrets API 已按 `CredentialStore` 实现；
  受信任进程仍按设计为非沙箱显式信任进程；`sandboxed_process` 已按 `adr-002-trusted-process-sandbox.md` 在 Windows
  实现并由宿主代理受限能力；`filesystem.write = true`、HTTP/非白名单网络、子进程与其他能力仍拒绝；Linux/macOS
  沙箱实现留待后续 ADR。
- 现有遗留 Extension Host（`config/extensions/*.json`）保持兼容路径不变；规范插件通过
  `CanonicalPluginManager` 接入同一贡献管线（`ContributionPipeline`），不混用旧 JSON-RPC 协议。
