# keyide 平台基础设施缺口调查报告

日期：2026-12-18
状态：调查报告（未改代码；用于确定下一阶段基础设施优先级）
范围：优先关注平台性基础设施——内核边界、扩展点/插件、持久化、数据模型、索引/搜索、任务/进程、运行/调试/测试框架、VCS/UI 基础设施；不展开具体功能实现（C/C++ 语义、Git 操作细节、设置页逐页实现等）。

## 0. 结论摘要

- **P1–P8 已经把平台骨架立起来**：`crates/keyide-platform` 已有 Application/Project、Service/Disposer、MessageBus、ExtensionPoint/Plugin、SettingsStore、TaskService/Readiness、VFS、Document、ProjectModel、ExternalSystem、Language/LSP/Tree-sitter、Execution/TestRunner/Debugger、VCS/Diff 等模块；产品侧已有真实文件树、编辑/保存、CMake 导入、语言服务、Run/Debug/Test、VCS、设置窗口与第二产品 `minimal` 验证。
- **但基础设施目前仍是“薄骨架 + 产品侧大运行时”**：
  - `crates/keyide-platform/src/`：56 个文件、**11,799 行**；`src/`：119 个文件、**32,339 行**。动作、主题、停靠/工具窗、设置 UI、通知、编辑器接线、语言运行时、Run/Debug/VCS/Test 运行态主要还在产品二进制里。
  - 生产代码只有 **7 个扩展点**：`keyide.language`、`keyide.externalSystem`、`keyide.vcs`、`keyide.testRunner`、`keyide.action`、`keyide.toolWindow`、`keyide.settingsPage`，且**全部是 Application area**；`ExtensionArea::Project` 只在测试里出现，`Project` 没有自己的 `ExtensionRegistry`。
  - 插件内核只支持编译期 `&dyn Plugin`：没有持久化启用/禁用、版本/可选依赖、贡献撤回、工程级服务注册；`ActionContribution` 仍把 `&mut Window, &mut gpui_kit::App` 暴露在插件回调里，和 D-P1「公开插件 API 不出现 App/Window/GPUI Entity」的约定冲突。
  - **没有索引/搜索/缓存层**：没有 file index、text search、symbol index、Search Everywhere contributor；命令面板目前只搜静态动作表。
  - `SettingsStore` 是“一键一 JSON”的裸存储；没有 schema/version/migration/defaults/scope 合并/变更通知，工程设置目录按显示名清洗后生成，没有稳定 ProjectId/工程注册表。
  - 平台的数据模型（VFS/Document/ProjectModel/LanguageService/Run/Debug/VCS）大多只覆盖单工程最小闭环，缺少 watcher、文件操作、编码/换行、文档监听/版本/撤销协调、目录级索引、可插拔配置类型/执行器、断点服务等。

- **建议优先级**：先把 P0 的 5 类“契约 + 数据主干 + 横切服务”补齐，再扩 P1 的功能框架；不要先补更多 CLion 视觉占位页或某个语言/工具细节。

| 优先级 | 基础设施 | 现在不补的后果 |
| --- | --- | --- |
| **P0-1** | 平台/产品边界与插件扩展契约收口（工程级 EP/服务、插件状态、去 GPUI 的插件 API） | 每加一个面板/动作/设置都要改产品核心，第二产品和第三方插件无法独立演进 |
| **P0-2** | 配置/状态 v2（typed schema、迁移、scope、监听、ProjectId、凭据） | 设置键越堆越多、无法迁移/导入导出/联动重绘，多工程会撞目录 |
| **P0-3** | VFS/FileType/Document/Editor 桥（watcher、文件操作、编码、文档监听/版本/撤销、全局未保存保护） | 真实编辑、外部变更、索引、语言服务都只能继续写产品特例 |
| **P0-4** | 索引/搜索/缓存 + Search Everywhere contributor | 无文件名/文本/符号搜索，编辑器、AI 上下文、导航都缺公共数据源 |
| **P0-5** | 任务作用域/进度/通知/统一进程/结构化日志（含工程关闭自动取消） | 后台任务、进程、错误处理继续散落各面板，插件无法安全做慢活 |
| **P1** | Run/Debug/Test、ExternalSystem/工程模型同步、Language/LSP 补全、VCS/Diff、UI 框架（action/keymap/status/dialog/settings/theme/i18n） | 现有能力停在单一示例，无法让插件定义配置类型/调试适配器/构建系统/语言能力 |
| **P2** | 多工程/多窗口会话、进程外 Extension Host、权限/遥测/更新 | 产品规模化与第三方插件生态受限 |

