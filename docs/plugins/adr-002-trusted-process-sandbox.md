# ADR-002：受信任进程沙箱化（P4 设计决定）

- 状态：已接受（设计阶段；实现留待 Phase 5）
- 日期：2026-12-30
- 相关：`adr-001-runtime-and-trust.md`、`security-model.md`

## 背景

`trusted_process` 是显式安装审批的非沙箱原生进程：拥有与 KeyIDE 相同的用户令牌、文件系统与网络访问能力，
仅通过最小环境变量、进程树 Job Object、安装权限确认与界面「非沙箱」警告约束。P2.3 已为 Wasm 提供独立
`keyide-plugin-worker` 进程，但原生插件仍然是剩余的最大信任边界。

## 决定

1. **不改变现有 `trusted_process` 语义**：它继续代表用户显式信任的非沙箱原生进程，避免既有插件被静默降权。
2. **新增独立运行模型 `sandboxed_process`（Phase 5 实现）**：清单显式选择并声明允许的能力约束；宿主在
   Windows 使用 AppContainer 或受限令牌（低完整性、Job Object、受限文件/网络 ACL）启动，默认拒绝文件写入、
   网络与子进程创建，仅放行显式授权的路径/主机。其他平台在 Phase 5 前直接拒绝该运行模型而不是回退非沙箱。
3. **Linux/macOS 后续对齐**：分别在后续 ADR 选择 Bubblewrap/Landlock 或 Seatbelt，未实现前 manifest 校验
   允许声明但运行时以明确错误拒绝。
4. **可审计**：沙箱策略、启动参数摘要、ACL 分配失败、模式降级/拒绝都写入 `audit.log`；禁止静默降级到
   `trusted_process`。

## 影响

- Phase 5 工作项：manifest schema/runtime 枚举与校验、Windows AppContainer 启动器、能力代理/IPC 或
  文件 ACL、打包/安装测试、文档与示例、UI 运行类型标签。
- 在 Phase 5 前，第三方原生插件仍应优先改写为 Wasm；确需原生进程时继续使用显式信任的 `trusted_process`。
