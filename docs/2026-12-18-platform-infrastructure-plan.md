# keyide 平台基础设施计划（INF-P0 / INF-P1 / INF-P2）

日期：2026-12-18
状态：`INF-P0` 全部完成；`INF-P1.1` Run/Debug/Test 全部完成；`INF-P1.2a` WorkspaceModel 持久化/模型编辑/工具链注册表/事件恢复与 `INF-P1.2b` External System 同步服务已完成，下一步 `INF-P1.2c` 目标与构建动作/一致性收口
依据：`docs/2026-12-18-keyide-platform-infrastructure-gap-report.md`
范围：把 keyide 从「已跑通纵向切片的平台骨架」推进到「可长期承载多个产品/插件/语言/构建系统的基础设施」。P1–P8 的功能与外观冻结纪律继续有效。

## 0. 命名与总原则

- 现有 P1–P8 是产品化纵向切片，本计划使用 **INF-P0 / INF-P1 / INF-P2** 三个优先级阶段，避免与历史 P0–P8 重名；子切片编号 `INF-P0.1a` 等。
- 每个 INF 切片必须有一个真实消费者（现有面板/编辑器/语言服务/设置窗口/fake plugin），不做没有调用点的 API。
- 公共契约先窄后宽、先有 fake 实现和契约测试；不把 `Window`/`App`/GPUI `Entity` 带进平台公开插件 API。
- 公开插件 API 一旦被外部依赖需要稳定；内置插件/参考产品也走同一插件/扩展点入口。
- 既有门禁不降级：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿；外观不漂移；代码/文档分开提交。

## 1. 阶段总表

| 阶段 | 子切片 | 目标 | 验收核心 |
| --- | --- | --- | --- |
| **INF-P0** 必须先行 | P0.1 内核契约 | ProjectId/工程作用域、工程级扩展/服务、插件状态/诊断、去 GPUI 插件动作契约、假产品验收 | 假插件可贡献工程级 EP/服务/动作/设置页；第二产品不改核心装配；项目关闭释放服务/任务 |
| | P0.2 配置/状态 v2 | typed schema、版本迁移、默认值/多作用域合并、变更通知、凭据接口、设置页框架 | 现有设置键迁移无回退；坏 JSON/旧版本可迁移；同名工程不撞状态目录；设置修改可观察 |
| | P0.3 数据主干 | VFS 抽象/缓存/watcher/文件操作、FileTypeRegistry、DocumentService、未保存保护、后台语法解析 | 外部文件变更自动反映；重命名/删除一致；多标签共享文档；编码/大文件有降级；首帧不阻塞 |
| | P0.4 索引/搜索 | IndexService/CacheManager、文件/文本/符号索引、Search Everywhere contributor | 10k+ 文件可按文件/文本/符号搜索跳转；增量失效/可取消/重建；插件可贡献搜索类别 |
| | P0.5 横切服务 | 工程任务作用域/任务组/进度订阅、统一 ProcessService、NotificationService、结构化日志/诊断 | 工程关闭自动取消任务/进程；长任务有进度/取消 UI；LSP/DAP/Run/Test/Terminal 复用统一进程层 |
| **INF-P1** 功能框架 | P1.1 Run/Debug/Test | ConfigurationType/Factory、RunManager、Executor/ProgramRunner/BeforeRun、断点服务、DAP 补全、测试 runner 能力模型 | 插件可新增配置类型/执行器/调试适配器/测试框架；配置持久化与运行/调试/测试统一 UI |
| | P1.2 工程模型/External System | WorkspaceModel 持久化、SDK/Toolchain 注册表、同步状态机/任务/进度/重试、目标/构建动作 | 模型可保存/恢复；CMake 同步可取消/重试/报错；多模块/源根可编辑；模型事件驱动树/索引/语言 |
| | P1.3 Language/LSP | rename/workspace symbols/signature/inlay/semantic/pull diagnostics、多服务器/多根、服务器配置与健康管理 | 能力声明与 trait 对齐；服务器可配置/重启/退避/诊断；LSP 能力在编辑器/搜索落地 |
| | P1.4 VCS/Diff/History | VCS 能力模型、变更列表缓存、commit/stage/history/annotate、Diff/Merge 服务、LocalHistory | 插件可贡献 VCS 能力；Git 最小操作闭环；Diff/Merge 供多来源复用 |
| | P1.5 UI 平台层 | action 上下文/checkable/工具栏/右键菜单、keymap EP+用户键位、通用 dialog/notification/status/toolwindow、主题切换/i18n、通用设置页 | 插件不依赖 GPUI 类型即可贡献动作/菜单/设置/通知/状态栏/工具窗；外观默认不变 |
| | P1.6 测试/可观测性 | `test-support` 夹具、插件/工程/语言/进程 fake、基准、结构化 tracing/诊断包 | 平台 API 均有 fake/契约测试；关键路径有基准与预算；诊断包可附日志/状态 |
| **INF-P2** 规模化 | P2.1 多工程/多窗口 | Application 工程注册表、每工程窗口/会话/布局/设置、会话恢复、多根语言/共享文档 | 同时打开两个工程互不串状态；重启恢复窗口/工程/布局 |
| | P2.2 进程外插件运行时 | Extension Host JSON-RPC、运行时描述符/依赖/版本解析、启用/禁用/更新、权限沙箱 | 外部进程插件可贡献语言/调试/命令/设置且崩溃不拖垮主进程 |
| | P2.3 安全/运维 | 凭据加密/权限、插件仓库/更新器、遥测开关、崩溃上报 | 密钥不入普通 JSON；更新/遥测可关闭；崩溃有诊断与恢复 |

## 2. INF-P0 详细切片与顺序