## 1. 基线：现在已有什么

### 1.1 平台内核与模型（已落地）

| 模块 | 已有能力 | 代表性缺口 |
| --- | --- | --- |
| `application` / `disposer` / `services` | Application/Project 作用域、`Disposer` 级联释放、按 `TypeId` 的 ServiceContainer、`open_folder` 规范化 | 无 ProjectId/工程注册表；Project 服务不自动回退查 Application；Service 注册不自动绑定释放；服务无 owner/替换/失效通知 |
| `extensions` / `plugin` | 声明/贡献类型化 ExtensionPoint，按 `(order, seq)` 排序；依赖拓扑装载、重复/缺失/禁用/循环失败清单；插件可声明 EP、注册应用服务和失败信息 | 只有 Application 活跃；Project area 存在但无工程实例；无 `unregister`/动态禁用；无版本约束/可选依赖；无持久化启用状态；无工程级服务入口 |
| `bus` | 同步 `Topic<T>` 发布订阅，Subscription Drop 退订；VFS/ProjectModel 已使用 | 单线程 `Rc`；无事件元数据/弱订阅/重入/跨线程/层级传播；无统一事件日志 |
| `settings` / `paths` | 每 key 原子写 JSON（临时文件 + rename）、key 校验、错误分类；配置根解析 | 无 schema/版本/迁移/默认值/作用域合并/观察者；无导出导入/凭据/路径宏；解析错误只返回不降级恢复 |
| `tasks` / `readiness` | GPUI 执行器封装、TaskId/状态/取消令牌/generation/ProgressSnapshot、completion 回调；Readiness 按 kind 计数 | 任务不随 Project dispose 自动取消；无任务组/队列/并发限制；无进度订阅/节流 UI；Readiness 无等待/订阅/动作禁用契约 |
| `vfs` / `document` | 本地目录读取、UTF-8 文本读写、分类错误、`VfsEvent::{DirectoryRefreshed,FileWritten}`；Document 脏标记/保存/重载 | 无文件身份/缓存/watcher/指针；无 create/delete/rename/move；`FileType` 是硬编码枚举；无编码/BOM/二进制判定/元数据；Document 无监听/版本/撤销/冲突 |
| `project_model` / `external_system` | Module/ContentRoot/SourceRoot/OrderEntry/Library/Sdk 数据模型，ProjectFileIndex 路径定位；ExternalSystem EP、ImportRequest/Result/CancelToken、CMake 实现 | 无 WorkspaceModel 持久化/多模块编辑/增量模型 API；无 SDK/工具链注册表；导入同步生命周期、状态/进度/重试/脏检查在产品侧拼装 |
| `language` / `lsp` | LanguageDescriptor/Registry（8 个内置）、Tree-sitter 解析/高亮/折叠/大纲、LSP stdio 客户端与 LspLanguageService（诊断/补全/hover/定义/引用/文档符号/格式化/code action）、Readiness 接入 | `LanguageCapabilities` 有 workspace_symbols/rename 字段但 trait 无对应方法；无 rename、signatureHelp、inlayHint、semanticTokens、pull diagnostics、workspace folders/config、多服务器、增量同步；server 配置只能 env 覆盖 |
| `execution` / `test_runner` / `debugger` / `vcs` / `diff` | `RunConfiguration` 列表、ConsoleBuffer、spawn_process（专属线程读 stdout/stderr/wait）；TestRunner EP + 事件/汇总；DapClient 核心请求/事件；VcsProvider EP（status/diff）；UnifiedDiff/merge conflict 解析 | 无 ConfigurationType/Factory/Executor/ProgramRunner/BeforeRun；进程管理分散；DAP 无 evaluate/异常/反向请求（目前回复失败）；VCS 只有 status+diff；Diff 只是解析器无模型/合并引擎 |

