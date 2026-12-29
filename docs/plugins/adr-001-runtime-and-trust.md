# ADR-001：第三方插件运行模型与信任边界

- 状态：Accepted（Phase 0 冻结）
- 日期：2026-12-29
- 相关：[manifest-v1.md](manifest-v1.md)、[security-model.md](security-model.md)、[phase-1-acceptance.md](phase-1-acceptance.md)

## 背景

KeyIDE 已有两套插件机制：

1. **编译期 Rust 插件**（`plugins/*`、语言包）：通过 `Plugin::contribute` 与约 50 个扩展点接触整个平台；
   适合官方功能和高性能 UI，不适合第三方分发。
2. **运行期 Extension Host**（`platform/src/extension_host`）：外部进程 + JSON-RPC 2.0，清单 v1/v2，
   支持 5 类静态贡献、7 种权限、依赖/版本解析和贡献回滚。它已证明外部进程可承载命令、设置、语言与调试适配器，
   但协议是宿主内部实现，且外部进程不受 OS/Wasm 沙箱保护。

要让陌生第三方安全地分发插件，必须先冻结**公开运行模型、清单和信任边界**，再扩展 SDK、安装器和 UI。
否则后续每个消费者都会各自解释清单和权限，形成不可收敛的隐式契约。

## 决策

### 1. 第三方插件分为三类运行模型

| `runtime.type` | 是否含代码 | 执行方式 | 信任假设 | 阶段 |
| --- | --- | --- | --- | --- |
| `declarative` | 否 | 宿主只读取静态贡献并投影到扩展点 | 不需要运行信任 | Phase 1 起 |
| `wasm` | 是 | WebAssembly component，后续在受限 Wasm 宿主中执行 | 不可信；沙箱 + 能力授权 | Phase 1 起 |
| `trusted_process` | 是 | 独立子进程，经宿主协议通信 | **显式信任**：拥有当前用户权限，不等同沙箱 | 迁移兼容/受控内部 |

- `declarative` 插件只能提供静态清单贡献（命令、设置、语言、文件类型、调试适配器声明等），不能声明激活规则或代码入口。
- `wasm` 是第三方代码插件的默认目标；权限通过宿主 API 代理执行，插件本身接触不到文件、网络和进程。
- `trusted_process` 只为必须运行现有可执行文件或原生扩展的场景保留；安装时必须向用户明确显示“等同本机程序”的信任警告，
  未获得显式授权不得安装或自动启动。后续如加入 OS 级沙箱，再单独定义新类型，不改变已有清单含义。

### 2. 声明式贡献中由宿主启动的可执行文件必须匹配 `process` 权限

`contributes.languages[].server.command` 与 `contributes.debugAdapters[].command` 由宿主启动，
对系统而言等同于执行进程。因此规范清单要求同时声明一条匹配 `program`（以及如声明一致的 `args`）的
`process` 权限约束；安装授权页必须列出这些可执行文件。仅有 `language` / `debug_adapter` 权限不足以驱动进程。

### 3. 公开契约与内部协议解耦

- 新公开契约是 `keyide-plugin-api` crate 使用的 `keyide-plugin.json`（camelCase，清单版本 1，API 主版本 1）。
- 现有 `config/extensions/*.json` + JSON-RPC 协议属于 **legacy extension host**，保持内部实现细节；
  Phase 1 添加显式转换器，把规范清单转换为现有目录描述符/贡献，避免把旧的 `schema_version`/`api_version`
  和 snake_case 字段外泄成社区 SDK。
- 公开 crate 不依赖 `keyide-platform`、GPUI、产品包或任何内部扩展点类型；第三方 SDK 只依赖该 crate + serde。

### 4. 清单不是权限，也不是包

- 清单声明“请求什么权限”，宿主运行时策略必须逐请求裁决；清单合法不代表请求被允许。
- Phase 0 只冻结清单文本契约。包格式规划为 `.keyplugin`（ZIP），根目录固定 `keyide-plugin.json`；
  解压、签名、校验和安装属于 Phase 1，不在当前实现中。
- 插件 id 采用反向域名格式（至少两段），全局唯一；版本采用严格 SemVer 2.0；依赖使用闭区间 `minVersion`/`maxVersion`。

### 5. 代码插件必须显式声明激活规则

- `wasm` / `trusted_process` 必须声明至少一条 `activation`（例如 `onStartup`、`onCommand:<id>`、`onLanguage:<id>`、
  `onWorkspaceContains:<glob>`）；`activation` 为空视为无效清单，避免“安装即自动运行”的隐式行为。
- `declarative` 不含代码，不允许声明 `activation`，且必须至少有一条静态贡献。

## 后果

- 公开 SDK 边界独立，Phase 1 可以把旧 Extension Host 描述符转换为 `PluginManifest`，而不需要重写内部运行时。
- 对第三方代码插件的安全承诺落在 Wasm 沙箱与权限代理上；`trusted_process` 的安装路径必须保持显式、可见、可撤销。
- 校验逻辑和 JSON Schema 成为 CI/编辑器/CLI 的共同门禁；新增清单字段必须同时更新 `keyide-plugin-api`、schema、文档和测试。
- Phase 0 不会让旧扩展宿主直接加载新清单；这是刻意的：先冻结契约，再在 Phase 1 做原子迁移适配。