第一批按以下顺序施工，前一片的契约是后一片的输入；每片完成后更新本文件状态与 `PLAN.md`。

### INF-P0.1 内核契约

**P0.1a 工程身份与作用域（已完成）**

- 平台：
  - 新增 `ProjectId`（Application 分配、`Project::id()`）与 `ProjectEvent { id, name, root }`；`PROJECT_OPENED` / `PROJECT_CLOSED` 主题挂在 Application 总线上，`open_project/open_folder` 发布 opened，`Project::dispose`（含 Application shutdown 级联）发布 closed。
  - Application 维护弱引用工程注册表：`projects()` / `project(id)` / `project_count()`；关闭后自动移除且不泄漏 Project。
  - `ServiceContainer` 支持父容器：Project 容器以 Application 容器为 parent，`get/contains/get_or_init` 命中父容器；同名类型子注册覆盖父注册；注册仍落在本容器。
  - `ExtensionRegistry::fork_project()`：按 Application 已声明的 Project-area 扩展点创建独立工程级注册表；`Project::extensions()` 暴露工程级贡献/查询；Application 已有 `ExtensionRegistry` 行为不变（兼容现有测试）。
  - Application 保存最近一次 `PluginLoadReport` 可通过 `plugin_report()` 查询；为后续插件管理/诊断留入口。
- 测试：ProjectId 唯一/稳定、打开关闭事件与注册表、级联 shutdown 清理、服务父容器回退/覆盖、工程扩展点声明与隔离、插件报告读取；现有 437 项全绿。
- 不做：插件持久化启用状态（P0.1b）、工程级插件装载（P0.1b）、ProjectId 目录迁移（P0.2）、动作去 GPUI（P0.1c）。

**P0.1b 插件宿主完整化（已完成）**

- `PluginHost` 支持工程作用域（project services / project EP contributions）；`Project::load_plugins` 与 Application 装载共享依赖排序/失败清单实现。
- 插件启用/禁用状态持久化（Settings key `plugins.disabled` + `Application::set_plugin_enabled/is_plugin_enabled/disabled_plugin_ids`），下次启动生效；`PluginLoadReport.disabled` 带 `DisabledReason::{Descriptor,User}`；版本最低约束、可选依赖、重复声明诊断补全；`ExtensionRegistry::remove_plugin` 按贡献者撤销。
- 验收：fake plugin 在工程装载时贡献工程级 EP/服务；禁用后不装载且依赖方失败；第二工程隔离。
- 完成记录：提交 `f33f624`，平台测试 167 + 根包 286 = 453 passed。

**P0.1c 插件动作/UI 契约与假产品（已完成）**

- 平台新增 `commands` 契约：`CommandContribution`（id/文本/图标/`CommandPlace`/availability/上下文执行）、`CommandContext`（application/project + 可选原生应用宿主句柄）、`COMMAND_EP`；不依赖 GPUI/Window。
- 产品 `action` 改为平台命令适配器：`Place` 复用 `CommandPlace`，`Entry` 支持 availability provider 与 checked，`ActionContext` 只在产品壳内包 `App`；假插件经平台命令契约贡献动作/受控状态/设置页/服务，minimal 产品验证共享命令面板可用。
- 完成记录：提交 `7b775ba`，平台测试 169 + 根包 286 = 455 passed；fmt/clippy/check/test 全绿。

### INF-P0.2 配置/状态持久化 v2

- **P0.2a 核心 API（已完成）**：`settings/service.rs` 提供 `SettingScope`（Application/Project/Workspace）与 `SettingKey<T>`（key/owner/scope/默认值/版本/serde/validator/migration）；`SettingsService` 支持分层读取（后层覆盖前层）、`set/set_in`、`reset/reset_in`、`$version+value` 信封与迁移链、`SettingsChanged` 订阅、`transaction` 批量提交（校验失败零落盘、写入失败回滚）、`export_scope/import_scope`（Merge/Replace + 导入前校验）与 `registered_settings` 诊断。完成记录：提交 `9c52e65`，平台测试 176 + 根包 286 = 462 passed。
- **P0.2b 产品迁移与设置页（已完成）**：`Application`/`Project` 提供分层 `SettingsService`（共享 schema/总线，子服务按 Application←Project 合并）；新增 `src/settings_schema.rs` 迁移 `external.import.options`、`run.configurations`、`debug.adapter`、`debug.breakpoints`、`test.command`、`workspace.last-folder`（以及 `plugins.disabled`），旧裸 JSON 按 v0 兼容读取、新写入 `$version` 信封并校验；`run/debug/test/import` 读写全部走 schema；设置窗口应用改走 `SettingsService::transaction` 并订阅变更事件，未脏草稿自动刷新；`SETTINGS_PAGE_EP` 升级为 `Configurable`（说明/搜索关键字/lazy/validate/reset）。完成记录：提交 `1cf12e5`，平台测试 178 + 根包 292 = 470 passed。
- **P0.2c 工程状态与凭据（已完成）**：根路径用确定性 FNV-1a `ProjectId`（置高位避免与占位工程 id 冲突）映射到 `config/projects/<ProjectId>`，同名不同路径工程互不覆盖、同路径重启保持同一 id/设置；`Project::state_dir()` 暴露状态目录，布局存档按工程落盘；新增会话 schema（`session.tabs`/`session.recent`/`session.selected`），编辑器打开/切换/关闭标签与文件树选中即时持久化，重启/切换工程时恢复打开标签、活动标签、最近文件与选中项（缺失文件跳过）；新增平台 `credentials` 模块（`CredentialStore`、`MemoryCredentialStore`、`SystemCredentialStore`：Windows Credential Manager FFI / macOS security / Linux secret-tool），`Application::credential_store()` 默认系统实现、可注入内存实现，秘密不写普通 settings。完成记录：提交 `b4b8e7e`，平台测试 181 + 根包 293 = 474 passed。
- 验收：旧键自动迁移且有兼容测试；坏 JSON/缺键/旧版本有明确降级；同名工程互不覆盖；设置修改后 UI/运行时收到事件。

