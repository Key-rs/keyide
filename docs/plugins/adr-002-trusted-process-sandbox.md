# ADR-002：受信任进程沙箱化（P4 设计 / Phase 5 实现）

- 状态：已实现（Phase 5，2026-12-30）
- 日期：2026-12-30
- 相关：`adr-001-runtime-and-trust.md`、`security-model.md`

## 背景

`trusted_process` 是显式安装审批的非沙箱原生进程：拥有与 KeyIDE 相同的用户令牌、文件系统与网络访问能力，
仅通过最小环境变量、进程树 Job Object、安装权限确认与界面「非沙箱」警告约束。P2.3 已为 Wasm 提供独立
`keyide-plugin-worker` 进程，但原生插件仍然是剩余的最大信任边界。

## 决定

1. **不改变现有 `trusted_process` 语义**：它继续代表用户显式信任的非沙箱原生进程，避免既有插件被静默降权。
2. **新增独立运行模型 `sandboxed_process`（Phase 5 已实现）**：清单显式选择且 `runtime.program` 必须是包内
   `./`（或 `.\`）相对路径；必须声明精确匹配 program/args 的 `process` 权限；`filesystem`/`network`/`secrets`
   权限声明在清单校验阶段被拒绝（当前无能力代理）。
   - Windows 使用 **AppContainer 零能力令牌** 启动：无网络能力；仅对插件包目录递归授予 AppContainer SID
     只读/执行 ACL（包目录不可写，包外用户文件默认拒绝；AppContainer 自身 profile 隔离存储除外）。
   - 使用 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `ActiveProcessLimit = 1`）绑定并在停止/退出时
     终止进程树，拒绝子进程创建。
   - 子进程通过 `CreateProcessW` 的 `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` 与
     `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 启动；stdin/stdout/stderr 使用最小管道句柄列表，避免多余句柄继承。
   - 环境变量只包含最小系统变量白名单（含 Windows AppContainer 创建所需的 `LOCALAPPDATA`）与清单 `env`，
     不继承父进程敏感变量。
   - 非 Windows 平台显式拒绝启动，绝不回退到 `trusted_process`；ACL/启动失败标记插件 `Failed` 并记录错误。
   - Windows 上使用 MSVC 动态运行库的插件须静态链接 CRT 或在包内携带所需运行库 DLL（部分系统的
     `System32\VCRUNTIME140.dll` ACL 不含 `ALL APPLICATION PACKAGES`）。
3. **Linux/macOS 后续对齐**：分别在后续 ADR 选择 Bubblewrap/Landlock 或 Seatbelt；实现前运行时以明确错误拒绝。
4. **可审计**：启动、停止、退出与启动失败写入 `audit.log`（`sandboxed_process_started`/
   `sandboxed_process_stopped`/`sandboxed_process_exited`/`sandboxed_process_failed`）及插件日志；
   禁止静默降级到 `trusted_process`。

## 已完成的 Phase 5 工作项

- 清单 schema/runtime 枚举 `sandboxed_process`、Rust 校验（包内相对程序、匹配 `process` 权限、拒绝能力权限）
  与包资产校验；新增示例 `examples/sandboxed-process.json`。
- Windows AppContainer 启动器（`platform/src/extension_host/canonical/sandboxed.rs`）与管理器生命周期/日志/
  审计接入；CLI/插件页运行类型与沙箱提示。
- 真实集成测试 `platform/tests/sandboxed_process.rs`：验证包外文件读写拒绝、子进程被 Job Object 拒绝、
  清单 env 可见、父进程变量不泄漏与审计记录。

## 影响

- 当前 `sandboxed_process` 采用默认拒绝策略，不提供文件/网络/凭据放行；如未来需要显式能力授权，应通过
  宿主 IPC/ACL 能力代理实现并同步扩展清单契约与授权 UI，不能弱化默认拒绝。
- 第三方原生插件仍应优先改写为 Wasm；确需原生进程时，受控场景使用 `sandboxed_process`，只有显式信任的
  既有插件继续使用 `trusted_process`。
