# Phase 1 验收标准：原生插件平台 MVP

本文件定义 Phase 0 契约冻结之后的第一阶段实现（Phase 1）验收条件。Phase 1 已实现并完成定向验证；
实现边界与验证记录见文末“当前进度”，不得把后续阶段的签名/市场/异步执行能力视为已完成。

## 目标

第三方开发者不修改 KeyIDE 源码，只依赖公开接口与工具链，就能构建、安装、运行、升级并卸载
一个 KeyIDE 插件；KeyIDE 用户能够看到清晰的权限、状态、日志与卸载入口。

## 必须交付

| 编号 | 能力 | 验收标准 |
| --- | --- | --- |
| P1-1 | 版本化 SDK | `keyide-plugin-api` 可被独立插件包依赖；SDK 文档明确稳定面与弃用策略；不再暴露 `keyide-platform` 内部类型 |
| P1-2 | CLI | 统一 `keyide-plugin` 支持 `validate`、`pack`、`scaffold`；错误定位到字段（Phase 1 第一阶段已实现，继续补齐发布前校验） |
| P1-3 | 包格式与校验 | `.keyplugin` 为 ZIP，根目录含 `keyide-plugin.json`；检查路径穿越、重复文件、大小上限、清单合法性和必要文件；不把未校验路径写入磁盘 |
| P1-4 | 本地安装/卸载/升级 | 插件页可从目录或 `.keyplugin` 安装；安装后有独立数据/缓存目录；卸载清理包与专属缓存且不影响其他插件；版本记录持久化 |
| P1-5 | 权限授权页 | 安装/升级展示运行类型、权限与约束、可执行文件、依赖；新增权限或升级为 `trusted_process` 必须重新确认；拒绝不写安装状态 |
| P1-6 | 规范清单适配 | 将 `PluginManifest` 转换为现有统一插件目录/贡献管线：命令、设置、语言、文件类型、调试适配器；保留旧 `config/extensions/*.json` 兼容 |
| P1-7 | 声明式插件可运行 | 示例 `declarative-todo.json` 打包安装后，命令出现在动作搜索，设置页显示 schema，语言/文件类型可识别 `.todo`；禁用/卸载后贡献撤回 |
| P1-8 | Wasm 插件可运行 | 一个 Wasm 示例可被激活、执行命令、读取允许的工作区文件、发日志；未授权文件/网络调用返回权限拒绝；无限循环或超时不会冻结 UI；崩溃不影响 IDE |
| P1-9 | 受信任进程可控 | `trusted-process` 示例经显式安装确认后可启动/停止；禁用后不自动激活；日志与退出原因可见 |
| P1-10 | 版本与依赖 | 依赖解析复用统一 `PluginCatalog`；缺失/冲突/循环依赖有用户可见诊断；`minVersion`/`maxVersion` 按 SemVer 生效 |
| P1-11 | 安全边界 | 权限检查在宿主 API 代理处强制执行，不是只在清单校验；Wasm 有内存/时间/调用上限；trusted_process 界面持续标明“非沙箱” |
| P1-12 | 回归与文档 | `cargo fmt`、上述 crates 测试、平台契约/schema 测试通过；插件开发文档、CLI 用法、打包示例、权限说明和升级步骤同步更新 |

## 反向验收（不得出现）

- 安装页面静默授予新权限或隐藏 `trusted_process` 警告。
- 未知清单字段被忽略；无效权限约束被宿主降级为无约束授权。
- 跳过 `.keyplugin` 路径校验、允许 `..`/绝对路径写出缓存目录。
- 插件崩溃拖垮 IDE、禁用后仍响应命令/自动重启。
- 只有截图/文案占位而没有真实插件装载、权限拒绝或卸载回归。

## Phase 1 建议验证样例

1. 用 `examples/declarative-todo.json` 构建声明式插件并完成安装/启用/卸载回归。
2. 用 `examples/wasm-analyzer.json` 加最小 Wasm 组件验证：允许根内读取成功、根外读取拒绝、网络未授权拒绝、
   超时中断、禁用后贡献撤回。
3. 用 `examples/trusted-process.json` 验证显式信任提示、启动/停止、禁用后不自动运行。
4. 升级旧版插件，新增 `filesystem` 权限 → 必须弹出差异授权；拒绝后保留旧版本。

## 当前进度