### INF-P0.3 VFS / FileType / Document / Editor 桥

- **P0.3a VFS 升级（已完成）**：新增 `VirtualFileSystem` trait、`MemoryFileSystem`（共享内存树）与 `LocalFileSystem` 双实现；`FileMetadata`/`VirtualFile`（身份/名称/元数据）；`create_dir/create_file/delete/rename/move_path/copy` 文件操作与错误分类（`AlreadyExists`/`InvalidOperation`）；`VirtualFilePointer` 随重命名/移动更新、随删除失效；`VfsService` 支持 `with_file_system`/`set_file_system` 可替换后端；统一事件 `Created/Deleted/Changed/Renamed/Refreshed`；`VfsWatcher` 递归快照 diff + `poll/poll_force` 节流扫描并发布事件。完成记录：提交 `94400ce`，平台测试 186 + 根包 293 = 479 passed。
- **P0.3b FileTypeRegistry 与语言映射（已完成）**：新增 `FileTypeRegistry`/`FileTypeDescriptor`/`FileTypeId`（扩展名、文件名、`*`/`?` glob 模式、优先级、图标 id）与 `FILE_TYPE_EP`（插件贡献/覆盖）；`FileType` 增加 `Custom` 变体承载自定义 id，`FileType::from_id`/`id()`；`LanguageDescriptor` 增加 `file_type_ids` 与 `with_file_type_ids`，`LanguageRegistry` 提供 `descriptor_for_file_type_id`、`language_id_for_file_type`、`file_type_ids_for_language`、`descriptor_for_path_with_file_types` 双向映射；`Application` 注册 `FileTypeRegistry` 服务，`VfsService` 的 `read_dir/refresh_dir/stat/metadata` 经注册表分类，产品 `language::descriptor_for_path`、文件树/标签图标改走注册表。完成记录：提交 `800dc18`，平台测试 192 + 根包 294 = 486 passed。
- **P0.3c DocumentService（已完成）**：`DocumentHandle = Rc<RefCell<Document>>` 按路径共享；`DocumentService` 提供 `open/get/set_text/save/force_save(save_with_policy)/reload/close/documents/unsaved_paths/has_unsaved_changes` 与 `DocumentEvent`（Opened/Changed/Saved/Reloaded/Closed + version）；`TextEncoding`（Utf8/Utf8Bom）与 `LineEnding`（Lf/CrLf/Cr）检测与回写；磁盘戳冲突检测与 `SavePolicy::{FailOnConflict, Overwrite}`；`DocumentLimits.max_file_bytes`、二进制/只读拒绝；明确撤销/重做归编辑器层、Document 只持文本/脏标记/版本/格式；`Project::documents()` 共享服务注册，产品 `EditorSession` 复用工程 DocumentService（共享句柄/事件/未保存状态），`Workspace` 打开文件夹保护同时检查全局未保存文档。完成记录：提交 `9a52ba2`，平台测试 197 + 根包 295 = 492 passed。
- **P0.3d 编辑会话后台化（已完成）**：`DocumentService::event_stream()` 异步事件流；`EditorSession` 订阅统一 Document 事件，输入只写共享 Document，不再在 UI 线程同步解析/同步 LSP；Tree-sitter 解析走 `background_executor().spawn` 后台任务，新编辑替换任务即取消旧任务，结果按 Document version 丢弃陈旧项；`PlatformHighlighter` 改为动态读取共享快照不再同步解析；长文件 >1MiB/长行 >4096 字节跳过语法解析；LSP 新增 `TextDocumentSyncKind` 能力协商与 `textDocumentSync=2` 增量 `didChange`（UTF-16 diff，单次区间替换；Full 模式保留全文），编辑器侧 120ms 防抖节流。完成记录：提交 `a7585b2`，平台测试 199 + 根包 298 = 497 passed。
- 验收：外部改动自动更新树/编辑器提示；重命名/删除跨树/文档/索引一致；多标签共享脏状态；坏编码/大文件有降级；首帧不被解析阻塞。

### INF-P0.4 索引 / 搜索 / 缓存