### 1.2 产品侧已有的运行时与界面

- 工作区：`Workspace`、`WorkspaceSession` 九个 Entity（editor/tree/language/import/run/debug/vcs/tests/terminal）、真实文件树、多标签编辑/保存、CMake 导入与 `compile_commands`、clangd/rust-analyzer 接入、Run 控制台、DAP GDB 调试、Git 状态/差异、测试命令运行、终端行模式。
- 表现层：CLion 风格标题栏/竖条/停靠区/面板头、主题 JSON 令牌、动作注册表/菜单/命令面板、设置窗口（独立模态窗）与 `SETTINGS_PAGE_EP`。
- 测试：当前全量 **平台 151 + 根包 286 = 437 passed**，`fmt`/`clippy -D warnings`/`check` 全绿。

## 2. 缺口清单（按优先级）

### P0-1 平台/产品边界与插件扩展契约收口

**现状证据**

- 平台 crate 只承载无头内核/模型；`chrome/`、`theme/`、`dock/`、`action/`、`settings/`、`language/runtime`、`run/debug/vcs/test/terminal runtime` 等约 3.2 万行都在产品二进制。
- `ActionContribution` 的 handler 是 `Rc<dyn Fn(&mut Window, &mut App)>`，插件动作直接依赖 GPUI 类型；生产 EP 只有 7 个且全部 Application 级。
- `PluginHost` 只能 `register_service` 到 Application；`Project` 没有 `ExtensionRegistry`；`ExtensionRegistry` 内部把 Project area 存在 Application 持有的全局表里，天然不能做“每工程不同贡献”。
- 插件装载结果（loaded/disabled/failures）只在启动时打印，未持久化用户启用/禁用状态，也未暴露给插件管理 UI；插件贡献无卸载/失效机制。

**要补的基础设施**

1. **ProjectId/ProjectRegistry/生命周期主题**：稳定工程身份（与显示名解耦）、工程打开/关闭/切换/重载事件、活动窗口↔工程关联；为 P2 多工程/多窗口留接口。
2. **作用域化 Service/EP**：Project 拥有自己的 ExtensionRegistry 与 ServiceContainer；支持 parent fallback 查 Application；服务工厂/owner/Disposer 自动回收；Service 替换/移除失效通知。
3. **插件宿主完整化**：项目级服务注册与工程扩展点贡献；持久化启用/禁用（接入 Settings/状态 v2）；可选依赖/版本约束；失败清单可查询并展示；贡献归属/撤销；把 `PluginId` 从 `&'static str` 过渡到运行时字符串兼容形态（为进程外插件留口）。
4. **去 GPUI 的插件契约**：动作贡献改为平台层命令描述 + 宿主回调（例如 `Command`/`ActionContext` + UI 宿主适配器），不让插件 API 直接持有 `Window`/`App`；UI 组件放平台 UI 层（未来 `keyide-ui` 或产品壳适配器）。保留现有外观与动作系统行为不变。
5. **假产品/假插件验收**：一个第二个最小产品不改核心即可装配文件树/编辑/命令面板/设置页；假插件能贡献工程级 EP、工程服务、动作、设置页、后台任务、VCS/语言/Run 类型。

**验收信号**：插件贡献不进入产品核心代码；`cargo test` 中 fake plugin/fake product 用例覆盖 project-scoped EP/services 与禁用状态；`src/` 中不再出现平台通用契约对 CLion/GPUI 的隐式依赖。

### P0-2 配置/状态持久化 v2 与工程身份

**现状证据**