- 已完成（Phase 0）：契约 crate（`keyide-plugin-api`）、清单 v1 与 schema、运行时/安全/版本 ADR 与文档、示例清单、契约/schema 一致性测试。
- 已完成（Phase 1，2026-12-29）：
  - **P1-1**：`foundation/plugin-api` 只依赖 `serde`/`serde_json`，导出清单、权限/约束、SemVer、贡献、包格式与版本协商；
    平台以 `keyide_platform::plugin_api` 重导出；运行时公开 WASI/组件接口见 `platform/wit/plugin.wit` 与 `wasm_host.rs`。
  - **P1-2**：`tools/keyide-plugin-cli` 提供 `validate`（清单/目录/`.keyplugin`）、`pack`（deflate、临时文件原子落盘）、
    `scaffold`（声明式/Wasm）；集成测试覆盖字段错误、路径穿越、大小/资源校验与打包。
  - **P1-3**：`package.rs` 校验 ZIP 条目/大小/路径/重复/符号链接与必需资源；安装器先 staging 解压并再次校验后落盘
    （`extension_host/canonical/source.rs`）。
  - **P1-4**：`CanonicalPluginManager` 支持目录与 `.keyplugin` 的 `prepare_install` → `install_confirmed`、
    升级备份/失败回滚、卸载（删除包与 cache，保留 data/设置）、`state.json` 持久化；插件页安装栏与详情卡可用。
  - **P1-5**：权限确认卡展示运行类型/权限约束/可执行文件/依赖/升级新增权限与 trusted_process 警告；取消/拒绝不写状态；
    升级到 trusted_process 或新增权限/可执行声明在 `InstallPlan` 中标记需重新确认。
  - **P1-6**：`canonical/contributions.rs` 将规范清单转换为 `ContributionBatch`（命令、设置、语言、文件类型、调试适配器），
    经统一贡献管线注册/撤回；旧 `config/extensions/*.json` Extension Host 保持兼容。
  - **P1-7**：`declarative-todo.json` 打包/目录安装后命令进入动作搜索、设置 schema 出现在设置页、`.todo` 解析为 `todo-notes`
    与 file type；禁用/卸载撤回贡献（平台 + 组合根 UI 测试覆盖）。
  - **P1-8**：真实 Wasm component（fixture 约 82 KiB，Phase 2 由 SDK 重新构建）在 Wasmtime 48 组件宿主执行：允许根文件读取成功、根外读取拒绝、
    未授权网络拒绝、日志进入应用日志、无限循环因 fuel 触发 trap 并标记 Failed、trap 不影响 IDE；
    `wasm-analyzer-guest` 为可重建源码。
  - **P1-9**：`trusted_process` 经显式确认后启动（匹配 `process` 权限，缺失则清单拒绝）；停止/禁用/卸载终止进程；
    stdout/stderr、PID、退出码/原因可见；禁用后不自动激活。
  - **P1-10**：依赖解析复用 `PluginCatalog`；`prepare_install`/`install_confirmed`/启动与插件页使用同一诊断；
    缺失/版本不匹配/循环依赖有用户可见诊断，安装满足依赖的插件后自动恢复；`minVersion`/`maxVersion` 按 SemVer 校验。
  - **P1-11**：Wasm 代理在宿主 import 处逐请求检查文件/网络权限；fuel 上限、64 MiB 内存、8 实例、1 MiB 读取、
    5s/512 KiB/禁重定向 HTTP、4 KiB 日志、120 条环形日志；trusted_process 在授权卡持续标明非沙箱。
  - **P1-12**：文档（README、安全模型、包格式、清单、版本策略、本验收记录、guest 与示例）同步；定向 fmt/check/clippy/tests 全部通过（见下）。

## Phase 1 验证记录（2026-12-29）

- 平台：`keyide-platform` 定向测试（canonical 7、wasm_host 1、contract_tests、boundary_tests）通过。
- 组合根：`canonical_plugin_tests` 3 条（声明式 UI 安装→升级权限差异→确认/取消→禁用→启用→卸载；Wasm UI 安装与权限代理执行；trusted_process 警告、取消不落盘与安装后持续警示）通过；
  `p2_2b_tests` / `p2_2c_tests` / `p2_2d_tests` 兼容性回归通过。
- 工具链：`keyide-plugin-api` + `keyide-plugin-cli` 测试通过；`cargo fmt --all -- --check` 与严格 clippy 通过。
- 已知边界：Wasm 命令为同步调用 + fuel 预算，不是独立 OS 进程；`trusted_process` 无 OS 级沙箱；
  包签名/发布者验证/包哈希锁定与市场不在 Phase 1。