- **P0.4a Index/Cache 核心（已完成）**：平台 `index` 模块提供 `IndexService`/`CacheManager`、`IndexSnapshot` 与 `FileIndex`/`TextIndex`/`SymbolIndex` trait；`IndexPathTypes` 将 FileType/Language 注册表拍平为可跨线程规则，后台经 `TaskService` + `ProgressReporter` 全量构建文件条目、词项位置（UTF-16 行列）与 Tree-sitter 符号，超限文件/长行/二进制自动降级；`IndexLimits` 的 `index.max-file-bytes` 以 Project 作用域 typed setting 注册并支持校验；VFS 文件级事件走增量失效，目录事件/ProjectModel/Settings（`index.*`）走全量失效；新任务替换即取消旧句柄，完成按 generation 校验丢弃陈旧结果；构建/同步期间持有 `ReadinessKind::Indexing`；`CacheManager` 使用带 `schema_version` 与根路径校验的 JSON 信封原子读写，版本不兼容/损坏自动清理重建，支持 rebuild/flush/cancel/reset/clear_cache/persist_cache；`Project::index()` 注册服务，产品 `IndexRuntime`（`WorkspaceSession`）在打开/切换工程时启动索引并监听 `IndexEventStream`，120ms 防抖后 `flush`。完成记录：提交 `d659926`，平台测试 206 + 根包 300 = 506 passed。
- **P0.4b 搜索与 contributor（已完成）**：平台 `search` 模块提供 `SearchScope::{Project,Directory,Files}`、`SearchService`（注册为工程服务，`Project::search()`）与带作用域/取消检查点的文件/文本/符号查询（`IndexSnapshot::search_*_scoped`）；统一结果模型 `SearchResult` / `SearchHighlight`（字符区间高亮计算）/ `SearchAction::{None,Command,OpenFile,OpenSettings}` / `SearchGroup` / `SearchResponse` + `SearchState::{Results,Empty,Cancelled}`；`SearchEverywhereContributor` trait 与 `SEARCH_EVERYWHERE_EP`（应用级扩展点，`contribute`/`contribute_with_order`），`SearchRequest` 携带 query/scope/limit/cancel/application/project 与可选原生句柄，`SearchHost` 由产品适配；`search_everywhere` 按扩展点顺序聚合、单类别上限 30、每类别前后检查取消并聚合空态/取消态。产品 `search_everywhere.rs` 提供 `ProductSearchHost` 与内置 Actions/Files/Symbols/Text/Settings 五类 contributor（插件可继续贡献新类别）；`action::palette` 复用命令面板宿主——占位工程保持原动作面板语义，文件夹工程接入统一 Search Everywhere，结果行显示标题/副标题/高亮/类别，确认键执行 Command、OpenFile（打开并跳转行/选区）与 OpenSettings；`settings` 新增设置树搜索与 `open_at(page, query)` 一次性定位；既有命令面板测试全绿并补文件夹工程集成与插件类别测试。完成记录：提交 `9407821`，平台测试 211 + 根包 303 = 514 passed。
- **P0.4c 符号与规模（已完成）**：平台语言层新增中性 `WorkspaceSymbol` 与 `LanguageService::workspace_symbols(query)`，LSP 适配器发送 `workspace/symbol` 并转换 Flat/Nested 响应（无范围的 Uri-only Nested 条目跳过）；`IndexSnapshot` 增加不落缓存的 LSP 覆盖层 `lsp_symbols`，与 Tree-sitter 语法大纲按 `(path,name,start)` 合并去重（`symbols_for` 同位置 LSP 覆盖语法，搜索合并去重）；`IndexService::apply_lsp_workspace_symbols` 过滤工程根外/排除路径并递增 revision 广播 `Updated`，`clear_lsp_symbols` 同步清理；文件内容变更失效该路径 LSP 覆盖层，全量重建保留仍存在文件的覆盖层。产品 `LanguageRuntime` 在服务器进入 Running 且能力声明 `workspace_symbols` 时异步拉取写入工程索引，按 `workspace_symbol_generation` 丢弃切换工程/重启后的迟到响应，能力缺失不发请求。新增 `VfsWatcher` + 工程模型排除一致性测试（外部增删改与模型变更后索引文件集合与磁盘/模型范围逐项一致），以及两个 `#[ignore]` 规模基准：10k 临时磁盘文件全量构建 + 文件/文本/符号查询（debug 实测构建约 5.2s、查询 7.9/6.7/2.7ms），100k 快照查询与取消检查点（debug 实测 file/text/symbol 约 78/45/27ms、预取消 0.03ms）。完成记录：提交 `1dbeae1`，平台测试 215 passed + 2 ignored、根包 304 passed = 519 passed。
- 验收：大型临时工程可按名/全文/符号搜索并跳转；索引不阻塞 UI、可取消/重建；插件可贡献新搜索类别。

### INF-P0.5 任务 / 进程 / 通知 / 日志

