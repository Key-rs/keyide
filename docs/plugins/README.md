# KeyIDE 第三方插件开放生态

本目录是第三方开放插件平台的设计、契约、工具链与运行时入口。Phase 0（公开契约与安全边界冻结）与
Phase 1（原生插件平台 MVP）已完成；Phase 2 及 P2.3/P3/P4 已完成运行时加固、官方 SDK、语言服务/调试适配器包内路径解析、
包签名/仓库索引/更新检查、Wasm 工作进程隔离、周期自动更新、审计/持久化日志/存储清理、旧 Extension Host 迁移向导、
Secrets API/市场发布链路与官方插件市场仓库（<https://github.com/Key-rs/keyide-plugin-marketplace>）；
Phase 5 已完成 Windows AppContainer 零能力 `sandboxed_process` 运行模型；Phase 6 已接入宿主能力代理（只读工作区文件、HTTPS GET、secrets）与协议/审计/集成验证。OpenIDEA / VS Code 兼容层仍不在当前范围。

## 当前交付

| 交付物 | 位置 | 说明 |
| --- | --- | --- |
| 公开契约 crate | `foundation/plugin-api` | `keyide-plugin-api`：只含纯数据契约、SemVer、权限与校验；不依赖 UI、平台内部或 JSON-RPC |
| 清单规范 | [manifest-v1.md](manifest-v1.md) | `keyide-plugin.json` 的字段、约束、贡献与迁移映射 |
| 机器可读 schema | `foundation/plugin-api/schema/keyide-plugin-v1.schema.json` | JSON Schema Draft 2020-12；由平台测试与 Rust 校验器交叉验证 |
| 运行模型决策 | [adr-001-runtime-and-trust.md](adr-001-runtime-and-trust.md) | 声明式 / Wasm / 受信任进程 / 沙箱进程运行模型与信任边界 |
| 受信任进程沙箱设计 | [adr-002-trusted-process-sandbox.md](adr-002-trusted-process-sandbox.md) | P4 ADR / Phase 5–6 实现：保留 trusted_process 语义，新增 sandboxed_process（Windows AppContainer 零能力 + 宿主能力代理） |
| 原生沙箱能力代理协议 | [native-broker-v1.md](native-broker-v1.md) | `sandboxed_process` v1 管道帧协议、权限裁决、限额与审计事件 |
| 安全模型 | [security-model.md](security-model.md) | 能力权限、约束、安装授权、升级与运行时隔离的实际边界 |
| 版本策略 | [api-versioning.md](api-versioning.md) | 清单版本、API 主版本、插件 SemVer 与依赖区间 |
| Phase 1 验收 | [phase-1-acceptance.md](phase-1-acceptance.md) | P1-1…P1-12 实现与验证记录 |
| Phase 2 验收 | [phase-2-acceptance.md](phase-2-acceptance.md) | P2 运行时加固、SDK、签名/仓库与目录统一记录 |
| SDK 文档 | [sdk.md](sdk.md) | Wasm guest API、构建与脚手架说明 |
| 旧 Extension Host 迁移 | [migration.md](migration.md) | JSON-RPC 清单到规范清单的对照与步骤 |
| 统一 CLI | `tools/keyide-plugin-cli`（`keyide-plugin`） | `validate`（清单/目录/`.keyplugin`）、`pack`、`scaffold`、`keygen`、`sign`、`verify`、`repo`、`publish`、`migrate` |
| 迁移转换库 | `foundation/plugin-migrate` | `keyide-plugin-migrate`：旧清单转换共享实现（CLI `migrate` 与设置页向导共用） |
| 官方插件市场 | <https://github.com/Key-rs/keyide-plugin-marketplace> | 签名 `index.json`/`index.json.sig`、多版本/多插件 `.keyplugin` 包及签名；含 GitHub Actions `verify-index.mjs` 校验；固定信任根公钥见 UI 与 `security-model.md` |
| 官方 SDK | `foundation/plugin-sdk` | `keyide-plugin-sdk`：WIT 绑定、`Plugin` trait、`export_plugin!`、日志/文件/HTTP 宿主调用 |
| 包签名/仓库 | `foundation/plugin-signing` | Ed25519 包签名、`.keyplugin.sig`、`RepositoryIndex` 与索引签名 |
| 包格式 | [package-format.md](package-format.md) | `.keyplugin` ZIP 布局、限额、路径安全、安装器集成 |
| 规范插件管理器 | `platform/src/extension_host/canonical` | 登记/安装/升级/卸载/启停、权限差异、依赖诊断、状态与日志 |
| Wasm 宿主 | `platform/src/extension_host/wasm_host.rs`、`wasm_worker.rs`、`platform/src/bin/keyide-plugin-worker.rs`、`platform/wit/plugin.wit` | Wasmtime 组件宿主：独立工作进程、fuel/内存/实例上限、父进程权限代理（文件/网络/secrets）、日志 |
| 插件页 | `ui/core/src/settings/pages/plugins_page.rs` | 从目录/`.keyplugin` 安装、权限确认、升级、启停/重启/停止/卸载、取消后台命令、诊断/日志导出/数据清理、更新徽标；「签名与仓库」面板管理多公钥/轮换/吊销、官方市场、周期更新/目录浏览/下载、存储清理、审计导出与旧 Extension Host 迁移向导 |