- `SettingsStore` 只有 `load_json/save_json/remove`；目前产品键散落在 `external.import.options`、`run.configurations`、`debug.adapter`、`debug.breakpoints`、`test.command`、`workspace.last-folder` 等，各自直接反序列化到具体结构。
- 工程设置目录是 `config/projects/<sanitized name>/settings`：同名工程/重命名/同一目录多窗口会冲突或丢状态；布局 `dock-layout.json` 是单独手写持久化。
- 无凭据存储，无设置变更事件，设置 UI 无法感知外部变化；无 schema 版本/迁移/默认值/导入导出。

**要补的基础设施**

1. **Typed Settings/State 服务**：键注册（owner、作用域 Application/Project/Workspace、默认值、serde schema、版本、校验器）；读取按层合并（default ← app/global ← project ← workspace/session），写入原子化并带迁移链。
2. **变更通知**：`SettingsChanged` 事件/订阅（含旧值/新值/作用域），UI 和运行时按需刷新；变更节流与批量事务（一次保存多个 key）。
3. **工程身份**：`ProjectId` + 规范化根路径 + 工程状态目录映射（路径 hash/ID 而非名字）；工程级会话/布局/最近文件/打开标签持久化；多工程隔离。
4. **导入导出/重置/备份**：按作用域导出/导入设置，缺失键迁移策略，损坏文件降级并反馈；凭据/密钥独立服务（系统安全存储适配接口，至少不把秘密混入普通 JSON）。
5. **设置页框架**：paged ` Configurable` 注册（当前只有 `SETTINGS_PAGE_EP` 产品级壳）；schema 驱动/可校验/可重置/搜索；支持依赖设置动态启用与保存前校验。

**验收信号**：所有现有设置键迁移到 schema 服务无行为回退；有缺键/坏 JSON/旧版本迁移测试；设置修改后 UI 与运行态自动刷新；两个同名工程状态互不覆盖。

### P0-3 VFS / FileType / Document / Editor 桥

**现状证据**

- `FileType` 是固定 enum（Rust/C/C++/Header/Text/Json/Markdown/Toml/Yaml/Xml/Shell/Unknown），由扩展名硬编码判断；`FileType::from_path` 不能由插件扩展。
- `VfsEntry` 只有 `path/name/kind/file_type`；`VfsService` 内置具体 `LocalFileSystem`，无文件系统抽象、无缓存/VirtualFile 身份、无 watcher；`VfsEvent` 只有 `DirectoryRefreshed` 和 `FileWritten`，无 create/delete/rename/move/外部变更。
- 目录展开在 UI 回调里同步读盘；外部修改没有 watcher，只能手动刷新/重开；`Document` 是 `text/saved_text` 两个 String，无事件、版本、编码、行尾、只读区、撤销协调；每个 EditorTab 各自持有 Document，跨标签/窗口共享无统一 DocumentService。
- `EditorSession` 在编辑回调里同步调用 `SyntaxEngine::parse` 并直接向 LSP change_document（全文）；P3 文档已记录大文件/后台解析留后续。关闭脏文件有确认，退出/切换文件夹无全局未保存保护。

**要补的基础设施**

1. **VFS 抽象升级**：`VirtualFileSystem` trait + Local/内存/测试实现；`VirtualFile` 身份/元数据（size/mtime/read-only/symlink）；文件操作 API（create/delete/rename/move/copy）；目录 watcher 或节流扫描服务；事件统一（`Created/Deleted/Changed/Renamed/Refreshed`）；`VirtualFilePointer`；变更批量刷新与失效通知。
2. **FileType/语言注册扩展点**：`FileTypeRegistry`（扩展名/文件名/模式匹配 + 优先级）；语言描述与 FileType 双向映射；插件可注册新文件类型/语言。
3. **DocumentService / FileDocumentManager**：按路径共享文档实例（多标签/窗口），文档变更监听、脏版本、保存/重载/外部冲突策略、编码/BOM/换行规范化、只读/二进制/大文件阈值、全局 unsaved guard；撤销/重做由 Document/Editor 哪一层拥有的明确契约。
4. **编辑会话后台化**：Tree-sitter 解析/语法更新可取消、后台/节流、结果按版本丢弃；LSP change 增量或节流全文；编辑事件与 Document 版本号统一；大文件/长行保护。
5. **测试夹具**：内存 VFS + 临时工程 + watcher 模拟 + Document/Editor 无头夹具。

