# ADR-002：受信任进程沙箱化（P4 设计 / Phase 5 实现 / Phase 6 能力代理）

- 状态：已实现（Phase 5–6，2026-12-30）
- 日期：2026-12-30
- 相关：`adr-001-runtime-and-trust.md`、`security-model.md`、`native-broker-v1.md`

## 背景

`trusted_process` 是显式安装审批的非沙箱原生进程：拥有与 KeyIDE 相同的用户令牌、文件系统与网络访问能力，
仅通过最小环境变量、进程树 Job Object、安装权限确认与界面「非沙箱」警告约束。P2.3 已为 Wasm 提供独立
`keyide-plugin-worker` 进程，但原生插件仍然是剩余的最大信任边界。

## 决定

1. **不改变现有 `trusted_process` 语义**：它继续代表用户显式信任的非沙箱原生进程，避免既有插件被静默降权。
2. **新增独立运行模型 `sandboxed_process`（Phase 5 已实现）**：清单显式选择且 `runtime.program` 必须是包内
   `./`（或 `.\`）相对路径；必须声明精确匹配 program/args 的 `process` 权限。
   - Windows 使用 **AppContainer 零能力令牌** 启动：无网络能力；仅对插件包目录递归授予 AppContainer SID
     只读/执行 ACL（包目录不可写，包外用户文件默认拒绝；AppContainer 自身 profile 隔离存储除外）。
   - 使用 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `ActiveProcessLimit = 1`）绑定并在停止/退出时
     终止进程树，拒绝子进程创建。
   - 子进程通过 `CreateProcessW` 的 `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` 与
     `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 启动；stdin/stdout/stderr 和两条能力代理管道组成最小句柄列表，避免
     多余句柄继承。
   - 环境变量只包含最小系统变量白名单（含 Windows AppContainer 创建所需的 `LOCALAPPDATA`）、清单 `env` 与
     宿主注入的 broker 句柄变量，不继承父进程敏感变量。
   - 非 Windows 平台显式拒绝启动，绝不回退到 `trusted_process`；ACL/启动失败标记插件 `Failed` 并记录错误。
   - Windows 上使用 MSVC 动态运行库的插件须静态链接 CRT 或在包内携带所需运行库 DLL（部分系统的
     `System32\VCRUNTIME140.dll` ACL 不含 `ALL APPLICATION PACKAGES`）。
3. **Phase 6：能力由宿主代理，不放开 AppContainer 令牌**：
   - 清单允许 `sandboxed_process` 声明受限的 `filesystem`（仅 `read: true`，禁止 `write: true`）、`network`
     （`hosts` 白名单）与 `secrets`（`keys` 白名单）；仍要求匹配的 `process` 权限。`filesystem` 写入在清单校验
     阶段直接拒绝，不做静默降级。
   - 宿主通过两条继承匿名管道提供 `keyide-plugin-api::native_broker` v1 协议：子进程写入请求、宿主逐请求按
     清单权限裁决并返回长度前缀 JSON 响应。代理线程不直接持有 UI 或 `Application`，只持有凭据库 `Arc`、项目根与
     审计路径。协议见 [native-broker-v1.md](native-broker-v1.md)。
   - `filesystem` 仅允许当前工程根内的 UTF-8 普通文件读取；路径必须相对、规范化后位于 `roots` 内，单次最多
     1 MiB。`network` 仅允许 HTTPS GET，匹配 `hosts`，5 秒超时、禁止重定向、响应最多 512 KiB。`secrets` 仅允许
     白名单键，经应用 `CredentialStore` 读写删除，单值最多 16 KiB，service 为
     `keyide.plugin.secret.<plugin-id>`；审计只记录键名，不记录明文。
   - AppContainer 自身仍无网络能力；子进程不能直接读写用户文件或创建子进程。代理线程随进程停止/退出/卸载/
     禁用/升级回收；项目根变化时管理器重启沙箱进程以重新绑定工作区。
4. **Linux/macOS 后续对齐**：分别在后续 ADR 选择 Bubblewrap/Landlock 或 Seatbelt；实现前运行时以明确错误拒绝。
5. **可审计**：启动、停止、退出与启动失败写入 `audit.log`（`sandboxed_process_started`/
   `sandboxed_process_stopped`/`sandboxed_process_exited`/`sandboxed_process_failed`）；能力代理写入
  `sandbox_permission_denied`、`sandbox_invalid_request`、`sandbox_secret_read`/`sandbox_secret_set`/
  `sandbox_secret_deleted`、`sandbox_file_read` 与 `sandbox_http_get`（仅记录路径/主机，不记录文件内容或响应体），
  并写插件日志；禁止静默降级到 `trusted_process`。

## 已完成的工作项

### Phase 5

- 清单 schema/runtime 枚举 `sandboxed_process`、Rust 校验（包内相对程序、匹配 `process` 权限）、包资产校验；
  示例 `examples/sandboxed-process.json`。
- Windows AppContainer 启动器（`platform/src/extension_host/canonical/sandboxed.rs`）与管理器生命周期/日志/
  审计接入；CLI/插件页运行类型与沙箱提示。
- 真实集成测试 `platform/tests/sandboxed_process.rs`：验证包外文件读写拒绝、子进程被 Job Object 拒绝、
  清单 env 可见、父进程变量不泄漏与审计记录。

### Phase 6

- `foundation/plugin-api/src/native_broker.rs`：公开 v1 请求/响应/错误码、帧长度检查和大小上限；清单校验允许
  sandboxed 只读 `filesystem`、`network`、`secrets` 并拒绝 `filesystem.write = true` 与保留环境变量覆盖。
- `platform/src/extension_host/canonical/sandbox_broker.rs`：复用 Wasm 宿主的 `DirectHostBridge` 权限实现，
  增加 sandbox 审计前缀、HTTPS-only 网络策略、错误码映射与只读/网络/凭据单元测试。
- `canonical/sandboxed.rs`：在最小 HANDLE_LIST 中增加请求/响应匿名管道，宿主代理线程负责生命周期；停止、
  退出、禁用、卸载、升级与项目根切换时回收代理线程。
- `canonical/mod.rs`：命令调用传入可信项目根；启动型沙箱进程仅在应用存在唯一可信工作区时绑定项目根；项目根
  变化时重启沙箱进程。
- 真实集成测试 `platform/tests/sandboxed_process.rs`：真实 AppContainer 子进程通过 broker 读取允许/拒绝的
  工作区文件、HTTPS 策略与主机白名单、授权/未授权 secrets 读写删除与审计不含明文。

## 影响

- `sandboxed_process` 默认拒绝所有直接系统访问；只能通过宿主 broker 获得清单声明的受限能力。当前不提供
  `filesystem.write = true`、HTTP/非白名单主机、任意子进程或其他能力代理。
- 第三方原生插件仍应优先改写为 Wasm；确需原生进程时，受控场景使用 `sandboxed_process`，只有显式信任的
  既有插件继续使用 `trusted_process`。Linux/macOS 原生沙箱实现留待后续 ADR。