## 快速校验与打包

```powershell
cargo run -p keyide-plugin-cli -- validate docs/plugins/examples/declarative-todo.json
cargo run -p keyide-plugin-cli -- validate docs/plugins/examples/wasm-analyzer.json
cargo run -p keyide-plugin-cli -- validate docs/plugins/examples/trusted-process.json
cargo run -p keyide-plugin-cli -- validate docs/plugins/examples/sandboxed-process.json
cargo run -p keyide-plugin-cli -- scaffold ./my-plugin --id com.example.demo --name "Demo Plugin"
cargo run -p keyide-plugin-cli -- pack ./my-plugin -o demo.keyplugin
cargo run -p keyide-plugin-cli -- scaffold ./demo-wasm --id com.example.demo --name "Demo" --wasm
cargo run -p keyide-plugin-cli -- keygen --private-out plugin.key --public-out plugin.pub
cargo run -p keyide-plugin-cli -- sign demo.keyplugin --key-file plugin.key
cargo run -p keyide-plugin-cli -- verify demo.keyplugin --public-key plugin.pub
cargo run -p keyide-plugin-cli -- repo ./packages -o index.json --key-file plugin.key
cargo run -p keyide-plugin-cli -- migrate config/extensions/old.json -o ./migrated
```

成功输出形如：

```text
OK com.example.todo 0.1.0 [declarative] api=1 manifest=1 permissions=3 commands=1 settings=2 languages=1 fileTypes=1 debugAdapters=0
```

## 安装与运行（插件页）

1. 打开 设置 → 插件（`plugins`）。
2. 在右侧安装栏输入插件目录或 `.keyplugin` 文件路径，点击“安装…”。
3. 权限确认卡会展示运行类型、权限与约束、可执行文件声明、依赖和升级新增权限；
   已验证签名包会显示签名发布者与摘要；`trusted_process` 会显示“非沙箱”警告，`sandboxed_process` 会显示
   AppContainer 直接访问被拒绝、授权能力由宿主代理的沙箱说明。取消不写任何安装状态。
   「签名与仓库」可添加/移除受信任发布者公钥、轮换/吊销公钥，添加官方市场或输入本地 `index.json`/HTTP(S)
   仓库索引 URL 在后台检查更新/浏览仓库插件目录并触发安装；仓库保存到 `repositories.json`，应用启动时及按周期
   后台刷新（全仓库失败指数退避）并缓存到 `updates.json`/更新徽标。面板还提供存储清理、审计日志导出和旧
   Extension Host 清单/迁移向导。
4. 确认后插件出现在列表和右侧详情卡，可查看状态、权限、包/数据/缓存目录、错误与日志，并可启用/禁用、重启、停止、卸载。

安装状态与文件位于 `<config_dir>/plugin-manager/`：`packages/<id>`、`data/<id>`、`cache/<id>`、`state.json`、
`trusted-publishers.json`（v2 多公钥/吊销列表）、`repositories.json`、`updates.json`、`audit.log`、`logs/<id>.log`、
`exports/`、`migrations/`；卸载删除包与缓存，保留数据与设置；详情卡可清理数据/导出日志。