**验收信号**：外部文件改动无需手动刷新即更新树/编辑器提示；重命名/新建/删除在树/文档/索引间一致；同一文件两标签共享脏状态和保存结果；坏 UTF-8/大文件有明确降级；退出/切换工程前脏文件统一保护。

### P0-4 索引 / 搜索 / 缓存与 Search Everywhere contributor

**现状证据**

- 平台没有索引或缓存模块；`ProjectFileIndex` 只按路径查模型归属，不做文件/符号/文本检索。
- 命令面板 `action::palette` 只做 `ActionSearch`（动作静态表打分）；没有文件快速打开、Find in Files、Go to Symbol/Class、Find Usages、Recent Files 检索。
- 语言层返回 document symbols 但未形成跨文件符号索引；Tree-sitter 大纲只在单个编辑器标签内使用。

**要补的基础设施**

1. **IndexService/CacheManager**：可扩展的索引接口（文件元数据/文件名/文本/符号）；后台构建、增量失效、取消/分片、持久化磁盘缓存（带 schema 版本）、重建/清理；以 VFS/ProjectModel/Settings/Readiness 事件触发失效，并暴露索引进度/就绪状态。
2. **查询与搜索范围 API**：`SearchScope`（工程/目录/模型/文件类型），文件搜索、文本搜索（大小写/正则/全词/包含排除），符号查找（先接 LSP workspace symbols 与 Tree-sitter 大纲，后接原生索引）。
3. **Search Everywhere contributor EP**：统一查询贡献接口（标题/图标/排序/匹配高亮/结果动作），先实现 Actions/Files/Text/Settings 四类贡献者；命令面板复用同一结果模型；支持异步查询、取消、空状态。
4. **基础数据源**：`ProjectModel` 模块/源根/目标进入文件索引标签；LSP capabilities 中的 workspace_symbols 真正接入；打开文件/最近文件记录成可查询服务。
5. **性能与测试**：10k–100k 文件规模的内存/磁盘基准，取消与过期查询丢弃测试，watcher/模型变更后索引一致性测试。

**验收信号**：能在大型临时工程中按文件名/全文/符号搜索并跳转；索引构建不阻塞 UI，可取消/重建；Search Everywhere 可由插件贡献新类别而不改核心。

### P0-5 任务 / 进程 / 进度 / 通知 / 日志横切服务

**现状证据**

- `TaskService` 在 Application 上；Project dispose 不自动取消该工程任务；`ProgressSnapshot` 只保存最新值，没有事件订阅/UI 消费（PLAN §4 已知缺口）；`ReadinessTracker` 只有计数，不提供“等待某 kind 完成/变化通知”，也没有动作禁用契约。
- 进程启动路径至少分布在 `execution::spawn_process`、LSP server、DAP server、terminal runtime、test runner 等；`spawn_process` 的 wait 使用专属线程里的 `std::thread::sleep(10ms)` 轮询；缺统一超时/杀进程树/输出编码/进程事件模型。
- UI 通知直接调用 `gpui_kit::Notification`（`window.push_notification` 散落 workspace/editor/language 等）；没有统一 NotificationService（分组、严重级别、动作按钮、历史/静默/去重、测试替换）。日志只有 `debug_log!`/`eprintln!`，没有结构化日志、错误上报、任务/进程诊断面板。

**要补的基础设施**

