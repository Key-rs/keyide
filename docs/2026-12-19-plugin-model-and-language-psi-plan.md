# keyide 插件模型与语言 PSI 平台计划

日期：2026-12-19
状态：进行中（PLG-0 `342f34a`、PLG-1 `233672e`、PLG-2 `355f8df`、PLG-3 `eb2c8ff`、PSI-1 `0e54b83`、PSI-2 `74b59e1`、PSI-3 `f8535e7`、PSI-4 `a30ae38` 已完成；M2/M3 边界与 PSI-3/4 路由/诊断/注入目标达成；下一步 PSI-5 编辑/重构/检查按需推进）
前置：`docs/2026-12-18-platform-infrastructure-plan.md` §5（语言中立化切片 A 已完成；切片 B/C 的模块边界并入本计划的 PLG 系列）
参考结论：`docs/2026-12-18-keyide-platform-infrastructure-gap-report.md` 与 2026-12-19 插件模型调研（IntelliJ / VS Code / Eclipse / Zed / Visual Studio）

## 1. 背景与目标

### 1.1 现状

- keyide 已有可用的基础设施底座：平台/产品分层、`Application`/`Project` 作用域、`ServiceContainer`、typed `ExtensionPoint`、编译期 `Plugin`、进程外 Extension Host（清单/依赖/版本/权限/JSON-RPC/真进程夹具）、LSP/DAP/External System 协议边界、语言包与 Tree-sitter 语法已迁到产品侧。
- 但插件模型还存在结构性问题：
  - 内置插件（Rust `Plugin`）与运行时插件（manifest + JSON-RPC）是两套不同的描述/装配路径；运行时贡献直接写各注册表，没有统一 sink、owner 与事务回滚。
  - `Application` 仍集中知道并构造大多数服务；`PluginHost` 暴露 `Application`，插件可以直接访问整个内核。
  - 平台公共 API 仍暴露 `gpui_kit::App`/`BackgroundExecutor`，中立执行器/宿主能力接口尚未建立。
  - 文件类型/语言/动作/设置/语法注册表存在旁路写入与进程级全局静态表（如 `SyntaxEngine` grammar 注册），缺少按插件归属的清理与动态卸载保证。
  - 缺少可执行的依赖方向/公共 API 边界检查，环境降级与模块循环只能靠人工审查。
- 语言层仍停留在“**语法快照 + LSP**”：
  - `SyntaxSnapshot` 只有高亮 span、折叠区间和大纲符号，没有结构化语法树、文件视图、符号/作用域/引用、语义解析、局部改名、注入语言、stub 索引和检查框架。
  - LSP 服务器缺失/启动失败/未支持某能力时，只剩高亮和折叠；Rust/C/C++ 的本地语义、重命名、查找引用、跨文件符号等能力很弱。
  - 这与 IntelliJ Platform 的 PSI（Program Structure Interface）机制有本质差距：IntelliJ 以 PSI 树/文件视图/引用解析/Stub Index/检查与重构为语言插件契约核心，LSP 不是唯一语义来源。

### 1.2 本计划目标

1. 落地“**微内核 + 单一插件契约 + 静态/动态双形态 + 统一贡献装配流水线**”（PLG 系列）。
2. 完成模块边界收口：平台语言中立、执行器/服务能力中性、`Application` 只做最小组合根、产品静态插件不互相侵入内部（PLG-0..PLG-3，覆盖原切片 B/C 的边界目标）。
3. 在平台内建立中性的 **PSI 风格语言语义层**（PSI 系列）：平台只提供机制与中性数据结构，具体语言解析/语义由静态语言插件提供；PSI 与现有语法快照、LSP、DAP 并存，先保证稳定回退与真实编辑器/索引消费者，再逐步补齐多语言注入与重构/检查。
4. 所有阶段遵守既有纪律：每个切片有真实消费者、契约测试与集成测试；全量门禁 `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿；代码与文档分开提交；默认 CLion 外观/资产/功能不回退；公共插件 API 不暴露 GPUI 类型。

### 1.3 非目标

- 不做原生 `.dll`/`.so` 动态库插件 ABI；不做 OSGi 式运行中模块热替换。
- 不在平台内核实现具体语言语法、类型系统或构建系统逻辑。
- 第一阶段不实现完整 IntelliJ PSI/编译器级语义（完整类型推断、控制流/数据流、跨语言全量重构）；PSI 只定义机制与首批可行能力，语言插件决定语义深度。
- 不强行替换 LSP；PSI 是本地确定性基线/回退与可编辑语义层，LSP 继续作为富语言智能提供者。
- 不做自由 UI 插件 API；外部插件先贡献数据/RPC 处理器，UI 仍由宿主经结构化贡献点渲染。
- 不新增重量级依赖；PSI 核心优先使用现有标准库/workspace 依赖实现。

## 2. 目标架构

### 2.1 分层与依赖方向

```text
keyide（产品组合根）
  ├─ CLION 产品外壳：主题/图标/品牌/面板/设置页/产品工作流
  ├─ 静态产品插件：platform、cmake、git、terminal、vcs-github、language-pack、主题包...
  └─ ProductProfile 决定装载哪些静态插件
        │ 产品 → UI/platform，反向禁止
        ▼
keyide-ui（GPUI 宿主适配，不依赖根产品）
  ├─ DialogRuntime / NotificationRuntime / GPUI 执行器适配
  └─ 通用 UI 宿主协议实现，不含产品主题/图标
        ▼
keyide-platform（微内核 + 语言中立服务）
  ├─ contract：稳定 ID、Plugin/ExtensionPoint、贡献 DTO、语言/PSI/调试/VCS/外部系统 trait、中性执行器能力接口
  ├─ kernel：Application/Project 生命周期、ServiceContainer/作用域、ExtensionRegistry、PluginCatalog、ContributionPipeline、事件、任务、进程、设置、日志/通知
  ├─ infrastructure：VFS、Document、Index、Search、Diff、LocalHistory、ExtensionHost、Remote/Updater/Telemetry
  └─ language：LanguageRegistry、LSP/DAP 协议适配、SyntaxSnapshot、PSI 中性框架