- **P0.5a 任务与就绪（已完成）**：`Project::tasks()`/`task_group()` 提供工程作用域任务组（`TaskGroup`），`Project dispose` 自动 `dispose` 任务组取消运行/队列任务并拒绝迟到 spawn；产品文件树/导入/VCS/测试运行时/索引与假插件任务切到工程作用域。`TaskService` 支持 `TaskPriority`、`TaskGroupOptions`（优先级/`max_concurrent`/`TaskCleanupPolicy::{Retain,RemoveOnFinish,KeepLast}`）、父子组级联取消、优先级队列与并发槽位、队列任务取消、scoped 服务过滤；`CancelToken::wait` 可唤醒取消等待及时结束后台任务，handle drop 跳过完成回调但保留本地终态；完成任务记录由服务统一释放分组槽位。进度侧 `ProgressSnapshot` 增加 `cancellable`/不确定进度/`fraction`，`ProgressReporter::subscribe` 提供最新值合并节流流与 `mirror_to` 镜像（索引服务进度写入 TaskService 任务进度），`TaskService::subscribe`/`event_stream` 广播 `Queued/Started/Progress/Finished` 事件并对进度事件做 80ms 阈值节流（完成事件携带终值）；产品新增 `TaskStatusRuntime`（WorkspaceSession）消费事件流，状态栏任务区显示任务名/阶段/确定进度/可取消按钮并随 Workspace 重绘。`ReadinessTracker` 增加 `subscribe`/`event_stream`/`wait_until_ready`/`wait_until`/`allows`/`availability`；产品动作 `Entry` 支持 `with_readiness`，Run/Debug/测试动作在工程未就绪时自动禁用。完成记录：提交 `206af93`，平台测试 228 passed + 2 ignored、根包 307 passed = 535 passed。
- **P0.5b ProcessService（已完成）**：统一进程 API（启动/停止/强杀/超时/环境/工作目录/stdio/编码/事件流/退出原因），替换 LSP/DAP/Run/Test/Terminal/CMake 各自进程胶水；去除专用线程里的 sleep 轮询。平台 `execution::ProcessService` 提供 `ProcessConfig`（program/args/env/cwd/stdin/stdout/stderr/`line_events`/`ProcessEncoding::{Utf8,Latin1}`/timeout）、`ProcessStdio::{Null,Piped,Inherit}`、`ProcessHandle`（pid/stop/kill/cancel_on/wait/wait_timeout/exit/exit_reason）、`ProcessEvent::{Stdout,Stderr,Exited{code,reason}}`（`ProcessExitReason::{Exited,Stopped,Killed,Timeout,Cancelled}`）、`spawn`/`spawn_with_cancel`/`run_capture` 与原始 `ProcessIo` 管道；等待线程阻塞 `Child::wait`，超时/退出由 Condvar 通知，不做 sleep 轮询；终止覆盖进程树（Windows Job Object、Unix 进程组），`CancelToken::on_cancel` 同步回调在取消时立即终止进程并支持注销守卫。LSP/DAP 改用 `ProcessService` 原始管道并保留协议 dedicated IO 任务；Run/Terminal 改用 `spawn` 并消费带退出原因的 `Exited`；Test 命令 runner 与 CMake configure 改用 `run_capture`（取消/超时实际终止进程树，CMake 保留 `ToolMissing` 与失败输出 tail）。契约测试覆盖启动/环境/工作目录/stdout/stderr/退出码/超时/停止/强杀/取消/事件顺序/200 行大输出/UTF-8 与 Latin-1 解码/原始管道 stdin 往返/Handle Drop 清理/TaskService 取消联动，产品补 Run/Terminal 切换工程终止进程树测试。完成记录：提交 `5d21fb9`，平台测试 239 passed + 2 ignored、根包 309 passed = 548 passed，fmt/clippy/check/test 全绿。
- **P0.5c Notification/Log（已完成）**：`NotificationService`（group/severity/actions/dedupe/history/静音/测试替换）；结构化 logger/tracing、错误边界、诊断包；`debug_log` 接入统一日志。平台新增 `notifications` 模块：内置 10 个分组 + 自定义分组注册、`NotificationSeverity::{Info,Success,Warning,Error}`、动作、按 group+dedupe_key 原地更新（occurrences/revision）、有界历史（关闭后保留 dismissed 记录）、分组静音抑制发布、快照与事件流；`NotificationService` 注册为 Application 服务并通过 `Application::notifications()` 读取，测试可通过服务容器替换。新增 `logging` 模块：`LogService` 记录时间戳/级别/目标/结构化字段/线程内 `LogSpan` 栈，`LogSink`/`MemoryLogSink`/`NullLogSink` 可替换并保留有界历史；`diagnostics` 模块提供 `DiagnosticBundle`（日志、通知、分组、静音与工程/插件状态、环境元数据）写出 `report.json`/`logs.txt`/`notifications.txt`，`Application::diagnostic_bundle()`/`export_diagnostics()` 直接导出；`ErrorBoundary::report/catch` 统一写错误日志并按去重键发布错误通知、捕获 panic。产品侧新增 `NotificationRuntime` 消费事件流与真实通知中心面板（分组历史、动作按钮、关闭/全部关闭/清除历史、分组静音/取消静音，替换 `platform` 与 `minimal` 的占位工厂）；产品警告/提示统一经服务入队后弹 gpui-kit toast（静音分组不弹），现有 `push_notification` 调用点全部迁移；`debug_log` 改为 `LogService` 的 stderr/文件 sink（`KEYIDE_DEBUG=1` 记录全部级别，未开启仅 Warn/Error 输出 stderr），原有 `eprintln!` 错误路径迁移到统一日志，构建导入失败接入 `ErrorBoundary`。测试覆盖通知分组/去重/历史/静音/动作/事件流/服务替换、结构化日志与 span/级别过滤/历史尾部、错误边界去重与 panic 捕获、诊断包文件与工程/插件状态、产品通知中心交互与静音、`debug_log` 接入统一日志与诊断导出。完成记录：提交 `9a77247`，平台测试 252 passed + 2 ignored、根包 313 passed = 565 passed，fmt/clippy/check/test 全绿；`INF-P0` 全部收官。
- 验收：关闭工程自动清理任务/语言服务器/进程；长任务可见进度/可取消；ProcessService 至少被 3 个调用方复用；通知/日志可在测试替换。

## 3. INF-P1 / INF-P2 执行摘要