1. **工程作用域任务**：任务携带 owner/project 作用域，Project dispose 自动取消并回收；TaskGroup（子任务/取消父任务取消全部）、优先级/并发上限、保留/清理策略。
2. **进度/状态呈现**：ProgressReporter 事件/节流订阅（阶段、确定/不确定、消息、可取消）；状态栏任务区/后台任务列表 UI；错误进入统一通知/日志；Readiness 支持等待/订阅/按 kind 禁用动作或功能。
3. **统一 ProcessService**：统一启动/停止/强杀/超时/环境/工作目录/stdio/编码/事件流；覆盖 LSP、DAP、Run、Test、Terminal、CMake 外部进程；暴露 PID/退出码/信号/退出原因；避免各模块复制专用线程轮询。
4. **通知/日志/诊断**：`NotificationService`（group/severity/actions/dedupe/history/静音）、`Logger/Tracing` 分层（结构化字段、target、文件滚动、无头捕获）、全局错误边界/崩溃恢复的最小设施；`KEYIDE_DEBUG` 融入统一日志而非独立 `debug_log` 特例。

**验收信号**：关闭工程后该工程所有后台任务/语言服务器/进程自动清理且测试可断言；长任务有可见进度/取消入口；同一套 ProcessService 被至少 3 个调用方复用；通知/日志可按测试替换且不影响 UI。

### P1-1 运行/调试/测试框架

**现状证据**：`RunConfiguration` 是单一具体结构（program/args/cwd/env），没有配置类型/工厂/执行器/运行器抽象；`RunRuntime` 产品侧持有单一 active 配置；DAP client 只有 initialize/launch/setBreakpoints/恢复/单步/线程/栈/作用域/变量，反向请求直接回 error；断点/会话状态在 `src/debug`；TestRunner 接口同步阻塞、结果流和报告在产品层；测试取消入口近乎占位。

**要补**：`ConfigurationType`/`ConfigurationFactory`/`RunManager`（每工程配置持久化、模板、选中态）/`Executor`（Run/Debug/Coverage/Test）/`ProgramRunner`/`BeforeRunTask`/环境变量宏与路径宏；运行配置/执行器快捷键与 UI；断点模型服务（行/条件/日志/异常断点、持久化、命中管理）；DAP 补全（evaluate/变量修改/异常/线程与反向请求如 runInTerminal/readMemory 协商）；测试发现/执行/取消/树形报告抽象与 runner EP 能力声明。把产品侧 GDB/Python unittest 特例降为插件实现。

### P1-2 工程模型 / External System 同步 / SDK 工具链

**现状证据**：ProjectModelSnapshot 为内存值，无持久化/增量编辑/多模块 API；ExternalSystem 只有一个 trait + detect/import 调用，导入流程（任务、进度、取消、状态、失败、重试、compile_commands 路径）由产品 `project_import.rs` 直接编排；SDK/工具链是松散字段；无构建目标/构建动作模型。

**要补**：WorkspaceModel 持久化与模型变更事件；Module/ContentRoot/SourceRoot/Library/SDK 完整可编辑 API；SDK/Toolchain 注册表与探测（CLion 的编译器/调试器配置属于插件）；ExternalSystem 同步服务（同步状态机、任务组、进度/取消、缓存/脏检查、生成文件/排除目录、错误诊断、重导入触发）；构建目标列表/构建动作/运行配置关联；ProjectModel 与 VFS/Index/Project View 事件一致。

### P1-3 Language / LSP 能力补齐

**现状证据**：`LanguageService` trait 只覆盖 8 个请求；`LanguageCapabilities` 宣告 `workspace_symbols`/`rename` 但没有 trait 方法；无签名帮助、inlay hint、语义高亮、文档高亮、pull diagnostics；无 workspace folder/config 同步；单语言单服务器；server 配置无设置 UI；失败后只首次通知；LSP 日志仅 eprintln。

**要补**：`LanguageService` 扩展 trait/方法（rename/prepareRename、workspace symbols、signatureHelp、inlayHint、semanticTokens、documentHighlight、completion resolve、pull diagnostics/refresh、workspace/configuration）；多服务器路由/语言注入/多根；server 配置 schema（设置 UI/环境变量覆盖/参数/工作目录/初始化选项）；健康状态/重启/退避/日志与诊断 UI；文档增量同步或节流全文；LSP 诊断聚合与服务级事件；Tree-sitter 与 LSP 符号/折叠/高亮合并规则。