## 示例与验证

- **声明式**：`examples/declarative-todo.json` 可作为清单用 CLI `validate`/`pack`，或复制为插件目录的 `keyide-plugin.json` 后直接安装；贡献命令 `todo.scan`、设置 `todo.markers` / `todo.mode`、
  语言 `todo-notes` 与 `.todo` 文件类型。安装后命令进入动作搜索，设置页出现 schema 页，`.todo` 可被识别；禁用/卸载后撤回。
- **Wasm**：`examples/wasm-analyzer-guest` 是真实组件源码（基于 `keyide-plugin-sdk`，目标 `wasm32-wasip2`）；
  `platform/tests/fixtures/plugin.wasm` 是构建产物。把 `examples/wasm-analyzer.json` 复制为插件目录的 `keyide-plugin.json`
  并放入 `plugin.wasm`（或使用 fixture）即可打包/安装。运行需先安装依赖 `com.example.todo`。
  组件命令 `analyzer.run` 读取允许的工作区文件并记录日志；越权文件/网络请求返回 `permission denied`；
  命令在独立工作进程执行，宿主调用经回环连接回到父进程权限代理，无限循环由 fuel 上限中断，`analyzer.wait` 可取消并回收子进程；trap/工作进程崩溃只标记该插件失败。
- **受信任进程**：`examples/trusted-process.json` 展示进程权限与 `./bin/...` 相对程序声明；安装授权后启动，
   日志与退出原因显示在详情卡，停止/禁用/卸载会终止进程。
- **沙箱进程**：`examples/sandboxed-process.json` 展示 `sandboxed_process` 清单与匹配 `process` 权限；
  `examples/sandboxed-process-capabilities.json` 展示只读 `filesystem`、`network`、`secrets` 授权。Windows 上以
  AppContainer 零能力子进程启动（包目录只读/执行、包外文件与网络直接访问被拒绝、Job Object 禁止子进程、最小环境变量），
  已授权能力经继承匿名管道由宿主 broker 逐请求裁决（工作区只读/HTTPS GET/secrets，协议见 [native-broker-v1.md](native-broker-v1.md)）。
  审计记录 `sandboxed_process_started`/`failed`/`stopped`/`exited` 及 `sandbox_permission_denied`/`sandbox_secret_*` 等；
  非 Windows 明确拒绝。真实集成测试见 `platform/tests/sandboxed_process.rs`。Windows 动态 MSVC 运行库需静态链接 CRT
  或在包内携带运行库 DLL。

## 当前不包含什么

- 旧 Extension Host 已进入弃用窗口（计划 2027-06-30 后移除），加载链路暂时保留：旧的 `config/extensions/*.json`（v1/v2 JSON-RPC 协议）仍由
  `keyide_platform::extension_host` 内部加载；它是**内部迁移输入**，不是公开 SDK。规范插件通过
  `CanonicalPluginManager` 接入同一贡献管线 `ContributionPipeline`。
- 官方插件市场仓库已创建并可在插件页一键添加；其他第三方仓库需用户显式添加其受信任公钥与索引 URL。
- 旧 Extension Host 静态清单可通过设置页迁移向导或 `keyide-plugin migrate` 生成 `trusted_process` 包；
  动态 JSON-RPC/UI API 仍需人工改写。
- 不提供 OpenIDEA / VS Code 适配层、WebView/TreeView 插件 API；`sandboxed_process` 只开放只读工作区文件、HTTPS GET
  与白名单 secrets 的宿主代理（不支持 `filesystem.write = true`、HTTP 或任意子进程），Linux/macOS 原生沙箱实现留待后续 ADR。
- Wasm 命令在独立 `keyide-plugin-worker` 进程中执行并支持取消，宿主调用由父进程按清单裁决，仍受 fuel（1,500,000）/内存（64 MiB）/实例（8）与 5s HTTP 超时限制；
  已编译组件按内容哈希缓存，无限循环在毫秒级中断；同一插件同时只运行一个命令，全局并发上限 4。