- **INF-P1.1 Run/Debug/Test**：ConfigurationType/Factory、RunManager（工程持久化/模板/选中）、Executor/ProgramRunner/BeforeRunTask、宏/环境变量替换、断点服务（条件/日志/异常）、DAP evaluate/反向请求/attach、TestRunner 能力声明/树形报告/取消；现有 GDB/Python unittest 特例降为插件。**P1.1a 已完成**：平台 `execution` 新增 `ConfigurationType`/`ConfigurationFactory`/`ConfigurationTemplate`、`RunConfig` 类型字段与 `RUN_CONFIGURATION_TYPE_EP`/`PROGRAM_RUNNER_EP`/`BEFORE_RUN_TASK_EP` 扩展点；`RunExecutor` 校验配置、展开 `$PROJECT_DIR$`/`$PROJECT_NAME$`/`${NAME}` 宏与环境变量、按顺序执行 `BeforeRunTask`、选择 `ProgramRunner`（内置 `LocalProgramRunner` 与 `ProgramConfigurationFactory`）并产出 `RunPlan`；工程级 `RunManager` 注册为 Project 服务（`Project::run_manager()`），共用 `run.configurations` typed schema，支持模板创建（id 冲突自动后缀）、add/remove/set_active、外部设置 reload 与持久化；产品 `RunRuntime` 改为经 RunManager 规划与保存，控制台展示前置任务输出与宏展开后的命令行，设置草稿保留 `type_id`，核心默认程序类型/本地执行器经扩展点注册；契约测试覆盖宏/环境替换、模板校验、插件配置类型/执行器/前置任务扩展、RunManager 持久化/活动选择/未知类型兼容，产品补 BeforeRunTask+宏展开真实进程集成。**P1.1b 已完成**：平台 `debugger` 新增 `BreakpointService`（条件/日志消息/命中条件断点、异常断点过滤器、事件流、旧 `files:[[path,[line]]]` JSON 兼容读写），`SourceBreakpoint` 扩展 condition/log_message/hit_condition；DapClient 支持 `evaluate`（结果类型/variablesReference/named/indexed）、`attach`（processId/program/args/cwd/env/stopOnEntry）、`setExceptionBreakpoints`、可注册反向请求处理器（默认仍返回不支持），setBreakpoints 发送 logMessage/hitCondition；新增 `DEBUG_ADAPTER_EP` 调试适配器扩展点与产品核心 GDB 描述符注册。产品 `DebugBreakpoints` 直接复用平台 `BreakpointService` 持久化高级选项/异常过滤器，`DebugRuntime` 发送完整断点与异常过滤器、支持 `start_attach` 与 `evaluate_expression`，Debug 面板/现有会话流程保持；测试覆盖旧格式兼容/高级选项/异常过滤事件、DAP 新请求与反向请求处理器、插件贡献调试适配器及产品持久化/缺失适配器附加降级。**P1.1c 已完成**：平台测试框架新增 `TestRunnerCapabilities`（parallel/filtering/tree_suites/cancellation）与 `TestRunner::capabilities` 默认方法；`TestSuite` 支持嵌套子套件，新增 `TestCaseReport`/`TestSuiteReport`/`TestRunReport` 树形报告与各层汇总、按用例 id 匹配结果；新增 `TestRunnerProvider` 与 `TEST_RUNNER_PROVIDER_EP`（按工程动态创建 runner，`runners_for_project` 与直接 `TEST_RUNNER_EP` 合并），`declare_extensions` 统一声明测试扩展点；产品 `TestRuntime` 支持 `runner_capabilities`/`report_tree`，控制台按树形报告缩进渲染嵌套套件，`cancel` 同时取消发现与运行任务；命令/Python unittest runner 通过 `CommandTestRunnerProvider` 由 `platform` 插件贡献，GDB 调试适配器也改由 `platform` 插件贡献，产品核心不再硬编码测试/GDB 特例；测试覆盖能力声明、树形报告汇总、provider 合并、产品嵌套树控制台渲染，现有命令测试/测试运行时/GDB 适配器链路全绿。完成记录：提交 `b86c44b`，平台测试 263 passed + 2 ignored、根包 316 passed = 579 passed，fmt/clippy/check/test 全绿；`INF-P1.1` 收官。
- **INF-P1.2 工程模型/External System**：WorkspaceModel 持久化、多模块/源根/库/SDK/Toolchain 注册表、External System 同步服务（状态机/任务/进度/取消/重试/诊断/生成与排除目录）、目标与构建动作、模型事件与 VFS/Index/树一致。**P1.2a 已完成**：工程模型数据类型（Module/ContentRoot/SourceRoot/Library/Sdk 等）支持 serde 往返，`SourceRootKind` 增加 `Generated`；新增 `WorkspaceModel`（导入快照 + origin/compile_commands/warnings + `ToolchainRegistry`），支持模块/内容根/源码根/排除目录/库/SDK/工具链的结构化编辑与校验；`ProjectModel` 以 `project.model` typed setting 持久化（`Project::model()`），提供 `workspace/replace_workspace/edit/clear/reload`、事件流 `ProjectModelEventStream` 与 PROJECT_MODEL_CHANGED 同步广播；产品 External System 导入成功写入完整 WorkspaceModel 并持久化工具链，打开工程时恢复模型/编译数据库/警告到 Tree、Targets 与 LanguageRuntime，Tree 订阅模型事件流响应后续编辑；测试覆盖 WorkspaceModel JSON 往返、编辑校验、跨重开持久化/事件流以及产品导入后重开恢复树/状态/编译数据库与模型事件更新树。**P1.2b 已完成**：平台 `external_system` 新增 Project 级 `ExternalSystemService`（`Project::external_sync()`）与 `SyncSnapshot`/`SyncStatus`/`SyncError`/`SyncEventStream`/`EXTERNAL_SYNC_CHANGED`，实现 Idle→Running→Cancelling→Succeeded/Failed/Cancelled 状态机、generation 防过期覆盖、Project 任务组后台同步、进度上报（镜像到任务进度）、取消/重试（attempt 递增）、结构化 `SyncDiagnostic`（级别/code/message/path）与失败经 `ErrorBoundary` 进入构建通知/日志；`ImportResult` 增加 diagnostics/generated_dirs/excluded_dirs 与 `ExternalProjectSystem::import_with_progress` 默认回退；`WorkspaceModel` 持久化 generated_dirs/excluded_dirs，同步成功将目录落入模型内容根（Generated 源码根/排除）并驱动 IndexService 按工作区排除目录过滤；产品 `ProjectImportState` 改为消费平台同步服务（Running/Cancelled/Failed/Ready 映射、取消/重试入口、诊断/生成/排除目录访问器），Targets 面板渲染进度/诊断/生成与排除目录；CMake 上报解析/配置/收集/生成阶段进度，产出 parse-warning/tool-missing/compile-commands-missing 诊断与 build 生成/排除目录，保留缺工具降级；测试覆盖同步服务成功/进度/诊断/目录+索引、失败通知+重试、取消+重试、CMake 配置失败重试联合、产品重试/取消/诊断渲染与持久化恢复。**下一 P1.2c**：目标与构建动作、模型/VFS/Index/树/语言一致性收口。
- **INF-P1.3 Language/LSP**：trait 与 capabilities 对齐，补 rename/workspace symbols/signature/inlay/semanticTokens/documentHighlight/pull diagnostics/completion resolve；多服务器与多根；server 配置 schema 与设置 UI、健康/重启/退避/日志；增量同步或节流全文。
- **INF-P1.4 VCS/Diff/History**：VCS 根/映射/多 provider、ChangeList/状态缓存/刷新事件、commit/stage/rollback/history/annotate 能力协商、Diff/Merge 服务与可插拔内容来源、LocalHistory。
- **INF-P1.5 UI 平台层**：动作上下文/状态（checkable/radio/update）、工具栏/右键菜单/工具窗菜单承载；keymap EP + 用户键位编辑/冲突；通用 Dialog/Notification/StatusBarWidget/ToolWindow 扩展；主题切换/语法配色/图标主题/i18n；SettingsPage/Configurable 框架；物理拆分平台 UI 层与产品壳（可在 P1 末做）。
- **INF-P1.6 测试/可观测性**：`keyide-platform` `test-support`（TempProject/InMemoryVfs/FakeLanguageService/FakeProcess/FakeVcs/FakeTestRunner/EventRecorder/PluginHarness）；插件契约测试；关键路径基准；结构化日志/诊断包/崩溃上报骨架。
- **INF-P2**：多工程/多窗口与会话恢复；进程外 Extension Host（JSON-RPC 贡献协议、运行时描述符/依赖/更新/权限沙箱）；凭据加密/更新器/遥测开关/崩溃上报/远程开发。