### P1-4 VCS / Diff / History

**现状证据**：`VcsProvider` 只有 `can_handle/status/diff`；产品 `VcsRuntime` 直接 `git status/diff`；没有变更列表模型/提交/暂存/历史/分支操作/ignore；Diff 只是 unified diff 解析器 + merge conflict 解析；无本地历史。

**要补**：VCS 根/映射与多 VCS 支持、`ChangeListManager`/文件状态缓存/刷新事件；提交、暂存/取消暂存、回滚、分支/历史/annotate 能力协商接口（provider capability，不要求所有 VCS 全支持）；Diff/Merge 服务与可插拔内容来源（工作区/提交/本地历史）；LocalHistory 服务；VCS 操作统一走 TaskService/ProcessService。

### P1-5 UI 平台框架补全

**现状证据**：动作系统有入口/呈现/树/菜单/命令面板，但只有 `enabled/visible`，无 checked/radio/上下文更新/右键菜单/工具栏/键位贡献 EP；`keymap.rs` 是静态 6 条绑定；`Place` 的 EditorPopup/ToolwindowPopup 未真正消费；`theme` 只有一份内置深色主题令牌，无主题切换/语法配色/图标主题；通知直接用 gpui-kit；设置窗口是产品化单实现；无 i18n，菜单/文案大量中文硬编码。

**要补**：Action 上下文条件/状态提供器（checkable/radio/update 规则）、工具栏/右键菜单/工具窗口菜单载体；keymap EP + 用户键位持久化/冲突检测/按键编辑 UI；通用 Dialog/Modal、Notification（分组/操作/历史）、StatusBarWidget、ToolWindow 扩展（浮窗/最大化/窗口化）；主题服务（token/编辑器配色/图标主题/明暗切换/主题包）；i18n bundle/message 机制；SettingsPage 框架与 schema 驱动表单。

### P1-6 测试基础设施与可观测性

**现状证据**：平台单测集中在模块内部，缺统一 `test-support` feature、临时工程/内存 VFS/fake language/fake process/fake VCS/fake runner/插件装载 harness；产品测试大量手写临时目录与 `#[gpui_kit::test]`；无性能基准/预算、无结构化 tracing/诊断包。

**要补**：`keyide-platform` 的 `test-support` 模块（TempProject、InMemoryVfs、FakeLanguageService、FakeProcess/ProcessService、FakeVcs、FakeTestRunner、EventRecorder、PluginHarness、Settings 临时配置）；插件贡献与扩展点契约测试套件；异步取消/过期结果确定性测试夹具；关键路径基准（启动/索引/搜索/任务）；结构化日志/诊断包（版本、插件/扩展列表、布局/设置摘要、最近错误）。

### P2 后续（不阻塞 P0/P1，但架构上先留口）

- **多工程/多窗口**：Application 工程注册表、每工程窗口/会话/布局/设置作用域、工程切换与恢复、共享文档/索引/语言服务器多根。
- **外部插件运行时**：进程外 Extension Host + JSON-RPC 贡献协议（语言 LSP/调试 DAP 已有基础）、运行时描述符/版本/依赖解析、安装/更新/卸载/权限沙箱。
- **安全/运维**：凭据与权限、更新器/插件仓库、遥测开关、崩溃上报、远程开发/WSL。

## 3. 建议的推进顺序

不要按“补完 D1–D13”平推，按依赖关系分三批：

**第一批（平台 P0 闭环，建议 4–5 个切片）**

1. **内核契约切片**：ProjectId/ProjectRegistry + 工程级 EP/Service 实例 + 插件启用状态持久化/失败清单 API + 插件动作/设置/工具窗贡献去 GPUI 化契约 + 假产品/假插件测试。
2. **配置 v2 切片**：schema/默认值/迁移/作用域/变更通知/ProjectId 存储/凭据接口；迁移现有 6 个产品键，设置 UI 接监听。
3. **数据主干切片**：FileTypeRegistry + VFS 升级（watcher/文件操作/元数据/内存 FS 抽象）+ DocumentService（共享文档/监听/版本/冲突/未保存保护）+ 编辑器后台语法更新接线。
4. **索引/搜索切片**：IndexService/CacheManager + 文件/文本索引 + Search Everywhere contributor EP（Actions/Files/Text/Settings）。
5. **横切服务切片**：TaskService 工程作用域取消/任务组/进度订阅 + NotificationService + 统一 ProcessService + 结构化日志/诊断包。