```

约束：

- 平台不得依赖产品 crate、CLion 资产、主题/图标、具体语言/构建系统/调试器名称与 grammar crate。
- `contract` 不依赖 GPUI、不依赖具体服务实现；可以先以 `keyide-platform::contract` 模块落地，稳定后再评估物理拆 crate。
- 平台公共 API 不出现 `gpui_kit::App`、`BackgroundExecutor`、`Window`、`Entity`；GPUI 适配只出现在 `keyide-ui` 或平台边缘适配模块。
- 静态插件之间只能通过 `ExtensionPoint` 或 `contract` 中的稳定服务 trait 交互，不得引用彼此内部实现。
- 平台内部依赖只允许从基础设施到契约/生命周期向内收敛；禁止 `vfs ↔ file_types` 这类循环依赖。

### 2.2 插件模型

三类角色：

| 角色 | 示例 | 加载方式 | 隔离/权限 |
| --- | --- | --- | --- |
| 微内核服务 | 设置、任务、进程、VFS、索引、ExtensionRegistry、ExtensionHost | 平台内置 | 可信，进程内 |
| 静态插件 | CMake、Git、terminal、language-pack、GDB 适配器、主题包 | 编译期链接，随产品启动 | 可信，进程内；贡献仍按 `PluginId` 归属并可清理 |
| 运行时插件 | 第三方语言/调试/主题/命令扩展 | `config/extensions/*.json` 清单 + 独立宿主进程 | 声明权限、宿主裁决；未来可扩展 Wasm 组件强沙箱 |

统一概念：

- **PluginCatalog / PluginManager**：统一登记静态与运行时插件描述符，解析 id 唯一性、必需/可选依赖、版本区间、禁用状态与拓扑顺序；运行时插件可依赖内置插件 id。
- **PluginContext**：插件只通过上下文声明扩展点、注册贡献、注册服务、登记 cleanup；不向插件暴露裸 `Application`。
- **PluginScope**：除 Application/Project 服务作用域外，增加插件生命周期作用域，统一持有插件资源（订阅、任务、子进程、设置 schema、注册记录）。
- **ContributionPipeline**：外部插件贡献走 `校验 → 中性 DTO → 注册 sink → 可回滚记录 → 撤回`；内置插件贡献也通过统一 owner/record 机制登记，消除旁路注册表写入。
- **信任边界如实区分**：进程外宿主首先是崩溃/版本/生命周期隔离；在未加 OS 级沙箱/能力代理前不能宣称安全沙箱。以后通过宿主代理特权操作、限制进程启动环境，或引入 Wasm 组件提升安全边界。

### 2.3 贡献模型

- 目标形态把贡献分两层：
  1. **声明式贡献**（manifest/descriptor）：commands、settings、languages、fileTypes、debugAdapters、themes 等静态数据；工作台无需启动插件进程即可展示命令面板、设置页、语言元数据。
  2. **运行时能力**（宿主 RPC）：命令执行、设置变更推送、语言服务器启动、DAP 场景转换以及后续经宿主裁决的文件/网络/进程能力。
- 当前 `initialize` 握手返回贡献的路径保留为 v1 兼容；v2 清单逐步接管静态声明，握手补充运行时确认与动态能力。
- 所有贡献必须声明权限并在应用前校验；任何字段非法/权限缺失/重复冲突都按“整批拒绝”处理，应用失败回滚已应用部分。
- 现有全局注册表（`FileTypeRegistry`、`LanguageRegistry`、动作表、设置页、`SyntaxEngine` grammar）必须拥有 plugin owner；目标是把它们统一收口为 EP/贡献 sink 的投影或有 owner 的注册接口，禁止无归属全局写入。

### 2.4 PSI 语言语义层

平台提供**中性 PSI 机制**，语言插件提供具体解析与语义：

```text
VFS/Document（版本化文本）
        │ DocumentEvent / version / path
        ▼
PsiService（Project 级服务：异步解析、缓存、失效、取消、解析错误隔离）
  ├─ PsiLanguageProvider / Parser（静态语言插件注册）
  ├─ PsiFileViewProvider（主语言 + 注入语言区域）
  ├─ PsiFile 快照（不可变 arena 节点树：kind/范围/父子关系/错误）
  └─ 能力接口（按需实现，窄契约）：
       PsiSymbolProvider / PsiReferenceProvider / PsiRenameProvider /
       PsiSemanticHighlightProvider / PsiInjectionProvider /
       PsiInspectionProvider / PsiStubProvider
        │
        ├─ Structure 面板 / 高亮器 / 折叠
        ├─ 索引服务（符号、stub、定义/引用/工作区符号）
        ├─ 编辑器动作（定义/引用/重命名/检查/代码修复，按能力路由）
        └─ LSP（可选富语义层；按能力与 PSI 协作/回退）
```

设计要点：

- **数据与行为分离**：`PsiFile` 是不可变节点表 + 索引范围，不把 `Arc<dyn PsiElement>` 挂到每个节点上；语言插件通过 `PsiLanguageService`/各能力 trait 接收 `&PsiFile` + `PsiNodeId` 执行解析/引用/改名，避免对象图开销与循环引用。
- **版本化与缓存**：`PsiService` 以 `(path, document_version, language_id/provider_rev)` 缓存；文档/VFS 变更立即失效旧版本；后台解析用 `TaskService` + 取消令牌，陈旧结果按版本/代际丢弃。
- **解析错误隔离**：语言插件解析失败返回 `PsiError`/诊断，不 panic 拖垮编辑器；不可信/外部插件不直接注册进程内 parser（PSI provider 本阶段只接受静态受信语言插件，未来若支持 Wasm 再定义 WIT 边界）。
- **与现有语法层兼容**：现有 `SyntaxSnapshot`（高亮/折叠/大纲）保留并可由 PSI/语法 provider 适配产出，编辑器高亮器先不破坏；PSI 是增量能力，不是一次性删旧层。
- **与 LSP 协作**：按能力路由且结果带来源（LSP/PSI）：
  - 语法高亮/折叠/大纲：本地 PSI/语法基线始终可用；LSP semantic tokens 可在协商后叠加或替换；
  - 定义/引用/重命名：LSP 能力可用时优先 LSP，否则回退 PSI provider；超时/服务器未 Running 时回退本地；
  - 诊断：LSP 服务器 Running 时使用 LSP，PSI 局部诊断可并行/回退，带 source 区分；
  - 检查/重构：平台提供 PSI 编辑与检查契约，外部插件通过协议逐步扩展。
- **插件生命周期一致**：PSI provider、语法提供者、stub index 都通过贡献 sink 注册并记 owner；外部插件停止/撤回或语言插件禁用时，相关 provider、缓存、引用/索引数据一起失效清理。

## 3. 切片路线

| 顺序 | 切片 | 主题 | 主要产物 | 依赖 |
| --- | --- | --- | --- | --- |
| 1 | PLG-0 | 契约层、执行器与模块边界 | 中性 contract 模块、执行器抽象、Application 装配拆分、依赖边界检查 | 切片 A 已完成 |
| 2 | PLG-1 | 统一插件目录与贡献流水线 | PluginCatalog/Context/Scope、ContributionPipeline/sinks、owner 与回滚 | PLG-0 |
| 3 | PLG-2 | 运行时插件协议 v2 | 静态声明贡献、延迟激活、结构化权限、宿主进程/状态页面升级 | PLG-1 |
| 4 | PLG-3 | 产品静态插件与组合根 | CMake/Git/terminal/language-pack/主题等静态模块边界；产品 profile 组合；C 边界收口 | PLG-1，可与 PLG-2 并行 |
| 5 | PSI-1 | PSI 核心与文档视图 | 中性 PSI 树/解析 Provider/PsiService/版本缓存；首个 Rust/C/C++ PSI provider + 大纲/索引真实消费者 | PLG-0，建议 PLG-1 后 |
| 6 | PSI-2 | 符号、作用域、引用与 Stub 索引 | 符号/引用/解析契约、本地符号索引与 stub 投影、定义/引用/重命名回退 | PSI-1 |
| 7 | PSI-3 | LSP 统一增强路由与诊断合并 | LSP 优先/失败回退 PSI 能力路由、来源标记、诊断去重合并 | PSI-2 |
| 8 | PSI-4 | 文件视图与多语言注入 | FileViewProvider 多语言片段、注入区域映射与聚合消费者 | PSI-2/PSI-3 |
| 9 | PSI-5 | PSI 编辑、重构与检查框架 | PSI 编辑/重命名/检查/快速修复扩展点与按需规则（可选推进） | PSI-2 |

里程碑：M1 = PLG-0 + PLG-1；M2 = PLG-2 + PLG-3（此时语言中立化 B/C 边界完成）；M3 = PSI-1 + PSI-2；M4 = PSI-3/PSI-4 按实际语言需求推进。

## 4. 各切片实施细则

### PLG-0：契约层、执行器与模块边界（原切片 B 的地基，已完成）

**目标**：建立可执行的中性边界，让后续插件模型与 PSI 不把 GPUI/具体服务/产品细节焊进公共契约。

**改动面**：

- 平台新增/收敛 `contract` 边界（可先为 `keyide-platform::contract` 模块并保持旧路径 re-export 兼容）：
  - 稳定 ID 与数据：`PluginId`、`ExtensionPoint`/`ExtensionArea`、`PluginDescriptor` 公共形状、`Version`/`VersionRange`（从 `extension_host/manifest.rs` 提取共享 `version.rs`）、贡献 DTO、能力 trait。
  - 中性运行时能力：`RuntimeExecutor`/调度接口（后台 spawn、dedicated 线程 spawn、取消/唤醒、前台完成回调派发），替代公共 API 中的 `&App`/`&BackgroundExecutor`。
  - 中性服务能力：`TaskRuntime`、`ProcessLauncher`、`FileSystem`、`SettingsAccess`、`EventSink` 等窄接口，供插件与服务依赖。
- GPUI 适配：
  - 现有 `gpui_kit::{App, BackgroundExecutor}` 使用收进 `keyide-ui`/平台边缘适配器；
  - 修改 `TaskService`、`ProcessService`、`LspServer`/`DapServer`、`IndexService`、`ExternalSystemService`、`ExtensionHostProcess` 等公开签名，入参改为中性执行器/运行时句柄；
  - 产品组合根注入 GPUI 适配实现，平台单测使用 Fake/Test 执行器。
- 拆分 `Application` 装配：
  - `Application` 只保留生命周期、容器、总线、设置、任务运行时与扩展注册基础；
  - 抽出平台服务安装器（如 `application/assembly.rs` 或 `assembly/`：`PlatformServices::install(application, runtime)`）与 Project 服务构建器（`ProjectServicesBuilder`），各基础设施模块自行注册安装函数；
  - `open_project_inner` 只调用构建器编排，不逐个了解所有服务实现细节。
- 依赖边界检查：
  - 增加可执行检查（Rust 测试/脚本，纳入 `cargo test`）：Cargo 依赖方向、平台源码公共面不得出现 GPUI 类型名，平台不得出现产品/生态名称（CMake/Git 生态/具体语言名按生产代码范围扫描），模块 `file_types`/`vfs`/`language`/`index` 的依赖方向检查。
  - 至少加入一个“注入违规会被测试抓到”的自测样例（测试夹具/脚本文本），证明检查不是空转。

**真实消费者**：产品 `app::bootstrap_for` 通过新的运行时适配/装配器启动；现有编辑器、索引、LSP/DAP、Extension Host 使用中性执行器继续工作。

**验收**：

- 平台公共 API 无 `gpui_kit::App`/`BackgroundExecutor`/`Window`/`Entity` 签名；
- `Application::new/open_project` 装配代码明显收薄，新增服务无需改大量 `application.rs`；
- 全量门禁与既有测试全绿；`keyide-ui` 与根产品均通过新运行时装配。

**风险**：执行器抽象涉及异步任务/前台回调语义，先保留 GPUI 实现等价行为（spawn order、取消、TestAppContext 的 `run_until_parked` 可驱动），通过现有任务/进程/LSP/扩展宿主测试逐项验证。

**实施记录（2026-12-19，提交 `342f34a`）**：

- **contract / version / runtime**：新增 `keyide_platform::contract` 汇总稳定形状（`PluginId`、`PluginDescriptor`、`Plugin`、`ExtensionPoint`/`ExtensionArea`、`FileTypeId`、`LanguageDescriptor`、运行时贡献 DTO、`Runtime*`、`Version`/`VersionRange`）并定义窄能力 trait（`TaskRuntime`、`ProcessLauncher`、`FileSystem`、`SettingsAccess`、`EventSink`）；`Version`/`VersionRange` 提取到 `version.rs`（`extension_host::manifest` 保持 re-export 兼容），能力 trait 已落实到 `Application`/`Project`/`ProcessService`/`VirtualFileSystem` 实现类/`SettingsService`/`MessageBus`。新增 `runtime.rs`：`RuntimeExecutor`、`Runtime`（Rc 句柄）、`RuntimeContext`（宿主上下文向下转型）、`RuntimeTask`（`Any + Send` 保存底层任务资源，Drop 取消/释放）。
- **中性执行器迁移**：`TaskService`（`spawn`/优先级/完成回调含 `TaskGroup`）、`ProcessService`（`spawn`/`spawn_with_cancel`/`spawn_process`）、`LspServer`、`DapServer`、`ExtensionHostProcess`、`IndexService::{start,rebuild,flush}`、`ExternalSystemService::{start,start_with,retry}`、`BuildService::start` 公共签名全部改为中性 `&Runtime`，平台生产代码与正式依赖移除 `gpui-kit`（平台 `Cargo.toml` 仅在 dev-dependencies 保留 gpui-kit 供既有 `#[gpui_kit::test]` 单测夹具）；平台单测经 cfg(test) 的 `test_support::gpui_runtime` 适配 `TestAppContext`，真实进程集成用测试侧 `PlatformRuntime` 桥接真实平台 executor。
- **GPUI 适配与产品消费**：`keyide-ui::runtime` 新增 `GpuiRuntime`（`from_app`/`with_background`/`dedicated_runtime`）与 `TaskServiceGpuiExt`（`spawn_gpui`/`spawn_with_completion_gpui`/优先级变体，回调仍给 `&mut App`）；产品 `app::bootstrap_for` 经 `Application::with_runtime(config_dir, runtime)` 注入 GPUI 运行时，`Application::runtime()` 暴露给 Build/Index/ProjectImport/ExtensionHost 运行时优先消费（无注入时回退到按调用点构造的适配器）；`Application::new` 保持无运行时核心构造供平台单测/无头嵌入。
- **Application 装配拆分**：新增 `application/assembly.rs`：`PlatformServices::install(application, runtime)` 安装应用级默认服务并记录运行时；`ProjectServicesBuilder` 构建工程服务容器/设置/VFS/Document/模型/外部系统/构建/索引/搜索/本地历史/Diff/Run 与释放挂钩；`open_project_inner` 收敛为工程身份、Disposer、构建器调用与项目生命周期事件登记。`application.rs` 只保留生命周期、容器、总线、设置、任务服务与扩展注册等内核职责。
- **可执行边界检查**：`boundary_tests.rs`（4 条测试纳入 `cargo test`）扫描平台生产源码（剥离注释与 `#[cfg(test)]` 内联测试）禁止 GPUI 公共类型/标识符与产品/生态硬编码（CLion/CMake/GDB/Git/Rust/C++/Tree-sitter 等），检查 `file_types → vfs → language → index` 模块单向依赖、Cargo 依赖方向（平台正式依赖禁 GPUI/UI/根产品，UI 不依赖根产品），并用合成违规源串自测扫描器确实能抓到注入违规。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets`、`cargo test --workspace` 全绿；根包 412 passed、平台 360 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **775 passed**。下一棒 PLG-1（统一 `PluginCatalog`/`PluginContext`/`PluginScope`、`ContributionPipeline` + sinks、owner/回滚与 `SyntaxEngine` 注册表服务化）。

### PLG-1：统一插件目录、上下文与贡献流水线（已完成）

**目标**：让静态内置插件与运行时插件共享一套身份/依赖/贡献所有权模型，所有贡献可校验、可回滚、可清理。

**改动面**：

- `plugin` 模块拆分（如超 400 行拆为 `plugin/{descriptor,catalog,host,context,scope}.rs`）：
  - `PluginCatalog` 统一收集 `PluginOrigin::{Builtin, Runtime}` 描述符，统一解析重复 id、版本/依赖/optional/cycle/禁用；
  - 保留 `PluginId` 单一命名空间；运行时插件可声明依赖内置插件 id（如 `keyide.language-pack`），内置插件当前仍按产品 profile 顺序编译期装载；
  - `PluginContext`（由现有 `PluginHost` 演进）：声明 EP、贡献 EP、注册服务、登记 cleanup；不再向插件代码暴露 `Application` 裸引用（必要内部辅助保留 `pub(crate)`）。
  - `PluginScope`：插件生命周期内的订阅/任务/进程/设置 schema/注册记录持有者。
- 新增 `ContributionPipeline` + sink 接口：
  - 平台模块在应用启动时注册 sink：`CommandSink`、`SettingsSink`、`LanguageSink`、`FileTypeSink`、`SyntaxSink`、`DebugAdapterSink`（后续可扩展 `StatusBarSink`/`ThemeSink`）；
  - 运行时 `HostContributions` 先校验后再经 sink 应用，返回 `AppliedContributions` 记录；失败/停止按记录逆序撤回；
  - 移除/收口旁路写入：`app.rs` 的 `apply_file_type_contributions`/`apply_language_contributions`、`extension_host/service.rs::apply_languages` 及任何直接写 `LanguageRegistry`/`FileTypeRegistry`/设置 schema 的路径统一走贡献记录；
  - `SyntaxEngine` 语法注册改为 Application 级可克隆注册表服务（内部 `Arc<RwLock<...>>`），注册项带 `PluginId` owner，支持按 owner 撤回；后台索引/编辑解析任务持有克隆句柄，不再依赖进程级不可清理静态表；旧 `SyntaxEngine` 便捷入口保留兼容或在过渡期转发。
- 关键所有权约束：
  - 扩展点条目、服务实例、设置 schema 键、动作、文件类型、语言、语法 provider、PSI provider（PLG 后）都有 owner；
  - 撤回必须清理缓存/订阅/任务/进程与注册表记录；动态插件卸载后全局不得保留其对象/闭包（用弱引用/清理钩子/测试验证）。

**真实消费者**：产品 `extension_host_runtime` 的装配/撤回/重启、`plugins::platform`/`language_pack` 的内置贡献、settings `插件` 页的贡献计数与状态。

**验收与测试**：

- 平台契约测试：统一 catalog 混合静态+运行时依赖/optional/cycle/禁用/版本诊断；
- 贡献流水线测试：权限/重复/非法 schema 整批拒绝、失败回滚、按 owner 撤回与重装、语法/语言/文件类型/命令/设置清理；
- 产品集成测试：现有 `p2_2*` 测试 + 静态插件/语言包与运行时插件共存；`language_pack` 缩写/重装后 SyntaxEngine 清理可验证；
- 全量门禁全绿。

**实施记录（2026-12-19，提交 `233672e`）**：

- **插件模块拆分与统一目录**：`plugin.rs` 拆为 `plugin/{descriptor,catalog,context,scope,mod,tests}.rs`。`PluginCatalog`/`CatalogDescriptor`/`CatalogDependency`/`PluginOrigin::{Builtin,Runtime}` 统一解析重复 id、禁用（描述符/用户）、运行时 API 版本、依赖缺失/禁用/失败、optional、版本区间与循环；`load_plugins_for` 与 `extension_host::manifest::resolve_runtime_plugins` 均委托统一解析器。`Application` 维护内置目录（`plugin_catalog()`/`register_builtin_plugin_descriptor`），`ExtensionHostService::resolve_with_application`/`resolve_default_with_application` 合并内置与运行时描述符，产品 runtime/设置插件页/诊断包改用该混合解析；产品语言包登记内置 `core` 描述符，运行时清单可声明依赖 `core` 并做版本区间校验（`p2_2` 产品集成覆盖）。
- **PluginContext / PluginScope**：`PluginContext` 取代 `PluginHost` 主名（`PluginHost` 为兼容别名），移除公开 `application()`/`project()` 裸访问，只保留 `declare_extension_point`/`register_extension`/`register_service`/`settings_service`/`register_setting`/`register_cleanup` 与 `scope()`；`PluginScope` 以 `Disposer` 持有清理回调与任意资源（`hold`），`PluginContext` 自动登记扩展点 owner 清理、服务 `remove_if_ptr` 清理、typed 设置 schema 注销；`Application`/`Project` 持有插件 scope，重装同 id 前先释放旧 scope 防止旧清理误删新贡献。新增 `ServiceContainer::{remove,remove_if_ptr}`、`ExtensionRegistry::remove_plugin_from`、`SettingsService::unregister_owner`、`LanguageRegistry`/`FileTypeRegistry` owner 覆盖栈。
- **ContributionPipeline 与六类 sink**：新增 `contribution.rs`（`ContributionOwner`/`ContributionKind`/`SettingContribution`/`SettingValueKind`/`SyntaxContribution`/`ContributionBatch`/`ContributionSink`/`ContributionReceipt`/`ContributionPipeline`）并作为应用服务安装；`PlatformServices::install` 经各模块安装函数注册 `CommandSink`（`commands`）、`SettingsSink`（`settings/contribution`，设置 schema + `SETTINGS_PAGE_EP`）、`LanguageSink`（`language/registry`，`LanguageRegistry` + `LANGUAGE_EP`）、`FileTypeSink`（`file_types`，`FileTypeRegistry` + `FILE_TYPE_EP`）、`SyntaxSink`（`language/syntax`，`SyntaxRegistry`）与 `DebugAdapterSink`（`debugger/adapters`）；流水线先跑全部 sink 校验再按注册顺序应用，任一应用失败按已应用 sink 逆序回滚并返回种类化错误。
- **运行时贡献与旁路收口**：`ExtensionHostService::apply_contributions` 保留权限/重复/schema 预校验后构造中性 `ContributionBatch` 交流水线，成功返回 `AppliedContributions` 并在内部保存 `ContributionReceipt`；`withdraw_contributions` 改为按回执逆序回滚各 sink（命令、设置页与动态 schema、语言覆盖恢复、调试适配器），失败时同样回滚。删除 `app.rs` 的 `apply_file_type_contributions`/`apply_language_contributions` 与 `extension_host/service.rs::apply_languages`/`apply_commands`/`apply_settings` 直接写入，产品 bootstrap 改调 `contribution::materialize_extension_points`；`src/language_pack.rs` 改为构造 batch 经流水线装配（owner `core`），`file_types::apply_contributions` 旁路入口移除。
- **SyntaxRegistry 服务化**：`language/syntax.rs` 新增可克隆 `SyntaxRegistry`（`Arc<RwLock<BTreeMap<language_id, Vec<owned_grammar>>>>`），注册项带 `PluginId` owner 并支持 owner 覆盖栈/`unregister_owner` 恢复先前 grammar；旧 `SyntaxEngine` 保留为 legacy facade 仅兼容旧测试/嵌入。`PlatformServices::install` 注册 `SyntaxRegistry` 服务（`Application::syntax_registry()`）；`IndexService` 持有克隆句柄并随 `IndexBuildRequest`/增量补丁传入后台构建（`.with_syntax_registry`）；产品 `EditorSession` 保存注册表克隆并传给后台语法解析任务；产品 `language_pack` 的 Tree-sitter 贡献经 `SyntaxSink` 注册，`language_pack::install_contributions` 返回回执可撤回/重装。
- **测试与验证**：平台新增目录混合解析（内置+运行时依赖/版本/禁用/循环/API）、`PluginScope`/重装清理、六 sink 全量应用+回滚恢复覆盖+重装、运行时依赖内置插件等契约测试；产品新增 `language_pack` 撤回/重装清理测试与 bootstrap 后语言包撤回/重装及运行时依赖 `core` 的集成测试，既有 `p2_2*`/真实进程测试保持通过。全量门禁全绿：根包 414 passed、平台 368 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **785 passed**；下一棒 PLG-2（运行时插件协议 v2：manifest 静态贡献、延迟激活、结构化权限与夹具/状态页）或 PLG-3。

### PLG-2：运行时插件协议 v2（声明式贡献、延迟激活、权限）（已完成）

**目标**：把运行时插件从“启动即握手、贡献全靠协议”升级为“清单声明静态贡献、按需激活、权限可约束”。

**改动面**：

- Manifest/API v2（兼容 v1）：
  - `schema_version`/`api_version` 版本化；v2 增加 `contributes`（静态贡献：commands/settings/languages/fileTypes/debugAdapters 等）与 `activation`（`onStartup`/`onCommand:<id>`/`onLanguage:<id>`/`onWorkspaceContains:<glob>`）；
  - 保留 v1 精确行为（旧清单继续按旧协议握手/启动，不强制迁移）；
  - 清单校验：重复贡献 id、未知字段策略、权限与贡献匹配、依赖版本区间。
- 延迟激活与宿主生命周期：
  - 默认不自动启动所有启用宿主；启动/命令调用/语言打开/工作区匹配触发激活；
  - 命令面板/设置页使用 manifest 静态数据即可展示；宿主启动中显示 `Starting`，失败显示 `Failed` 与错误/重试；
  - 握手结果与 manifest 声明合并/对账，避免重复或覆盖越权；
  - 保持单宿主进程隔离、generation 防陈旧事件、崩溃撤回与重启退避（复用并增强现有代际逻辑）。
- 权限模型增强：
  - `RuntimePermission` 扩展结构化约束（如 `process.exec { program, args }`、`fs { roots, read/write }`、`network.http { hosts }`、`command { ids }`、`language { ids }`）；先支持向后兼容的枚举写法 + 可选 `constraints`；
  - 宿主 `HostSandboxPolicy` 扩展为统一能力裁决中心；插件宿主进程启动使用最小环境、明确 cwd/进程组，特权操作优先由宿主 RPC 代理执行；
  - 明确文档与诊断口径：当前进程隔离是稳定性边界，OS/Wasm 强沙箱另行立项（后续可选方案：OS sandbox 或 Wasm 组件插件）。
- 夹具与真实进程测试：
  - `keyide-extension-host-fixture` 扩展 v2 模式：声明静态命令/设置/语言 + 启动激活计数 + 权限探针；
  - 测试 v1/v2 兼容、无 `onStartup` 不启动进程、命令首次调用激活、缺权限拒绝且不影响宿主健康、清单错误诊断、插件崩溃撤回后静态贡献状态等。
- 设置「插件」页升级：
  - 显示静态贡献计数/摘要、激活方式、运行状态（未激活/启动中/运行中/失败/已停止）、权限与最近错误；
  - 启用/禁用/重启/重试交互沿用并补齐静态元数据展示。

**验收**：真实夹具进程集成覆盖上述路径；旧 v1 插件测试不改语义全部通过；无 UI 阻塞；全量门禁全绿。

**实施记录（2026-12-19，提交 `355f8df`）**：

- **Manifest/API v2（v1 兼容）**：`extension_host/manifest.rs` 新增 `schema_version`/`api_version` 双版本（v1 缺省保持 1，v2 为 2；`EXTENSION_HOST_API_VERSION_V2`/`LATEST_EXTENSION_HOST_API_VERSION`/`SUPPORTED_*`，缺省一侧随 v2 归一），`contributes`（`HostContributions` 统一 DTO，含 `commands`/`settings`/`languages`/`fileTypes`/`debugAdapters`）与 `activation`（`onStartup`/`onCommand:<id>`/`onLanguage:<id>`/`onWorkspaceContains:<glob>` 字符串规则 `ActivationRule`/`ActivationTrigger` + 通配匹配）；`RuntimePermission` 保持旧字符串枚举兼容，新增 `RuntimePermissionGrant`/`PermissionConstraints` 支持 `process.exec { program, args }`、`fs { roots, read, write }`、`network.http { hosts }`、`command { ids }`、`language { ids }`；v2 顶层未知字段与权限约束未知字段严格拒绝并进入清单错误诊断，静态贡献重复 id/key、缺权限、约束 ids 不匹配、激活规则空值/重复与非法约束均在 `validate_runtime_descriptor` 拒绝；v1 精确保持 `onStartup` 隐式激活且不允许 `contributes`/`activation`。
- **目录解析兼容多 API**：`PluginCatalog::resolve_supported` 接受一组 API 版本（`resolve` 保持精确单版本）；`ExtensionHostService::resolve_default`/`resolve_default_with_application` 支持 v1+v2，显式 `resolve_with_application(..., host_api_version)` 保持精确语义；运行时服务 `initialize_params` 按清单 API 版本握手。
- **静态贡献物化与握手对账**：`ExtensionHostService::materialize_static_contributions[_for]` 用统一 `ContributionPipeline`（owner=插件 id）应用清单静态贡献并建立 `HostStatus::Inactive` 快照；产品 `bootstrap_for` 在核心扩展点/扩展点投影后调用，平台 `apply_contributions` 亦自动补物化。v2 握手先按类别对账：精确重复静态项去重跳过、同 id/key 内容冲突拒绝、新增项（含文件类型）校验权限/约束后只以动态增量应用流水线；`AppliedContributions` 返回合并后的有效命令/设置/语言/文件类型/调试适配器；同 owner 静态+动态设置页在 `SettingsSink` 合并为单页。
- **同 owner 回滚与静态保留**：动态回执撤回（崩溃/停止）时按回执逆序回滚后重新物化静态贡献，保留静态命令/设置/语言/文件类型/调试适配器与设置磁盘值；`withdraw_static_contributions` 仅在禁用/卸载时撤回静态贡献；设置页 v1 卡片保持紧凑（额外激活/静态行仅 v2 显示），避免回退既有交互。
- **延迟激活与生命周期**：`ExtensionHostRuntime` 安装平台 `ActivationHook`；v1 与 v2 `onStartup` 启动、`onCommand` 静态命令 handler 先排队 `CommandExecuteParams` 再激活并在握手后冲刷 `command/execute`、`EditorSession::open_file` 解析语言后调用 `activate_for_language` 触发 `onLanguage`、启动时对 `onWorkspaceContains` 做有界工作区扫描匹配；v2 无匹配规则不拉起进程且显示 `Inactive/未激活`；依赖宿主递归激活、语言/工作区自动触发失败后退避（250ms 起指数退避至 30s，命令/设置页手动重试绕过并在成功后清零）、保留实例 generation 防陈旧事件与崩溃隔离。
- **结构化权限与进程边界**：`HostSandboxPolicy` 成为 `processSpawn`/`network`/`fileSystem` 反向能力请求的统一能力裁决中心（声明集合 + 约束逐项校验，越权 `-32003`，支持程序/参数、根目录+读写、主机/通配子域及 command/language id 约束）；`ProcessConfig` 增 `env_clear`，`ExtensionHostProcess::spawn` 用最小环境白名单（基础系统/临时目录/终端变量）+ 清单 `entry.env`，工作目录优先清单 `working_directory`，否则产品项目根/当前目录，沿用独立进程组/进程树隔离；诊断快照写入口径 `isolation.kind=process`、`strong_sandbox=false`（进程隔离是稳定性边界，不等同 OS/Wasm 强安全沙箱）。`contract`/`extension_host` 导出 PLG-2 新类型；夹具 `keyide-extension-host-fixture` 增 `--v2`（API v2、空协议贡献、启动激活计数日志）、`--emit-dynamic`（动态握手贡献用于对账）、`fixture/info`（API/cwd）与 `fixture/env`（最小环境探针）。
- **设置「插件」页**：v2 显示激活方式、静态贡献计数摘要、结构化权限、状态（未激活/启动中/运行中/失败/已停止/已禁用）、最近错误/最近激活与重试/启动/重启/停止/启用禁用入口；禁用撤回静态贡献、启用恢复静态贡献且无启动/工作区规则时保持未激活；汇总计数加入未激活。
- **测试与验证**：平台新增 v2 清单解析/校验（含未知字段、约束 ids、非法激活/权限）、多 API 目录解析、静态物化+握手对账/冲突/越权/回滚保留静态+合并设置页、结构化沙箱约束契约测试；产品新增 `p2_2d_tests.rs` 真实夹具进程集成覆盖无 onStartup 不启动、命令首次激活并转发、v2 动态贡献对账、结构化权限探针拒绝不影响健康、最小环境/cwd、崩溃后静态贡献保留与重试、停止/禁用/启用、设置页元数据，以及 `onStartup`/工作区 glob/编辑器打开语言触发/失败退避/手动重试。全量门禁全绿：`fmt`、`clippy -D warnings`、`check --all-targets`、根包 416 passed、平台 372 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **791 passed**（5 ignored）；下一棒 PLG-3（产品静态插件与组合根）或 PSI-1（PSI 核心与文档视图）。

### PLG-3：产品静态插件与组合根（原切片 C 边界收口）（已完成）

**目标**：平台和 UI 层完全独立于产品/生态；产品静态插件按契约隔离并由 profile 组合，避免形成另一个“产品大内核”。

**改动面**：

- 平台/`keyide-ui`：
  - 清除残余的产品/生态语义、默认 GDB/CMake/语言名称、CLion 主题/图标/品牌依赖；
  - `keyide-ui` 只保留通用 GPUI 宿主适配。
- 根产品静态插件边界：
  - `cmake`、`git`、`vcs-github`、`terminal`、`language-pack`/`language::syntax`、`platform`（GDB/测试 runner 等）各自保持独立模块/插件单元，只能经 `contract`/EP 交互，禁止直接 `use crate::plugins::<other>::内部`；
  - `ProductProfile` 只做组合声明与产品外观/品牌/面板贡献；构建 `minimal` 时可按 feature/crate 边界排除 CLion 专属插件（先验证模块边界，是否物理拆 crate 按构建收益决定）；
  - 工程/语言/扫描策略/产物 key 等产品约定留在产品层。
- 依赖边界测试：
  - 产品静态插件依赖矩阵检查（如禁止 `cmake` 引用 `git` 内部、禁止 UI 引用具体插件）；
  - 平台架构测试扩展到产品 crate：根产品插件只能通过 `keyide_platform` 公共契约引用平台；
  - 真实消费者：`minimal` 产品在排除 CLion 插件组合时仍能构建/运行（编辑器、文件树、命令、设置、搜索、通知等核心能力不回退）。

**验收**：CLion 默认外观/资产/功能不回退；`minimal` 组合测试通过；平台无产品/生态硬编码；架构测试可执行并通过；全量门禁全绿。

**实施记录（2026-12-19，提交 `eb2c8ff`）**：

- **平台/`keyide-ui` 中性收口**：平台 `ProgramConfigurationFactory` 默认运行模板不再内置 `"python"`（改为中性占位程序）；`DapClient` 增 `DebugClientInfo`（默认 `debug-client`/`Debug Client`/`debug-adapter`/`en-US`）并允许 `set_client_info` 注入，`initialize` 不再硬编码产品名/适配器 id，`DapServer` stderr 前缀去品牌；产品 `debug/session.rs` 在启动调试会话时注入产品 DAP 身份（`CARGO_PKG_NAME`/`zh-CN`）保持既有行为。平台生产源码中残留的 CLion/IntelliJ/JetBrains 注释与外观文档改为中性表述；`boundary_tests.rs` 的生态词表加入 `python`/`clangd`/`rust-analyzer`/`xcode`/`eclipse`；`keyide-ui` 保持仅通用 GPUI 运行时/对话框/通知适配。
- **静态插件依赖收口（只经公共契约/EP）**：产品新增 `src/product_conventions.rs` 作为产品约定共享层（`compile_commands` 产物 key、`test.command` 设置 key、默认产品 GDB 适配器配置）；`project_import` 重导出产物 key、`test_runtime` 重导出 `TEST_COMMAND_KEY`（`settings_schema`/`debug` 继续经产品约定读取默认适配器，实际 GDB 配置只在产品约定/`platform` 单元）。`VcsRevisionContentSource` 迁入平台 `diff::VcsRevisionContentSource`，产品 `diff.rs` 只保留工作区内容来源与扩展点声明，`plugins/git.rs` 直接经平台契约复用；`platform` 单元自包含 `platform/command_runner.rs`（`CommandTestRunner`/`CommandTestRunnerProvider` 经 `TEST_RUNNER_PROVIDER_EP` 贡献，读取 `test.command` 约定），原 `test_runtime/command.rs` 删除，`test_runtime` 只保留运行时状态/报告。所有静态插件（`platform`/`cmake`/`git`/`terminal`/`vcs_github`/`minimal`）改为直接调用 `keyide_platform::tool_windows::contribute` 等平台公共契约，不再引用 `crate::plugin`/`crate::debug`/`crate::test_runtime`/`crate::diff` 等产品核心内部；`language_pack.rs` 改用 `Application::logs()`，只与同属语言包单元的 `crate::language::syntax` 及 `product_conventions` 交互。
- **可执行架构边界测试**：平台 `boundary_tests.rs` 新增产品静态插件扫描：识别 `cmake`/`git`/`vcs-github`/`terminal`/`platform`/`minimal`/`language_pack`/`language/syntax` 单元，禁止插件间直接引用（`crate::plugins::*` / 兄弟 `super::*`）、禁止插件单元依赖 GPUI/UI 宿主、禁止绕过契约引用未允许的产品内部模块；扫描产品核心/UI 生产源码禁止引用具体插件模块（组合根 `src/product.rs` 与 `src/plugins/mod.rs` 例外）；含注入违规自测（跨插件引用、内部模块引用、GPUI 依赖、UI 引用具体插件均能被抓出）；校验全部静态插件单元存在避免空扫描。
- **真实消费者（`minimal`）**：`ProductProfile`/`MINIMAL` 组合声明保持不变（仅装载 `minimal` 独立单元 + 核心编辑区，不加载 `platform`/`cmake`/`git`/`terminal`/`vcs-github`），`src/product.rs` 集成测试扩展断言 minimal 下无 GDB 调试适配器、无命令测试 runner 提供者、无 Git VCS 提供器、无 CMake 外部系统贡献，同时核心语言包/设置/命令面板/文件树/编辑器/通知仍可用；物理拆 crate/feature 按构建收益留待后续，本轮以模块边界与可执行架构测试收口。
- **验证与计数**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 根包 416 passed、平台 374 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **793 passed**（5 ignored）。默认 CLion 外观、图标/主题资产与全部既有功能测试不回退；下一棒 PSI-1（PSI 核心与文档视图）。

### PSI 调研与开源复用原则（2026-12-19 修订）

**IntelliJ Community PSI 深度参考（只借设计/API 分层，不移植 JVM 实现）：** PSI 是 AST/CST 之上的语义树（`PsiElement`/`PsiFile`）；PSI 文件属于 project 作用域、按需创建弱引用/可回收；`FileViewProvider` 让一个文件拥有多棵语言 PSI 树（语言注入）；`PsiReference`/`PsiPolyVariantReference`/`ResolveResult` 把“使用点 → 声明”与解析解耦，允许失败、soft 与多候选；`PsiScopeProcessor` 沿作用域解析声明；`PsiReferenceContributor` 可按 element pattern 为既有节点贡献引用；`StubTree`/`StubIndex` 只保存可序列化的外部可见声明，完整 PSI/AST 按需加载；`LighterAST`/`LightStubBuilder` 用于索引期避免重型 AST；`PsiModificationTracker`/`CachedValue` 驱动版本化缓存；`DumbService`/索引状态隔离后台索引与编辑；`PsiDocumentManager` 负责 PSI/Document 同步与修改事务；`MultiHostInjector`/`InjectedLanguageManager` 管理注入片段与宿主偏移映射。我们保留这些核心语义，但以不可变 PSI arena 快照 + side table + DocumentService 原子编辑实现，不做 Java 式 PSI 类继承树。

**开源复用清单：**

| 来源 | 许可证 | 用途 |
| --- | --- | --- |
| IntelliJ Community PSI 文档/接口 | Apache-2.0 | 只参考 `PsiElement/PsiFile/FileViewProvider/PsiReference/StubIndex/PsiModificationTracker/MultiHostInjector/DumbService` 设计，不复制代码 |
| Tree-sitter + `tree-sitter-{rust,c,cpp}` | MIT | 现有 CST/增量解析/Query/QueryCursor；PSI-1 已复用 |
| Helix `runtime/queries/{rust,c,cpp,markdown}` | MPL-2.0（保留文件级声明） | PSI-2 移植 `locals.scm`（`@local.scope`/`@local.definition.*`/`@local.reference`/discard `@_`）、`tags.scm`、`folds.scm`、`highlights.scm`、`injections.scm`；标记等查询可直接用 `tags.scm` |
| nvim-treesitter `runtime/queries/{rust,c,cpp,markdown}` | Apache-2.0 | 与 Helix 查询比对择优/备份，优先 Apache-2.0 来源；按文件头登记来源与许可证 |
| tree-sitter-tags / tree-sitter-highlight crates | MIT | 评估直接依赖（需兼容项目 tree-sitter 0.27）；不兼容则移植其 MIT 算法或用 Query 直接实现 |
| rust-analyzer / rowan | MIT/Apache-2.0 | 借鉴不可变 green/red tree、错误恢复、作用域收集、版本戳缓存思路；不把 Rust 专用 rowan/salsa 引入平台 |
| stack-graphs（GitHub） | MIT/Apache-2.0 | 已归档不再维护：只借鉴 file-incremental name resolution 概念，不作为核心依赖 |
| 现有 `language::lsp` + `lsp-types` | 项目现有 | LSP 增强主引擎继续复用，不引入 `tower-lsp` 重写客户端 |

**许可证纪律：** 复制的 `.scm`/算法片段在文件头与 `THIRD_PARTY_NOTICES` 登记来源、许可证、grammar 版本；不引入 GPL/AGPL；MPL-2.0 仅按文件保留声明。

### PSI-1：轻量 PSI 核心与 Tree-sitter Provider（已完成）

**目标**：在平台内建立中性、版本化、可缓存的 PSI 树基础设施，并让现有 Rust/C/C++ 语法能力成为第一个真实 PSI provider。

**平台新增（建议位置 `crates/keyide-platform/src/language/psi/`）**：

- 核心数据（纯中性、无 GPUI/具体语言）：
  - `PsiElementId`（文件内局部 id）、`PsiElementKind(String)` 或稳定字符串 id、`PsiRange`/byte range + `TextRange` 转换辅助；
  - `PsiNode { id, kind, parent, children, range, flags/attributes? }`；
  - `PsiFile` 不可变快照：language id、document version、根节点、arena 节点表、解析诊断列表、`has_errors`；
  - `PsiParseInput`（path、version、text、可选语言上下文）与 `PsiError`；
  - `PsiLanguageProvider` / `PsiParser`：`fn parse(&self, input: &PsiParseInput) -> Result<PsiFile, PsiError>`；由静态语言插件经贡献 sink 注册，带 owner/provider revision。
- `PsiService`（Project 级服务，通过 `Project::psi()` 暴露）：
  - `psi_file(path) -> Option<PsiFile>` / `ensure_parsed` / 异步刷新；按 `(path, version, provider_rev)` 缓存旧快照；
  - 订阅 Document/VFS 变更使旧快照失效；后台解析走 `TaskService` + 取消令牌 + 版本/代际校验；陈旧结果丢弃；
  - 内存有界（LRU/按项目规模上限），提供确定性失效/清理接口；
  - `dispose`/plugin withdraw 清理缓存与 provider。
- 兼容桥：
  - `SyntaxSnapshot` 继续保留；提供从 PSI/语法 provider 到 `SyntaxSnapshot` 的适配接口（高亮/折叠/大纲），保证编辑器高亮/折叠/Structure 面板不因 PSI 引入而回退。
- 编辑器/索引接线：
  - 产品 `src/language/syntax` 的 Rust/C/C++ Tree-sitter provider 改为实现 `PsiLanguageProvider`（节点树由 Tree-sitter 树转换/暴露，保留现有 query 高亮/折叠/大纲）；
  - `IndexService` 符号提取、`dock/structure.rs` 大纲消费 PSI 符号来源（可通过 PSI→SyntaxSnapshot 适配或直接 PSI outline 助手）；`SyntaxEngine` 旧路径保留兼容过渡；
  - 打开/编辑/保存文档触发 PSI 刷新（与现有高频输入后台解析节流/版本丢弃策略一致）。

**测试与验收**：

- 平台契约测试：fake `PsiLanguageProvider` 解析简单嵌套语言；版本变更失效、取消/版本丢弃、缓存淘汰、解析 error 不 panic、provider 注销清理；
- 产品集成：Rust/C/C++ 大纲/结构面板、索引符号搜索当前测试保持通过并切换到 PSI 来源；plugin/语言包卸载后 provider 与缓存清理；
- 架构测试：`language/psi` 无具体 grammar 依赖、无 GPUI；PSI provider 只能经贡献流程注册；
- 全量门禁全绿。

**实施记录（2026-12-19，提交 `0e54b83`）**：

- **平台 `language/psi` 核心**：新增 `types.rs`（`PsiNodeId` arena、`PsiByteRange`、`PsiNode`、`PsiSymbol`、`PsiDiagnostic`/`PsiSeverity`、不可变 `PsiFile`、`PsiElementRef` parent/children/text/containing_file 视图、`node_at_offset`）、`provider.rs`（`PsiLanguageProvider`/`PsiParseInput`/`PsiParseOutcome`/`PsiError`/`PsiContribution`、`PsiProviderRegistry` owner 覆盖栈 + 撤回恢复）、`service.rs`（Project 级 `PsiService`、`PsiDocument`、缓存键 `(path, language_id, document_version, provider_revision)`、LRU 上限、`cached_document`/`psi_file`/`syntax_snapshot`/`parse_uncached`/`invalidate`/`clear`、取消与 provider revision 失效）与 `contribution.rs`（`PsiSink`，新增 `ContributionKind::Psi`、`ContributionBatch.psi`，校验空语言/重复语言、owner 应用与回滚）。
- **服务/贡献接线**：`PlatformServices::install` 注册 `PsiProviderRegistry` 与 `PsiSink`；`ProjectServicesBuilder` 创建并注册 `PsiService`（`Project::psi()`），Project 释放挂钩清缓存；`Application::psi_registry()` 导出 provider 注册表；`contract.rs`/`lib.rs` re-export PSI 公共类型；`ExtensionHostService` 批次构造补 `psi: Vec::new()`。
- **产品 Tree-sitter provider**：新增 `src/language/psi.rs`，`TreeSitterPsiProvider` 支持 Rust/C/C++：单次 tree-sitter 解析生成 PSI arena（named/error/missing 节点、字节范围、文本边界钳制）、`ERROR`/missing 语法诊断、由 tags 查询大纲生成 `PsiSymbol`、复用同一语法树产出 `SyntaxSnapshot` 高亮/折叠/大纲兼容桥；provider revision 固定 `1`；`builtin_psi_contributions()` 经语言包流水线（owner `core`）注册；`language::syntax` 暴露 `parse_tree`/`snapshot_from_tree`/`BuiltinGrammar` 供共享。
- **真实消费者接入与回退**：`EditorSession` 持有 `Project::psi()` 句柄，后台语法解析优先调用 `PsiService::parse` 并消费其 `syntax` 兼容快照，PSI 不支持/失败/无桥时回退旧 `SyntaxRegistry.parse`；`ProjectServicesBuilder` 将 `PsiService` 注入 `IndexService::with_psi`，全量/增量/单文件索引优先消费 `PsiDocument.file.symbols`（`parse_uncached` 不污染文档缓存），缺 provider 或无符号时回退 `SyntaxRegistry`；`dock/structure.rs` 通过 `EditorTab::syntax_snapshot` 消费同一桥接快照，默认高亮/折叠/Structure 行为不变。
- **测试与验证**：平台新增 4 条 PSI 契约测试（provider owner 覆盖/恢复/空语言拒绝、Service 缓存/版本/revision 失效/LRU/取消/撤回清理/元素视图、PsiSink 校验与回滚）和 1 条架构测试（`language/psi` 不得依赖 tree_sitter/lsp_types/gpui）；产品新增 3 条 Tree-sitter provider 测试（Rust arena/符号/SyntaxSnapshot、C/C++ 与错误恢复、Unicode 边界与取消）与 1 条 `language_pack` 集成测试（Project PsiService、SyntaxSnapshot 桥、IndexService 符号索引）；更新语言包贡献/撤回断言 PSI provider 清理。门禁全绿：根包 420 passed、平台 379 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **802 passed**（5 ignored）；下一棒 PSI-2（Stub 索引、符号/作用域/引用解析与本地回退）。

### PSI-2：Stub 索引、符号/作用域/引用解析与本地回退（已完成）

**目标**：从“节点树”升级到“可导航/可引用的语义模型”，为无 LSP 场景提供本地定义/引用/重命名回退，并为工作区符号索引提供轻量 stub。

**平台新增**：

- 中性语义 DTO 与窄能力 trait：
  - `PsiSymbol { id?, name, kind, range/selection, detail?, parent?, visibility? }`（可与现有 `DocumentSymbol` 复用字段）；
  - `PsiScope`/`PsiReference { range, target: Option<PsiResolvedTarget>, kind }`、`PsiResolveResult`；
  - `PsiSymbolProvider`（文件/节点符号）、`PsiReferenceProvider`（引用查找）、`PsiResolveProvider`（声明/定义解析）、`PsiRenameProvider`（准备/执行改名编辑）、`PsiSemanticHighlightProvider`（可选局部语义高亮）。
  - 语言插件按能力实现；平台不假设语言语义。
- `PsiService` 扩展：
  - 文件内外引用/符号查询 API；跨文件解析通过项目内容根/路径服务/语言插件查询；
  - 解析结果按 PSI 版本缓存；文档变更失效相关文件（或保守失效项目索引层）；
  - `PsiStub` / `PsiStubProvider`：语言插件从 PSI 产出轻量符号/引用 stub（id/name/kind/range/文件），由工程索引/缓存保存，供全工程符号与引用查找，避免每次解析整棵 PSI 树；持久化可先复用 `IndexService` cache 或先内存实现再落盘。
- 能力路由：
  - 定义/引用/重命名等编辑器动作统一经路由：LSP 能力可用优先 LSP；未协商/未运行/超时则回退 PSI provider；结果/诊断带来源，避免双来源重复。

**真实消费者与测试**：

- 产品 Rust/C/C++ 首个 PSI provider 提供基础声明/引用（至少函数、结构体/类、方法、模块/命名空间等已有 Tree-sitter query 能支持的符号）；`Rust/C/C++` 在无 LSP 时：
  - Structure 大纲/工作区符号搜索继续有结果；
  - 转到定义/查找引用/重命名至少对同类符号有本地基线回退（无法解析时返回空/降级并记录原因，不误报崩溃）。
- 平台 fake PSI provider 契约测试覆盖跨文件引用解析、作用域遮蔽、重命名编辑范围、stub 数据生成/失效/清理；
- 与 LSP 共存集成测试：LSP 可用时优先、LSP 缺失/超时回退 PSI；结果来源标记正确；
- 全量门禁全绿。

**修订要点**：以 IntelliJ `PsiReference`/`PsiPolyVariantReference`/`ResolveResult`/`PsiScopeProcessor`/`StubTree`/`StubIndex` 为蓝本；`PsiStubTree` 只存外部可见声明，`LightStubBuilder` 对非打开文件直接 tree-sitter + `tags.scm` 生成 stub（不建完整 PSI）；`PsiStubIndex` 按 `(language, kind, name)` 索引并支持 unsaved overlay；`PsiResolveService` 合并局部作用域（Helix/nvim-treesitter `locals.scm` 捕获）与 stub 跨文件符号，解析失败/多候选/soft 如实表达；引用搜索先查 stub 候选文件再解析，重命名产出 `PsiFileEdit` 校验 Document version 后经 `DocumentService` 原子应用。缓存依赖 `PsiStamps`（文件版本/provider revision/index generation）。

**实施记录（2026-12-19，提交 `74b59e1`）**：

- **平台语义 DTO 与窄能力 trait**：`types.rs` 扩展 `PsiScope`/`PsiLocalDefinition`/`PsiLocalReference`/`PsiTarget`/`PsiResolveResult`/`PsiReferenceMatch`/`PsiTextEdit`/`PsiRenamePlan`，`PsiFile` 增作用域/局部定义/局部引用 side table；`provider.rs` 新增 `PsiSymbolProvider`/`PsiResolveProvider`/`PsiReferenceProvider`/`PsiRenameProvider`/`PsiStubProvider` 窄能力 trait（`PsiLanguageProvider` 组合 supertrait，默认实现保留语言中立解析）与 `PsiSemanticRequest`。
- **Stub 索引与版本戳**：新增 `language/psi/stub.rs`（`PsiStub`/`PsiStubTree`/`PsiStubRef`/`PsiStubIndex`/`PsiStamps`/`PsiStampSnapshot`）：索引按名字→候选文件路由、支持语言过滤/查询/上限、替换/删除/清空与 generation；`PsiStubTree::from_psi_file` 由符号 side table 兜底派生并推导容器/限定名；`PsiService` 增 stub index/stamps/known_files/overlay、`with_file_reader`、`source_text`（overlay 优先）、`build_stub_tree`（优先 provider 轻量 `stub_tree`，否则回退解析 PSI）、`refresh_stubs_from_text`、`lookup_stubs`/`search_stubs`（剔除 provider revision 变化/撤回的陈旧条目）、`remove_file`，`parse` 记录 overlay 与 Stub 索引，`clear` 同步清理。
- **本地解析/引用/重命名**：`PsiService::{definition_at,references_at,prepare_rename_at,rename_at}` 合并局部作用域链遮蔽（同作用域最近声明、沿 parent 回溯）与 StubIndex/当前文件符号全局回退；返回 `PsiResolveResult` 的 soft/多候选 poly variant；全局引用/重命名扫描已知同语言文件（可按 overlay 读未保存文本）并跳过局部绑定与其他声明，输出字节范围 `PsiRenamePlan`（`is_local_only` 标记局部重命名）；取消令牌与 provider 不支持/解析失败均返回错误或软结果不 panic。
- **产品 provider 与查询移植**：`src/language/psi.rs` 新增 Rust/C/C++ locals 查询（`src/language/psi/queries/{rust,c,cpp}.locals.scm`，源自 nvim-treesitter，Apache-2.0 SPDX/来源声明并登记于 `THIRD_PARTY_NOTICES.md`）提取作用域/局部定义/引用；实现 `PsiStubProvider::stub_tree`：直接 tree-sitter 解析 + tags 查询（`outline_from_tree`）构建 stub 树而不建 PSI arena；`validate_new_name` 校验 Rust/C/C++ 标识符；单次解析仍同时产出 `PsiFile` 与 `SyntaxSnapshot` 兼容桥。
- **真实消费者接线**：`IndexService::index_symbols` 改消费 `PsiService::refresh_stubs_from_text`（LightStubBuilder 真实入口；provider 缺省/空结果回退 `SyntaxRegistry` 大纲），文件移除同步 `PsiService::remove_file`；`language/providers.rs` 新增 `PsiDefinitionProvider` 与 `FallbackDefinitionProvider`：LSP 声明 definition 能力时优先，LSP 失败/返回空时回退 PSI，`EditorSession::open_file` 在无 LSP 时直接安装 PSI 定义 provider，`rebind_language_service` 保持回退；`EditorSession` 文档高亮（`Ctrl+Shift+F7`）无 LSP/未声明能力时回退 PSI `references_at`，`Shift+F6` 重命名无 LSP/不支持时回退 PSI `prepare_rename_at`/`rename_at` 并转成 `WorkspaceEdit` 经既有 `apply_workspace_edit` 跨文件写回；Structure 大纲与语言包撤回/重装行为不回退。
- **测试与验证**：平台新增 4 条 PSI-2 契约测试（StubIndex 路由/语言/搜索/generation/清理；LightStubBuilder 不触发完整 parse；局部作用域遮蔽/引用/重命名/非法名/取消/软失败；跨文件 Stub 解析/引用/重命名/poly variant/局部遮蔽跳过/overlay/单文件移除），并在既有缓存/revision 测试补充 Stub 版本失效断言；产品新增 2 条 provider 测试（Rust locals/作用域/stub_tree、C/C++ locals 捕获）、1 条 `language_pack` 集成（IndexService 增量构建填充 Stub 索引 + Rust/C 无 LSP 跨文件定义/局部解析/引用/重命名）、1 条 providers 路由测试（LSP 优先/失败/空结果回退 PSI + 纯 PSI provider）与 2 条 `EditorSession` 集成（无 LSP PSI 跨文件重命名/定义 provider 安装、无 LSP PSI 用法高亮）。门禁全绿：根包 426 passed、平台 383 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **812 passed**（5 ignored）；下一棒 PSI-3（LSP 统一增强路由与诊断合并）与 PSI-4（文件视图/多语言注入）。

### PSI-3：LSP 统一增强路由与诊断合并（已完成）

**目标**：LSP 作为高级语言能力主引擎，PSI 作为即时结构与本地回退；统一能力路由、超时/不可用降级、来源标记与诊断去重。

**改动面**：

- 产品 `LanguageFeatureRouter`：按能力矩阵决策（补全/hover/签名/格式化/code action/类型诊断仅 LSP；大纲/折叠/高亮/语法诊断 PSI 即时；定义/引用/重命名 LSP 优先，LSP 未运行/未声明能力/失败/超时回退 PSI；工作区符号 PSI stub 优先并可合并 LSP）；结果带 `Lsp|Psi|Builtin` 来源与文档/provider/index 版本。
- 诊断合并：PSI 语法错误即时可见，LSP 诊断到达后按范围/消息去重并优先 LSP；诊断来源字段透传 Problems/编辑器。
- 真实消费者接线：`language/providers.rs`、`LanguageRuntime`、编辑器动作与 Problems/Structure 面板；不把 LSP 类型泄漏到平台/UI。
- 测试：fake LSP + fake PSI 覆盖优先/回退/超时/来源/去重；真实 rust-analyzer/clangd 可用时验证；LSP 缺失时本地定义/引用/重命名基线仍工作。

**验收**：矩阵行为一致、双来源不重复、失败降级可见且不阻塞编辑；全量门禁全绿。

**实施记录（2026-12-19，提交 `f8535e7`）**：

- **产品 `LanguageFeatureRouter`（`src/language/router.rs`）**：定义 `FeatureSource::{Lsp,Psi,Builtin}`、`LanguageFeature`、`RoutePolicy`/`policy_for` 与 `LanguageFeatureRouter`；能力矩阵固定：补全/hover/签名/格式化/code action/语义诊断仅 LSP，大纲/折叠/高亮/语法诊断仅 PSI/内置，定义/引用/重命名/文档高亮 LSP 优先并回退 PSI，工作区符号 PSI stub 优先且保留 LSP 覆盖层（IndexService 既有合并）；`RouteDecision` 明确 primary/fallback/degraded 原因，`RouteMeta` 携带来源与 `FeatureStamp { document_version, provider_revision, index_generation }`；`run_lsp_request` 用 `futures::future::select` 与调用方超时 future 竞速（产品新增直接依赖 `futures`，登记 `THIRD_PARTY_NOTICES.md`）。
- **异步路由方法**：`definition`/`references`/`document_highlights`/`prepare_rename`/`rename` 统一 LSP 优先、超时/失败/未声明能力回退 PSI，并以 `Routed<T>` 返回来源与降级原因；定义/引用/文档高亮 LSP 权威空结果不误触发 PSI（文档高亮保持既有“LSP 清空即清空”行为，定义空结果按 PSI-2 约定回退本地）；重命名 LSP 返回 None 视为权威不可重命名，LSP 失败/超时则回退 PSI 跨文件计划并转换为 `WorkspaceEdit`。
- **诊断合并**：`psi_file_diagnostics` 将 PSI 语法诊断转为中性 `Diagnostic`（来源 `keyide.psi`、保留错误码）；`merge_diagnostics(lsp, psi)` 以 LSP 优先，去重规则为同范围或归一化消息相等/包含，独立 PSI 语法诊断保留并排序，LSP 原始 `source`（如 `rust-analyzer`）透传；`RouteMeta::failure_reason` 仅在失败/超时/异常降级时输出警告日志，正常无 LSP 的 PSI 回退不刷噪声。
- **真实消费者接线**：`providers.rs` 定义跳转改为 `RoutedDefinitionProvider`（经 router 带超时/回退，转换 `RoutedLocation` 为 `LocationLink`；`install_psi_definition` 复用同一 router 纯 PSI 路径）；`EditorSession` 文档高亮/重命名全部走 router，`RenamePromptView.source` 暴露来源，提示版本随文档版本传递；后台语法解析把 PSI 语法诊断即时写入标签 `psi_diagnostics`，`apply_diagnostics` 维护 `lsp_diagnostics` 并合并刷新编辑器 `DiagnosticSet`（LSP 清空后 PSI 错误仍在），暴露 `diagnostics_for_path`/`all_diagnostics`/`jump_to_text_range`；`LanguageRuntime` 在服务器停止/失败时清空对应 LSP 诊断并保留 PSI 诊断，事件继续走合并入口；新增产品 `src/dock/problems.rs` 真面板（注册 `panels::factory_for("problems")`）显示合并诊断来源/消息并点击跳转，`platform` 工具窗提示同步更新。
- **测试与验证**：产品新增 4 条 router 契约测试（能力矩阵、定义 LSP 优先/空结果/超时回退与版本戳、引用/重命名/预备/文档高亮 LSP 优先与 PSI 回退、诊断合并 LSP 优先/范围或消息去重/来源保留）、1 条 Problems 面板集成（PSI 语法诊断 + LSP 同范围覆盖/清空恢复/点击跳转）、1 条 `EditorSession` 诊断合并/清空集成、1 条 `LanguageRuntime` 诊断事件合并与服务器停止保留 PSI 集成；既有 providers 定义回退测试改为 router 路径并验证 LSP 优先/错误/空结果/纯 PSI；既有文档高亮/重命名/语言运行时回归保持。门禁全绿：根包 433 passed、平台 383 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **819 passed**（5 ignored）；真实外部 rust-analyzer/clangd 进程验证仍按环境可用性执行（无头门禁以 fake LSP + 真实 Tree-sitter PSI provider 覆盖），下一棒 PSI-4（文件视图与多语言注入）。

### PSI-4：文件视图与多语言注入（已完成）

**目标**：支持一个文档按区域属于多个语言/视图（如 Markdown 代码块、嵌入 SQL/JS/模板），并让消费者正确聚合。

**改动面**：

- `PsiFileViewProvider`/`PsiFileView`：
  - 主 `PsiFile` + 注入片段（language id、host offset 映射、内部 range 映射）；
  - `PsiInjectionProvider` 能力：宿主语言插件/独立 provider 根据 PSI 节点返回注入区域（如 Markdown fenced code block、模板内脚本）；
  - UTF-8 字节、UTF-16 行列、编辑器位置映射统一复用 `language::byte_offset_to_line_column` 等工具，提供 region offset 转换。
- 消费者聚合：
  - 大纲/结构视图、语义高亮、折叠、索引符号按注入区域聚合，并标记来源语言；
  - `PsiService` 缓存按片段版本/语言 provider 失效；
  - 编辑文档时映射编辑操作到注入区域（只读注入先支持展示/导航，写回需显式支持）。
- 真实消费者：
  - 产品 Markdown/Markdown 代码块或 Rust 宏/字符串注入的至少一个示例（先以产品侧 Tree-sitter injection query/简单 fenced block 规则实现），让 Structure/高亮/符号搜索在混合文档中生效；
  - 平台 fake provider 多语言注入契约测试：区域映射、offset 换算、缓存失效、清理。

**验收**：混合语言文档的 schema 解析/局部高亮/大纲可用；无注入文档行为不变；全量门禁全绿。

**实施记录（2026-12-19，提交 `a30ae38`）**：

- **平台文件视图（`crates/keyide-platform/src/language/psi/view.rs`）**：新增 `PsiInjectionRegion`（provider 输出：language_id/host_range/container_range/kind）、`PsiInjectedFile`（具体注入片段：宿主范围、`host_start_line`、独立 `PsiFile`/`SyntaxSnapshot`/`provider_revision`，`local_to_host_offset`/`host_to_local_offset`/`local_to_host_range`/`host_to_local_range`/`text`/容器与内容命中判定）、`PsiFileView`（宿主文件 + 注入集合、`injection_at_host_offset`/`injection_content_at_host_offset`、注入索引换算、`aggregate_syntax` 将注入高亮字节范围/折叠行/大纲符号映射到宿主坐标并在大纲 detail 标记 `[language]`、`injected_diagnostics_in_host` 映射注入诊断）、`PsiFileViewProvider::build_view`（校验语言非空/字节范围/字符边界/非重叠/空内容，限制 `MAX_PSI_INJECTIONS=64`，按注册 provider 深度 1 解析注入片段、规范化坐标并记录 revision；非法/不支持语言/解析失败跳过、取消传播）与 `view_is_current`。
- **Provider/服务接线**：新增窄能力 trait `PsiInjectionProvider` 组合进 `PsiLanguageProvider`（默认空区域）；`PsiProviderRegistry::register_owned_batch` 与 `PsiSink` 批次跨贡献语言去重，支持同一 owner（语言包 `core`）同时注册多个互补语言 provider。`PsiDocument` 增加 `view: Arc<PsiFileView>`，`PsiService` 在解析时构建视图并把聚合 `SyntaxSnapshot` 写回 `document.syntax`，新增 `file_view`；缓存校验同时检查宿主与每个注入片段的 provider revision（变化/撤回使缓存不可见），`parse`/`parse_uncached` 均构建视图；`PsiStub` 增加 `source_language` 字段，`PsiStubTree::from_file_view` 将宿主与注入声明 stub 合并并映射宿主字节范围/`[language]` detail（根 language_id 保持宿主以匹配 provider revision 校验），`build_stub_tree`/`refresh_stubs_from_text` 消费视图 stub。
- **产品 Markdown 注入示例（`src/language/markdown_psi.rs`）**：新增 `MarkdownPsiProvider`（语言 `markdown`，经语言包 `core` 批次与 Tree-sitter provider 一并注册），简单 CommonMark 围栏规则识别 ` ``` ` / `~~~` 代码块与语言别名（`rs`/`rust`、`c`/`h`、`cpp`/`c++`/`cc`/`cxx`/`hpp` 等），支持未闭合围栏；产出 Markdown 标题大纲与围栏折叠，`PsiInjectionProvider` 返回 `markdown.fenced_code` 注入区域；语言包 Markdown 描述符补 `syntax="markdown"`。产品 `router::psi_view_diagnostics` 将注入诊断映射到宿主坐标后并入 `keyide.psi` 诊断；`EditorSession` 后台解析消费视图诊断；`Structure` 面板显示大纲 detail（如 `[rust]`）并点击映射回宿主代码块位置；`IndexService` 符号搜索经视图 stub 命中 Markdown 代码块中的 Rust 符号并带 `[rust]` 来源详情。
- **边界与取舍**：注入片段按只读展示/导航/映射处理（不自动写回宿主，写回留待显式编辑 API）；不同语言 provider 对同一宿主同 owner 批量注册必须语言不重叠；无注入文件视图与既有 PSI/高亮/折叠/索引行为等价（`aggregate_syntax` 在无注入时直接返回宿主快照）。
- **测试与验证**：平台新增 2 条 PSI-4 契约测试（`psi_file_view_maps_offsets_aggregates_syntax_diagnostics_and_stubs`：非法注入过滤、局部↔宿主偏移/范围、容器/内容命中、高亮/折叠/大纲 detail 聚合、注入诊断映射、`source_language` stub；`psi_file_view_cache_invalidates_on_injected_provider_revision_withdraw_and_remove`：注入 provider revision 变化/撤回重建、宿主 revision 失效、`remove_file` 清理）；产品新增 Markdown 扫描单测、`language_pack` Markdown 集成（围栏注入、未知语言跳过、聚合高亮/折叠/大纲/诊断、stub/IndexService 工作区符号搜索与 `[rust]` 标记）与 `Structure` 面板 Markdown 注入大纲点击跳转测试；既有 Rust/C/C++/LSP/诊断/路由测试保持通过。门禁全绿：根包 436 passed、平台 385 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **824 passed**（5 ignored）；下一棒 PSI-5（PSI 编辑、重构与检查框架，按需推进）。

### PSI-5：PSI 编辑、重构与检查框架（按需推进）

**目标**：提供 IntelliJ 式“本地检查/快速修复/重构”的通用机制，具体规则由语言插件贡献。

**改动面**：

- `PsiEdit`/文档变更应用：
  - 语言插件输出基于 PSI range 的 `PsiTextEdit`/`PsiFileEdit`；平台校验范围/重叠/版本，通过 `DocumentService` 原子应用；撤销/重做仍由编辑器/Document 层负责；
  - 重命名动作复用 PSI-2 引用解析 + PSI-4 编辑构建，LSP 可用优先 LSP。
- 检查框架：
  - `PsiInspection`/`PsiAnnotator` 扩展点（声明式 id、严重级别、范围/修复建议）；
  - 后台执行（有预算/取消/缓存），结果汇总到现有诊断/问题面板/编辑器诊断；
  - 快速修复（`PsiQuickFix`）产生 `PsiFileEdit`；与 LSP code actions 同源展示时带来源字段并去重。
- 真实消费者：先以 fake PSI provider 契约测试 + 1-2 个 Rust/C/C++ 简单本地检查/修复（如未使用符号/缺失导入或简单替换示例，视语言 provider 能力评估）驱动编辑器诊断/修复 UI；不追求完整静态分析。

**验收**：检查可取消、不会阻塞编辑；快速修复正确映射到 Document 版本；无 LSP 时可用；LSP 存在时行为与来源标记清晰；全量门禁全绿。

## 5. 测试、门禁与治理

### 5.1 每个切片的完成定义

- 有真实消费者（产品面板/编辑器/索引/设置页/运行时宿主/第二产品）。
- 有平台契约测试（中性 fake/夹具实现覆盖正常、错误、取消、回滚、卸载）与至少一条产品集成路径。
- 更新 `PLAN.md`、本计划文档施工记录与 `CONVENTIONS.md` 的新增边界说明。
- 代码与文档分开提交；不提交 `.scratch/`/临时脚本。
- 全量门禁全绿：
  - `cargo fmt --all -- --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo check`
  - `cargo test`
- 记录各切片后的测试计数（当前基线：根包 436 passed、平台 385 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **824 passed**（5 ignored））。

### 5.2 架构边界检查

- 依赖方向：平台不得依赖根产品；平台公共契约不得出现 `gpui_kit` 类型；`keyide-ui` 不依赖根产品；产品静态插件互不引用内部；`vfs`/`file_types`/`language`/`index` 单向依赖。
- 生态中立：平台生产代码（非测试夹具）不出现 CMake/Git/具体语言 grammar/默认调试器/CLion 资产或主题依赖。
- 插件所有权：新增注册表/贡献 API 必须要求 owner 或接入 `PluginScope`/贡献记录；测试覆盖撤回/卸载后无残留（通过注册表查询、缓存/任务/子进程状态验证）。
- 架构检查自测：至少一条故意注入违规的 fixture/文本应使检查失败，证明规则有效。

### 5.3 兼容与回退

- 运行时 manifest v1 保留兼容；v2 通过显式 schema/api 版本识别，不能迫使已有插件立即重写。
- 现有 `SyntaxSnapshot`/高亮/折叠/Structure 面板与 LSP/DAP 行为保持；PSI 增量接入，任何失败回退到旧语法快照/LSP 路径并可见诊断。
- 默认 CLion 主题、图标资产（仅从本机 CLion/IntelliJ 只读提取）、面板布局、快捷键与 `minimal` 产品核心能力不回退。
- 外部插件权限/进程隔离边界在文档和 UI 中如实表述，不把进程隔离冒充安全沙箱。

## 6. 风险与待决事项

| 风险/决策 | 说明 | 应对 |
| --- | --- | --- |
| 执行器抽象改动面大 | Task/Process/LSP/DAP/ExtensionHost 都依赖 GPUI executor；异步语义易漂移 | PLG-0 先建立中性接口与 GPUI 适配测试夹具，逐测试迁移；保留取消/前台回调/测试调度语义 |
| 动态插件卸载泄漏 | 全局注册表、缓存、闭包、语法/PSI provider 可能残留 | 所有贡献记 owner + PluginScope 清理；将 SyntaxEngine 从进程静态表改为应用级可撤回注册表；加入卸载后检查测试 |
| PSI 范围膨胀/性能问题 | 全量 PSI/类型系统可能变成第二个编译器；内存/解析延迟影响编辑 | 机制与语义分层；PSI 快照不可变 arena + 版本化/取消/有界缓存；先 PSI-1/2，PSI-3/4 按需；语言插件决定语义深度 |
| LSP 与 PSI 冲突 | 双来源可能结果不一致/重复诊断 | 统一能力路由表，按能力/服务器状态选择优先来源并带 source 标记；LSP 不可用/超时才回退 PSI |
| 运行时权限不构成 OS 安全边界 | 宿主进程仍有用户权限 | 文档如实说明；特权操作宿主代理 + 进程最小环境；安全沙箱（OS sandbox/Wasm）单独后续评估 |
| 静态插件物理拆分成本 | 全拆独立 crate 会增加编译/维护成本 | 先以模块边界 + 架构测试收口；当 `minimal` 构建裁剪/独立发布有明确收益时再物理拆 crate/feature |
| manifest v1/v2 兼容 | 旧扩展测试/清单格式已存在 | v2 增量字段、默认 v1 行为；写兼容集成测试；版本不支持时给出明确诊断 |
| PSI provider 仅静态受信插件 | 外部插件无法直接注册 Rust PSI parser | 本阶段明确边界：外部语言插件继续经 LSP 提供语义；未来若需 Wasm 本地语言插件再设计 WIT/能力接口 |

## 7. 实施顺序与下一步

1. 从 **PLG-0** 开工：先落中性契约/执行器抽象、依赖边界检查与 `Application` 装配拆分；稳定后再进入 PLG-1。
2. **PLG-1** 完成后，`SyntaxEngine` owner/注册表服务化是后续 PSI-1 的必要前置，避免重复造一套静态全局表。
3. **PLG-2 与 PLG-3** 可并行；PLG-3 完成后原“语言中立化切片 C”收口，PLG-2 完成运行时插件模型升级。
4. **PSI-1/PSI-2** 在 PLG-1 后启动；先交付 Rust/C/C++ 真实消费者（Structure/索引/定义/引用/重命名回退），再评估 PSI-3/PSI-4。
5. 每个切片单独出施工记录、更新 `PLAN.md`/本文件/`CONVENTIONS.md`，代码与文档分开提交。