## 4. 施工记录

| 日期 | 切片 | 状态 | 记录 |
| --- | --- | --- | --- |
| 2026-12-18 | INF-P0 计划定稿 | 完成 | 本文件落盘；进入 P0.1a |
| 2026-12-18 | INF-P0.1a 工程身份与作用域 | 完成 | 提交 `06a1799`：ProjectId/弱引用注册表/打开关闭事件、ServiceContainer 父容器回退与覆盖、`fork_project()` 工程级扩展注册表、`Application::plugin_report()`；测试平台 158 + 根包 286 = 444 passed，fmt/clippy/check/test 全绿 |
| 2026-12-18 | INF-P0.1b 插件宿主完整化 | 完成 | 提交 `f33f624`：工程级插件装载/服务、启用状态持久化与 `DisabledReason`、最低版本与可选依赖、贡献撤销；平台 167 + 根包 286 = 453 passed |
| 2026-12-18 | INF-P0.1c 命令契约与假产品 | 完成 | 提交 `7b775ba`：平台 `commands` 契约与 availability/context、产品 action 适配器去 GPUI、假插件命令/受控状态/设置页/服务验证、minimal 命令面板验证；平台 169 + 根包 286 = 455 passed |
| 2026-12-18 | INF-P0.2a Settings v2 核心 API | 完成 | 提交 `9c52e65`：`SettingKey`/`SettingScope`/`SettingMigration`/`SettingsService`、分层覆盖、迁移链、校验、变更事件、事务回滚、导出导入；平台 176 + 根包 286 = 462 passed |
| 2026-12-18 | INF-P0.2b 产品设置迁移与 Configurable | 完成 | 提交 `1cf12e5`：应用/工程分层 SettingsService、产品设置 schema 迁移（运行/调试/断点/测试命令/导入选项/上次文件夹/插件禁用）、旧裸 JSON 兼容与 v2 信封、设置页事务保存与事件订阅刷新、Configurable 描述；平台 178 + 根包 292 = 470 passed |
| 2026-12-18 | INF-P0.2c 工程状态与凭据 | 完成 | 提交 `b4b8e7e`：确定性路径→ProjectId 与 `config/projects/<id>` 状态目录、按工程布局存档、标签/最近文件/选中项会话恢复、`Project::state_dir()`、凭据存储抽象与系统/内存实现；平台 181 + 根包 293 = 474 passed |
| 2026-12-18 | INF-P0.3a VFS 升级 | 完成 | 提交 `94400ce`：`VirtualFileSystem` trait + Local/Memory 后端、`VirtualFile`/`FileMetadata`、create/delete/rename/move/copy、`VirtualFilePointer`、统一 VFS 事件、可替换后端与节流 `VfsWatcher`；平台 186 + 根包 293 = 479 passed |
| 2026-12-18 | INF-P0.3b FileTypeRegistry 与语言映射 | 完成 | 提交 `800dc18`：可扩展 FileType 描述符/优先级/图标/glob、`FILE_TYPE_EP`、`FileType::Custom`、VFS 经注册表分类、LanguageRegistry 双向映射、产品语言/文件树/编辑器图标接线；平台 192 + 根包 294 = 486 passed |
| 2026-12-18 | INF-P0.3c DocumentService | 完成 | 提交 `9a52ba2`：路径共享文档句柄、版本化文档事件、BOM/换行保持、冲突策略与强制覆盖、大文件/二进制/只读保护、全局未保存查询、`Project::documents()` 与 EditorSession/Workspace 接线；平台 197 + 根包 295 = 492 passed |
| 2026-12-18 | INF-P0.3d 编辑会话后台化 | 完成 | 提交 `a7585b2`：DocumentEventStream 驱动语法/LSP 同步、后台 Tree-sitter + 取消/版本丢弃、高亮器动态快照、大文件/长行预算、LSP 增量同步与 120ms 防抖；平台 199 + 根包 298 = 497 passed |
| 2026-12-18 | INF-P0.4a Index/Cache 核心 | 完成 | 提交 `d659926`：FileIndex/TextIndex/SymbolIndex trait 与 IndexSnapshot、后台全量构建 + 增量同步 + 取消/generation 丢弃、Readiness/进度、VFS/ProjectModel/Settings 失效驱动、schema 版本缓存、产品 IndexRuntime 120ms 防抖与工程切换；平台 206 + 根包 300 = 506 passed |
| 2026-12-18 | INF-P0.4b 搜索与 contributor | 完成 | 提交 `9407821`：SearchScope + SearchService 作用域文件/文本/符号 API、统一结果/高亮/动作/取消/空态模型、SearchEverywhereContributor EP、内置 Actions/Files/Symbols/Text/Settings 与插件新类别、命令面板复用统一结果并跳转文件/选区/设置页；平台 211 + 根包 303 = 514 passed |
| 2026-12-18 | INF-P0.4c 符号与规模 | 完成 | 提交 `1dbeae1`：LSP workspace symbols 进入符号索引（中性类型/请求转换、覆盖层合并去重、文件变更失效、产品 Running 后异步拉取与 generation 防过期）、VfsWatcher + 模型排除一致性测试、10k 磁盘与 100k 快照规模基准（ignored）；平台 215 passed + 2 ignored、根包 304 passed = 519 passed |
| 2026-12-18 | INF-P0.5a 任务与就绪 | 完成 | 提交 `206af93`：Project 作用域任务组随 dispose 取消、TaskGroup 父子取消/优先级/并发上限/清理策略、取消唤醒与进度合并节流订阅 + 状态栏任务区/取消按钮、Readiness 订阅/等待/availability 与动作禁用门禁；平台 228 passed + 2 ignored、根包 307 passed = 535 passed |
| 2026-12-18 | INF-P0.5b ProcessService | 完成 | 提交 `5d21fb9`：统一 `ProcessService`（启动/停止/强杀/超时/环境/工作目录/stdio/编码/事件流/退出原因、原始协议管道、同步 `run_capture`、进程树清理、`CancelToken::on_cancel` 即时取消），LSP/DAP/Run/Test/Terminal/CMake 全部迁移并移除等待线程 sleep 轮询；平台 239 passed + 2 ignored、根包 309 passed = 548 passed，fmt/clippy/check/test 全绿 |
| 2026-12-18 | INF-P0.5c Notification/Log | 完成 | 提交 `9a77247`：NotificationService（分组/级别/动作/去重/历史/静音/事件流/可替换）、LogService（结构化字段/span/可替换 sink/历史）、DiagnosticBundle 与应用诊断导出、ErrorBoundary；产品通知中心真实面板与事件运行时、全部 UI 通知走服务/静音抑制、`debug_log` 接入统一日志并迁移错误输出；平台 252 passed + 2 ignored、根包 313 passed = 565 passed，fmt/clippy/check/test 全绿；INF-P0 收官 |
| 2026-12-18 | INF-P1.1a Run 配置与执行框架 | 完成 | 提交 `9b1ddf0`：ConfigurationType/Factory 模板与校验、RunManager 工程持久化/模板/活动选择/执行计划、RunExecutor + ProgramRunner + BeforeRunTask 扩展点、宏/环境变量替换、内置程序类型/本地执行器；产品 RunRuntime 接入规划与设置草稿 type_id；平台 257 passed + 2 ignored、根包 314 passed = 571 passed，fmt/clippy/check/test 全绿 |
| 2026-12-18 | INF-P1.1b 调试增强 | 完成 | 提交 `f660f78`：BreakpointService 条件/日志/命中/异常过滤与事件流、旧断点 JSON 兼容、DAP evaluate/attach/setExceptionBreakpoints/反向请求处理器、DEBUG_ADAPTER_EP 调试适配器扩展点；产品 DebugRuntime 高级断点/异常过滤器持久化、附加调试与求值入口、插件适配器可见；平台 261 passed + 2 ignored、根包 315 passed = 576 passed，fmt/clippy/check/test 全绿 |
| 2026-12-18 | INF-P1.1c 测试框架 | 完成 | 提交 `b86c44b`：TestRunnerCapabilities、嵌套套件树形报告 TestRunReport/TestSuiteReport/TestCaseReport、TestRunnerProvider/TEST_RUNNER_PROVIDER_EP 与 runners_for_project、产品 report_tree/树形控制台渲染与发现/运行取消；命令/Python unittest runner（CommandTestRunnerProvider）与 GDB 适配器迁移为 platform 插件贡献；平台 263 passed + 2 ignored、根包 316 passed = 579 passed，fmt/clippy/check/test 全绿；INF-P1.1 收官 |
| 2026-12-18 | INF-P1.2a WorkspaceModel 持久化与编辑 | 完成 | 提交 `3d6225d`：工程模型 serde 与 Generated 源码根、WorkspaceModel/ToolchainRegistry 结构化编辑校验、project.model typed setting 持久化与 ProjectModel 事件流、产品导入保存/重开恢复 Tree/Targets/LanguageRuntime 并响应模型事件；平台 265 passed + 2 ignored、根包 317 passed = 582 passed，fmt/clippy/check/test 全绿 |
| 2026-12-18 | INF-P1.2b External System 同步服务 | 完成 | 提交 `1adc152`：平台 ExternalSystemService 状态机/任务/进度/取消/重试/诊断与生成排除目录、WorkspaceModel 持久化目录与 Index 排除过滤、产品 ProjectImportState/Targets 接入、CMake 进度/诊断/重试联合；平台 268 passed + 2 ignored、根包 321 passed = 589 passed，fmt/clippy/check/test 全绿 |