**第二批（功能框架补齐）**

6. Run/Debug/Test 框架（ConfigurationType/Executor/ProgramRunner/断点服务/DAP 补全）。
7. ExternalSystem 同步服务 + ProjectModel/WorkspaceModel 持久化 + SDK/Toolchain 注册表。
8. LanguageService/LSP 能力扩展与 server 配置/健康管理。
9. VCS 能力模型 + Diff/Merge + LocalHistory。

**第三批（规模化与生态）**

10. UI 平台层补全/物理拆分（`keyide-ui` 或等价分层、action 上下文/键位编辑/主题/i18n/通用 dialog/notification/status/toolwindow/settings 框架）。
11. 多工程/多窗口会话。
12. 进程外 Extension Host、插件管理、凭据/权限/遥测/更新。

## 4. 关键风险与治理建议

- **先冻结接口再扩功能**：P0 的 `Service`/`ExtensionPoint`/`Document`/`Index`/`Task`/`Process` 契约一旦被多个插件依赖，改造成本会指数上升；建议每类接口配 fake 实现和契约测试。
- **不要把 GPUI 类型带进平台插件 API**：UI 层走宿主适配器；平台 crate 继续以 `Send + Sync` 数据/服务/异步流为主，GPUI 只留在 UI 适配层。
- **避免继续把产品运行态塞进 `/src` 全局**：`WorkspaceSession`/`KernelState`/多组 Global 目前适合单窗口，但每加一个功能就多一个特例；新能力优先定义平台服务接口，产品只做接线/视图。
- **保留现有外观纪律**：P0/P1 是内部基础设施改造，不改 CLion 参考产品外观；每个切片继续用现有 437 项测试 + 外观截图/几何断言守护。
- **先小闭环验收，不为拆而拆**：每个基础设施切片必须有一个真实消费者（现有面板、编辑器、语言服务、设置窗口或 fake plugin），避免做成未被使用的 API。

## 5. 证据索引

- 平台 crate：`crates/keyide-platform/src/`（`application.rs`、`services.rs`、`disposer.rs`、`extensions.rs`、`plugin.rs`、`bus.rs`、`settings.rs`、`tasks/`、`readiness.rs`、`vfs.rs`、`document.rs`、`project_model/`、`external_system/`、`language/`、`execution/`、`test_runner/`、`debugger/`、`vcs.rs`、`diff.rs`）。
- 产品接线与运行态：`src/app.rs`、`src/kernel.rs`、`src/workspace_session.rs`、`src/workspace.rs`、`src/editor_session.rs`、`src/file_tree.rs`、`src/project_import.rs`、`src/run.rs`、`src/debug/`、`src/test_runtime/`、`src/terminal_runtime/`、`src/vcs.rs`、`src/language/`、`src/action/`、`src/settings/`、`src/dock/`、`src/chrome/`、`src/theme/`。
- 现有规划与取舍：`PLAN.md` §1（平台目标/P1–P8）、§4（已知缺口）；`docs/2026-12-17-intellij-platform-functional-survey.md`；`docs/2026-12-17-p1-platform-kernel-plan.md`、`p2-real-files-plan.md`、`p3-syntax-language-plan.md`、`p4-project-model-cmake-plan.md`、`p5-run-debug-vcs-product-plan.md`、`p6-productization-mvp-plan.md`、`p7-settings-system-plan.md`。
- 当前基线：HEAD `738f3ec`；`fmt`/`clippy --all-targets -- -D warnings`/`cargo check`/`cargo test` 全绿，平台 151 + 根包 286 = **437 passed**。
