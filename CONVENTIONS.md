# keyide 代码规范

本文件是 keyide 的编写契约。新增模块前先读它；每次改动前，先按设计补一节规范，再写代码。
判断标准只有一条：**任何一个文件，能不能在不读相邻文件的前提下被理解、被替换、被测试。**

## 1. 工具链与依赖

- 工具链由 `rust-toolchain.toml` 钉死为 `1.100.0`，与上游 Zed / gpui 一致。不得改回 `stable`：
  `gpui-macros` 用到 `str::trim_prefix`，该特性在 1.100.0 才可用，1.99.1 会在依赖编译早期失败。
- UI 能力一律来自 `gpui-kit`，不自己造控件、不 fork GPUI。
- 新依赖需先证明现有依赖做不到；能用标准库完成的（含 JSON 读写、路径解析）不引新 crate。
  `serde` 是这条的例外并已获批：`ide` 段的反序列化要 `derive(Deserialize)`，而 gpui-kit 只把 serde 藏在
  `gpui_kit::private::serde` 这条内部路径上，拿它当公开 API 用等于把编译绑到别人的实现细节上。该 crate 本来
  就在依赖树里（`serde_json` 带），不增加编译成本。
- 不得硬编码 `C:\Users\ASUS\...` 一类的绝对路径；宿主路径来自环境变量并带显式降级。

## 2. 分层与依赖方向

依赖是单向的，任何环形引用直接判定为设计错误：

仓库自 P1 起是 Cargo workspace，三个包：

- **`crates/keyide-platform/`**（lib `keyide_platform`）：通用 IDE 平台内核。**不得依赖产品 crate、参考产品资产、主题/图标、具体语言/构建系统/调试器生态**；PLG-0 起正式依赖仅 `serde`/`serde_json`、`lsp-types`（仅 LSP 内部转换层，不进公开 API）、`futures`、`url`，生产代码不依赖 `gpui-kit`（`gpui-kit` 仅 dev-dependency 服务既有 GPUI 单测夹具）。插件稳定形状经 `contract` 导出（ID/描述符/扩展点/版本/中性运行时/窄服务能力 trait），异步与专用线程任务经 `runtime` 的 `Runtime`/`RuntimeExecutor` 抽象调度；语言层仅保留中性 `SyntaxEngine`/`SyntaxLanguage` 注册表与 `LanguageClientInfo`，不依赖任何具体语法 grammar crate。
- **`crates/keyide-ui/`**（lib `keyide_ui`，INF-P1.5c 起；UIF-0 起为 IntelliJ 式 UI 框架层）：通用 UI 框架实现层，依赖 `keyide-platform` 与 `gpui-kit`；承载与具体产品外观无关的 gpui-kit 宿主/框架实现（`runtime::GpuiRuntime`/`TaskServiceGpuiExt`、Dialog/Notification 宿主，后续 `data`/`actions`/`workbench`/`tool_windows`/`editor`/`settings`/`dialogs`/`popups`/`design`/`components` 等），不依赖根包 `keyide`、产品主题令牌/资产，生产源码不出现产品/生态名称或 `std::fs`。**工具链铁律（计划 §0.3）：默认只用 `gpui_kit` 公开 API；只有 gpui-kit 无法实现目标功能/效果/性能/可访问性且上游不可行/排期不允许时才允许用 `gpui`，且直接 `gpui` 只允许集中在 `src/gpui_ext/` 已登记例外（计划 §10.2 + `boundary_tests.rs::REGISTERED_GPUI_EXT_FILES`），平台/产品包/根包/插件宿主不得直接依赖或导入 `gpui`。**
- **根 `keyide`**（bin）：CLion 参考产品外壳，依赖 `keyide-platform` 与 `keyide-ui`；产品侧平台 Global 适配放在 `src/kernel.rs`。

```
crates/keyide-platform/src/
  ├─ application.rs   Application/Project 作用域（Rc 句柄；项目挂子 Disposer、独立 services/bus/settings/readiness/vfs；open_folder 单文件夹工程）；PLG-0 起只保留生命周期/容器/总线/设置/任务服务/扩展注册与 Project 身份/事件编排，Application::with_runtime 注入宿主运行时并记录到 Application::runtime()
  ├─ application/assembly.rs 平台装配器（PLG-0）：PlatformServices::install(application, runtime) 安装应用级默认服务；ProjectServicesBuilder 构建工程服务容器、设置/VFS/Document/模型/ExternalSystem/Build/Index/Search/LocalHistory/Diff/Run 及释放挂钩
  ├─ contract.rs     稳定插件契约出口（PLG-0/1）：re-export PluginId/PluginDescriptor/PluginCatalog/PluginContext/PluginScope/ExtensionPoint/FileTypeId/LanguageDescriptor/Contribution*/Runtime*/Version；定义并实现窄能力 trait TaskRuntime/ProcessLauncher/FileSystem/SettingsAccess/EventSink
  ├─ contribution.rs 统一贡献流水线（PLG-1/PSI-1）：ContributionOwner/Kind/SettingContribution/SyntaxContribution/PsiContribution/ContributionBatch/Receipt/Pipeline/Sink（Command/Settings/Language/FileType/Syntax/Psi/DebugAdapter 七类）；validate 全通过才按 sink 顺序 apply，失败逆序回滚；materialize_extension_points 把内置 FILE_TYPE_EP/LANGUAGE_EP 投影进注册表 sink
  ├─ runtime.rs      中性运行时抽象（PLG-0）：RuntimeExecutor/Runtime/RuntimeContext/RuntimeTask（后台 spawn、dedicated 线程 spawn、前台任务与回调上下文派发；不依赖 GPUI）
  ├─ version.rs      共享语义化版本 Version/VersionRange（自 extension_host/manifest.rs 提取，旧路径 re-export 兼容）
  ├─ boundary_tests.rs 可执行边界检查（PLG-0，cfg(test)）：扫描生产源码禁止 GPUI 公共类型/产品生态硬编码、模块单向依赖与 Cargo 依赖方向，并含合成违规自测
  ├─ disposer.rs      Disposable / Disposer（LIFO、幂等、已释放后注册立即执行、create_child 级联）
  ├─ services.rs      ServiceContainer（TypeId→Rc<dyn Any>，register/register_rc/get/get_or_init；主线程作用域）
  ├─ extensions.rs    ExtensionArea / ExtensionPoint<T> / ExtensionRegistry（声明→贡献；按 (order,注册序) 现算；错误不吞）
  ├─ plugin/         编译期插件内核（PLG-1 拆分）：
  │   ├─ descriptor.rs PluginId（运行时可 intern 单一命名空间）/PluginDependency/PluginDescriptor/Plugin trait/PluginFailure/DisabledReason/DisabledPlugin/PluginLoadReport
  │   ├─ catalog.rs   PluginCatalog/CatalogDescriptor/CatalogDependency/PluginOrigin::{Builtin,Runtime}：统一解析重复 id、禁用、运行时 API 版本、依赖缺失/禁用/失败、optional、版本区间、循环与拓扑序
  │   ├─ context.rs   PluginContext（PluginHost 兼容别名）：声明/贡献 EP、注册服务/设置/cleanup、scope；不向插件暴露裸 Application/Project
  │   ├─ scope.rs     PluginScope：基于 Disposer 的插件生命周期清理/资源持有（hold/register_cleanup，LIFO 幂等）
  │   ├─ mod.rs       plugins.disabled 持久化读写、load_plugins/load_project_plugins（委托 PluginCatalog；重装前释放旧 scope）
  │   └─ tests.rs     描述符/依赖/catalog/context/scope 契约测试
  ├─ bus.rs           Topic<T> / MessageBus / Subscription（typed 发布订阅；drop 退订；publish 快照防重入）
  ├─ paths.rs         resolve_config_dir / config_dir（KEYIDE_CONFIG_DIR > APPDATA/XDG/HOME > .keyide）
  ├─ settings.rs      SettingsStore（<key>.json；key 校验；原子 .tmp+rename；保错误原因）；settings/contribution.rs = SettingsSink（设置 schema owner 注册 + SETTINGS_PAGE_EP 投影 + unregister_owner 撤回）
  ├─ settings_pages.rs 设置页/Configurable 契约（SettingsField schema 字段/父组/scope/lazy/校验/重置 + SETTINGS_PAGE_EP，INF-P1.5c 自产品上移）
  ├─ appearance.rs    主题/图标主题扩展点（ThemePackage/IconThemePackage/THEME_PACKAGE_EP/ICON_THEME_PACKAGE_EP，P1.5b）
  ├─ i18n.rs          国际化契约（MessageBundle/I18N_BUNDLE_EP/I18nService 合并/回退/占位符，P1.5b）
  ├─ keymap.rs        键位方案契约（KeymapScheme 继承/KeymapBinding/KEYMAP_EP/用户覆盖/冲突/KeymapService，P1.5a）
  ├─ dialogs.rs       通用对话框契约（DialogService 队列/响应历史/事件流/回调、DialogRequest/DialogContribution/DIALOG_EP，P1.5c）
  ├─ status_bar.rs    状态栏小组件扩展（StatusBarWidget/StatusBarSide/STATUS_BAR_WIDGET_EP，P1.5c）
  ├─ tool_windows.rs  工具窗口扩展（中性 ToolWindowDescriptor/Anchor/Extensions/Mode/TOOL_WINDOW_EP，P1.5c）
  ├─ crash.rs         崩溃上报骨架（CrashReport/CrashReporter 写 crashes/crash-*.json + 日志/通知、recent_crashes、install_panic_hook，P1.6）；P2.3 起唯一序号文件名、with_max_files 有界保留裁剪、with_telemetry 记录 crash.reported 事件
  ├─ credentials.rs   凭据存储（P0.2c/P2.3）：CredentialStore trait、MemoryCredentialStore、SystemCredentialStore（Windows Credential Manager / macOS security / Linux secret-tool）、EncryptedFileCredentialStore（Windows DPAPI 用户作用域密文保险库，秘密仅密文 hex、原子写、篡改报错）
  ├─ telemetry.rs     遥测服务（P2.3）：TelemetryService 默认关闭、仅事件名、抑制计数、有界 200 条待上传队列、drain/clear，跨线程安全供崩溃 hook 共享；Application::telemetry()
  ├─ updater.rs       更新器（P2.3）：UpdateChannel 频道过滤、UpdateSettings（频道/静默/启动检查）、UpdateFeed 本地 `<config>/updates/feed.json`、UpdateState（Idle/UpToDate/Available/SilentStaged/Failed）、Application::updater()
  ├─ remote.rs        远程开发接口边界（P2.3）：RemoteKind（提供者定义字符串 id）/RemoteTarget/RemoteConnection/RemoteError、RemoteDevelopmentProvider trait、REMOTE_DEVELOPMENT_EP 与 providers/targets/connect/disconnect 委托；不含传输实现
  ├─ test_support/    测试支持（feature test-support 或 cfg(test)：fixtures.rs TempProject/TempSettings/Deferred/EventRecorder/PluginHarness、fakes.rs FakeLanguageService/FakeVcs/FakeTestRunner/FakeProcessService/FakeProcess、benchmarks.rs 关键路径基准、cfg(test) gpui_runtime.rs 平台单测 GPUI 运行时适配，P1.6/PLG-0）
  ├─ window_sessions.rs 多工程窗口会话注册表（WindowSessionService 注册为应用服务、WindowId/WindowGeometry/WindowSession、`window-sessions.json` 原子持久化与损坏降级、`Application::window_sessions()`、P2.1a；P2.1b 多窗口运行时按 `windows()` 逐窗口恢复）
  ├─ extension_host/ 进程外 Extension Host 基础层（P2.2a–P2.2c / PLG-2）：manifest.rs（schema_version/api_version v1+v2 兼容、Version/VersionRange 自 version.rs re-export、RuntimeHostEntry/RuntimePermissionGrant/PermissionConstraints/ActivationRule/ActivationTrigger/RuntimeContributionCounts/RuntimeDependency/RuntimePluginDescriptor/RuntimePluginUpdate、清单解析校验/未知字段策略/静态贡献去重与权限匹配/目录扫描/依赖拓扑/统一委托 PluginCatalog/`resolve_runtime_plugins_supported` 多 API 版本）、protocol.rs（JSON-RPC 2.0 编解码、initialize/含 file_types 的 HostContributions/HostFileTypeContribution 与 `host/requestPermission` 常量）、client.rs（ExtensionHostClient 请求/响应/取消/通知/有界日志环/可安装反向请求处理器/关闭事件流）、process.rs（ProcessService 原始 stdio + 最小环境白名单/清单 env + 显式 cwd + 独立进程组/进程树 + 注入运行时 dedicated 真实子进程与崩溃隔离，PLG-0 中性签名）、service.rs（ExtensionHostService 注册为应用服务 `Application::extension_hosts()`；v2 静态贡献物化与 `Inactive` 快照、握手对账（精确重复去重/冲突拒绝/动态增量走 `ContributionPipeline`+`ContributionReceipt`）、动态回滚后重新物化静态贡献、`withdraw_static_contributions`、`ActivationHook`/`dispatch_plugin_command`/待执行命令队列、`resolve_default[_with_application]` 混合内置目录并支持 v1+v2、附件 `extensions-state.json` 版本持久化与更新记录、`sandbox_policy`、诊断 `isolation` 口径）、sandbox.rs（HostSandboxPolicy/HostCapability 声明与结构化约束裁决中心 + `host/requestPermission` 反向裁决）、tests.rs；bin/keyide-extension-host-fixture.rs 测试夹具宿主（`--v2`/`--emit-dynamic`/启动激活计数日志、`fixture/info`/`fixture/env`、`fixture/checkPermission` 反向权限探针）
  ├─ scan_policy.rs   工作区扫描策略（中性，切片 A）：WorkspaceScanPolicy 默认空表，区分 index/local_history 忽略目录名并归一化（小写/去空/去重）；Application 服务注入，产品默认列表在 src/workspace_policy.rs
  ├─ file_types.rs    中性 FileType 字符串 id（serde 透明字符串、unknown 兜底）、FileTypeId、FileTypeDescriptor、FileTypeRegistry（默认空表，扩展名/文件名/glob/优先级/图标，register_owned/owner 覆盖栈/unregister_owner）、FILE_TYPE_EP 与 FileTypeSink（owner 投影）
  ├─ vfs.rs           FileKind/FileType（重导出自 file_types）、LocalFileSystem（read_dir 排序/文本校验/写入，不内置分类）、VFS_EVENTS 事件、VfsService（经 FileTypeRegistry 分类后返回、目录读取/刷新/写回发布事件）；平台唯一文件系统边界
  ├─ document.rs      Document（path/name/text/saved_text；脏标记、VFS 保存、重载）与 DocumentError
  ├─ readiness.rs     ReadinessKind/ReadinessState/ReadinessTracker/ReadinessGuard（工程级就绪栈）
  ├─ tasks/           cancel.rs（CancelToken/GenerationCounter）、progress.rs（ProgressReporter/ProgressSnapshot）、
  │                   mod.rs（TaskService/TaskHandle/TaskStatus/TaskOutcome；PLG-0 经中性 Runtime 后台执行 + 前台完成回调 spawn_with_completion）
  ├─ project_model/   P4 工程模型：types.rs（Module/ModuleKind/ContentRoot/SourceRoot/Library/Sdk/OrderEntry/ProjectModelSnapshot）、
  │                   index.rs（ProjectFileIndex 按路径反查 Module/内容根/源码根/排除）、mod.rs（ProjectModel Project 级服务 + PROJECT_MODEL_CHANGED Topic）
  ├─ external_system/ P4 外部构建系统导入接口：ExternalProjectSystem trait、ImportOptions/ImportRequest/ImportResult（`artifacts: BTreeMap` 中性产物表，`with_artifact/artifact`）/ImportError、EXTERNAL_SYSTEM_EP、contribute/systems/detect（平台不点名 CMake/compile_commands）
  ├─ execution/      P5 执行框架：config.rs（RunConfiguration/RunConfigurationList serde 往返）、console.rs（ConsoleBuffer 有界控制台/OutputStream）、process.rs（ProcessHandle 真实子进程：CREATE_NO_WINDOW、stdout/stderr/wait 三路 dedicated 任务、ProcessEvent 流、kill/Drop）
  ├─ test_runner.rs  P5 测试框架：TestCase/TestSuite/TestStatus/TestResult/TestEvent/TestRunSummary/TestRunner trait + TEST_RUNNER_EP + contribute/runners（结果事件流与取消）
  ├─ json_transport.rs P5 共享 JSON 消息 framing：Content-Length 编解码（LSP 与 DAP 协议层复用）
  ├─ debugger/       P5/PLG-3 DAP 调试：types.rs（中性 DebugAdapterConfig/DebugClientInfo/DebugLaunchConfig/Breakpoint/StackFrame/Scope/Variable/DebugEvent/DebugError）、client.rs + client/requests.rs（DapClient 纯状态机与中性请求转换，initialize 使用可注入 DebugClientInfo，默认中性 `debug-client`/`Debug Client`/`debug-adapter`/`en-US`）、server.rs（DapServer 适配器子进程 dedicated writer/reader/stderr，stderr 前缀去品牌）、tests.rs
  ├─ diff.rs         P5/PLG-3 统一差异模型：UnifiedDiff/FileDiff/Hunk/DiffLine 标准统一差异解析（`---`/`+++`/`@@`、hunk 行数边界、忽略未知元数据、路径原样保留）+ parse_merge_conflicts 冲突标记解析；diff/vcs.rs = 平台通用 `VcsRevisionContentSource`（经 `VcsProvider::file_content` 读取修订内容，产品 Git 插件经公共契约复用）
  ├─ vcs.rs          P5 版本控制抽象：FileStatus/VcsChange/VcsChangeList/VcsError、VcsProvider trait、VCS_EP + contribute/providers/detect
  └─ language/        语言层（P3；切片 A 语言中立基线）：FileType→语言→语法/服务器描述符 + 中性 LanguageService + 可注册语法引擎 + LSP 适配器（无内置具体语言/grammar）
      ├─ mod.rs       公开导出（只导出中性类型与 LSP 适配器入口，不导出 lsp_types）
      ├─ descriptor.rs LanguageDescriptor（id/name/file_types/syntax_language/server）与 LanguageServerConfig
      ├─ types.rs      LanguageService trait、LanguageClientInfo（产品注入 clientInfo 身份）、LanguageFuture、UTF-16 LineColumn/TextRange、Diagnostic/Completion/Hover/Location/DocumentSymbol/TextEdit/CodeAction、LanguageCapabilities、LanguageState、LanguageEvent/Stream
      ├─ registry.rs   LanguageRegistry（默认空表，显式注册/覆盖/注销；register_owned/owner 覆盖栈/unregister_owner 恢复）+ LANGUAGE_EP 扩展点 + LanguageSink
      ├─ syntax.rs     SyntaxRegistry（Arc<RwLock<BTreeMap<language_id, Vec<owned grammar>>>>，owner 覆盖栈/按 owner 撤回恢复，Application::syntax_registry 注入）+ SyntaxSink + SyntaxLanguage/SyntaxSnapshot；旧 SyntaxEngine 仅保留兼容 facade
      ├─ psi/          轻量 PSI（PSI-1..PSI-4，参考 IntelliJ Community 分层但语言中立）：mod.rs（导出与 Application::psi_registry）、types.rs（PsiNodeId arena、PsiByteRange、PsiNode、PsiSymbol、PsiDiagnostic/PsiSeverity、PsiScope/PsiLocalDefinition/PsiLocalReference、PsiTarget/PsiResolveResult/PsiReferenceMatch/PsiRenamePlan/PsiTextEdit、不可变 PsiFile、PsiElementRef parent/children/text/node_at_offset）、provider.rs（PsiLanguageProvider/PsiParseInput/PsiParseOutcome/PsiError、PsiContribution、PsiProviderRegistry owner 覆盖栈/恢复与 `register_owned_batch` 同 owner 多 provider、窄能力 trait PsiSymbolProvider/PsiResolveProvider/PsiReferenceProvider/PsiRenameProvider/PsiStubProvider/PsiInjectionProvider 与 PsiSemanticRequest）、view.rs（PSI-4 `PsiInjectionRegion`/`PsiInjectedFile`/`PsiFileView`/`PsiFileViewProvider`：宿主↔注入局部字节偏移/范围映射、`host_start_line`、`aggregate_syntax` 映射注入高亮/折叠/大纲并标记 `[language]` detail、`injected_diagnostics_in_host`、深度 1 注入解析与范围/字符边界/非重叠/上限 64 校验、`view_is_current`）、stub.rs（PsiStub 含 source_language/PsiStubTree/PsiStubRef/PsiStubIndex 按名字/语言路由与替换/移除/清空/generation、PsiStamps 文件/provider/index 戳与快照、`from_file_view` 合并注入 stub）、service.rs（Project 级 PsiService：PsiDocument 含 file/syntax/view、按 (path,language,document_version,provider_revision) 缓存并校验注入片段 provider revision、LRU、cached_document/document/psi_file/file_view/syntax_snapshot/parse_uncached/invalidate/clear、overlay/known_files/with_file_reader/source_text、build_stub_tree/refresh_stubs_from_text/lookup_stubs/search_stubs/remove_file、definition_at/references_at/prepare_rename_at/rename_at 的局部作用域遮蔽+Stub/符号回退+多候选/soft 结果，provider 撤回/版本变化使缓存/Stub 不可见）、contribution.rs（PsiSink，ContributionKind::Psi，批次内跨贡献语言去重并原子批量注册）、tests.rs；不依赖 tree_sitter/lsp_types/GPUI
      └─ lsp/          protocol.rs（Content-Length framing/编解码）、convert.rs（lsp_types↔中性类型/URI）、
                       capabilities.rs（initialize 能力协商→LanguageCapabilities）、client.rs（纯 JSON-RPC 状态机/请求取消/日志/退出）、
                       documents.rs（didOpen 缓存/didChange/didClose）、incoming.rs（initialize 响应路由/通知/服务器请求回复）、
                       service.rs（LspLanguageService 实现 LanguageService）、server.rs（子进程 spawn + 三条 dedicated 阻塞 IO 任务 + shutdown/Drop kill）

crates/keyide-ui/src/（INF-P1.5c 起；UIF-0 起为 IntelliJ 式 UI 框架层，gpui-kit 优先、gpui 仅 gpui_ext/ 例外）
  ├─ runtime.rs      GpuiRuntime（PLG-0）：把 gpui-kit 后台/前台/专用线程执行器适配为平台中性 Runtime；TaskServiceGpuiExt 保持 spawn_gpui/spawn_with_completion_gpui 的 &App/&mut App 产品体验
  ├─ data/mod.rs     UIF-1：SimpleDataContext/CustomizedDataContext/DataManager（provider 后写覆盖；UiDataRule 规则非递归且不覆盖已有数据）
  ├─ context/mod.rs  UIF-1：UiContext（不可变 DataSnapshot + revision + 定制上下文）与 UiContextAssembler
  ├─ actions/        UIF-1：mod.rs（ActionRegistration/ActionManagerImpl/ActionToolbarImpl/ActionPopupMenuImpl/ActionPromoterImpl/MenuModel/ToolbarModel/组树与 add-to-group/readiness 门禁/ingest 新 DTO 与旧 COMMAND_EP）、update.rs（ActionUpdateSession 后台更新/代际丢弃/取消 + SendDataContext）、legacy.rs（LegacyCommandAction/DeclarativeAction）、carriers/{mod,menu_bar,popup}.rs（gpui-kit 菜单/弹出项投影）
  ├─ design/         UIF-2：mod.rs/theme.rs（UITheme/UIThemeBean/UIThemeLookAndFeelInfo/LafManager 父子继承+监听+失败/UIThemeProviderListManager/ThemeMetadataRegistry）、color.rs（UiColor/NamedColor/ColorUtil/UiUtil）、metrics.rs（UiScale/UiMetrics/UiValue/UiInsets/UiBorders/CurrentTheme）、icons.rs（IconRegistry/IconLoader/IconPathPatcher/SvgColorPatcher/CurrentColorPatcher/AllIcons）、editor_colors.rs（EditorColorsScheme/EditorColorsManager/TextAttributesKey）
  ├─ components/     UIF-2：mod.rs（UiComponentStyle + 21 个 Ui* 薄封装：TextField/SearchTextField/CheckBox/Radio/ComboBox/Button/IconButton/SplitButton/Tabs/Table/List/Tree/ScrollPane/Panel/Tooltip/Banner/EmptyState/Progress/Badge/Toast/Splitter）、forms.rs（FormBuilder/FormRow/FormSection/UiDsl/ComponentValidator/DialogValidation/ValidationInfo）
  ├─ dialogs/        UIF-2：dialogs.rs（DialogRuntime 迁 Messages）、panel.rs（DialogPanel）、wrapper.rs（DialogWrapper/DialogWrapperPeer/DialogResult）、messages.rs（Messages/AlertSpec）
  ├─ popups/mod.rs   UIF-2：JBPopupFactory/PopupFactory/ListPopup/PopupChooserBuilder/Balloon/BalloonBuilder
  ├─ dialogs.rs       DialogRuntime：订阅平台 DialogService 事件流，在本窗口以 gpui-kit AlertDialog 呈现并回写响应；可注入产品响应回调（UIF-2 起经 Messages::present_alert 呈现）
  ├─ notifications.rs NotificationRuntime：消费平台 NotificationService 事件流供通知中心/测试查询（自产品迁入，构造接收服务实例）
  ├─ gpui_ext/mod.rs  唯一允许直接使用 gpui 的隔离适配层（UIF-0 建骨架，当前无例外；每个例外须登记计划 §10.2 并同步 boundary_tests.rs::REGISTERED_GPUI_EXT_FILES）
  ├─ boundary_tests.rs UIF-0 可执行边界检查（cfg(test)）：产品/生态名、根包/产品引用、资产/fs 禁止、Cargo 依赖方向、gpui-kit 优先/直接 gpui 白名单、注入违规自测、根包生产源码无直接 gpui
  └─ （UIF-3..6 目标模块骨架文档见 lib.rs：workbench/tool_windows/editor/settings/status_bar/welcome；实现随切片落地）

crates/keyide-platform/src/ui/（UIF-0 起 UI 公共 API，无 gpui-kit/gpui 类型）
  ├─ mod.rs          导出 action/data/dialog/theme；目标子模块文档（toolwindow/settings/editor/status_bar/notification/welcome 随 UIF-3..6 落地）
  ├─ data.rs         UIF-1：DataKey/DataSink/DataSnapshot/DataProvider/DataContext/DataContextExt/UiDataProvider/DataSnapshotProvider/UiDataRule/UI_DATA_RULE_EP/常用 keys
  ├─ action.rs       UIF-1：AnAction/ActionGroup/DefaultActionGroup/ActionRef/AnActionEvent/Presentation/ShortcutSet/ActionUpdateThread/ActionManager/ActionToolbar/ActionPopupMenu/ActionPlaces/ActionPromoter/AnActionWrapper/ActionContribution/ActionGroupContribution/AddToGroup/ACTION_EP/ACTION_GROUP_EP/ACTION_PROMOTER_EP/ActionSink
  ├─ theme.rs        UIF-2：ThemeTokenMetadata/TokenKind/TokenScope/IconDescriptor/IconSource/THEME_TOKEN_METADATA_EP/ICON_DESCRIPTOR_EP
  └─ dialog.rs       UIF-2：ValidationInfo/Modality

main.rs          仅 bootstrap：模块声明、CLI 首个参数作为初始文件夹、application().with_assets(gpui_kit::assets::Assets)、调 app::launch、开窗口。不写业务。
  └─ app.rs      全局装配：主题、平台内核（Application/Project、扩展点声明、按活动产品 `profile.plugins` 装载内置+额外插件、Registry 投影）、ProductState 安装、action 注册、keymap、生命周期钩子。生产入口 launch（候选 CLI > KEYIDE_PROJECT_DIR > 已保存窗口会话 > 上次文件夹 > cwd；`open_startup_windows` 按 WindowSessionService 逐窗口恢复多工程多窗口）；测试/假插件入口 init / init_with_plugins / init_with_folder_in / init_with_folder_in_product（显式配置目录与产品隔离）。INF-P2.2a 起 `bootstrap_for` 还从 `<config>/extensions/*.json` 载入运行时插件清单（坏清单记日志并进 `manifest_failures`），`diagnostic_bundle` 增加 `runtime_plugins` 状态字段；PLG-2 起 `bootstrap_for` 在扩展点投影后调用 `ExtensionHostService::materialize_static_contributions` 物化 v2 静态贡献；INF-P2.2b 起 `finish_install` 启用应用后调 `extension_host_runtime::install` 按激活规则启动宿主，`Workspace::on_app_quit` 调 `shutdown_all`；INF-P2.3 起 `bootstrap_for` 调 `operations::install` 同步凭据后端/遥测/更新器并执行启动检查，`launch_in` 崩溃 hook 带 product/version/os/arch/update_channel 元数据并接遥测与 20 份保留上限。
      ├─ kernel.rs     产品侧平台内核 Global：Application + 当前 Project 的 GPUI 适配；P2.1b 起为活动窗口运行时（workspace_runtime）的兼容镜像，供辅助窗口/旧入口读取（平台库不依赖 GPUI Global）。
      ├─ workspace_runtime.rs 每窗口独立工作区运行时（P2.1b）：`WorkspaceHandle`（共享 Application/当前 Project/窗口会话 id/本窗口 ToolWindowLayout）、`WorkspaceRuntime` Entity（每窗口一套 WorkspaceSession 实体：编辑器/树/索引/语言/导入/构建/运行/调试/VCS/测试/终端/任务状态/通知）、`RuntimeMap` Global（窗口句柄→运行时、待恢复队列、主/活动运行时兼容镜像）、`acquire_runtime_for_window`/`register_window`/`activate_window_runtime`/`queue_pending_runtime`/`install_compat`/`with_window_compat`/`dispose_project_if_unused`；`WorkspaceRuntime::bind_project` 切换窗口工程时保存清空旧编辑器并按新工程重绑各实体。
      ├─ extension_host_runtime.rs 产品 Extension Host 生命周期（P2.2b/P2.2c/PLG-2）：Global `ExtensionHostRuntime`（托管宿主/设置订阅/版本/失败退避）；`install` 安装 `ActivationHook` 并只自动启动 v1、v2 `onStartup` 与启动时匹配 `onWorkspaceContains` glob 的宿主，其余 enabled v2 保持 `Inactive`；命令静态 handler 排队参数并触发激活、握手后冲刷 `command/execute`，`activate_for_language` 由 `EditorSession::open_file` 调用触发 `onLanguage`；前台任务等待 initialize 并调用 `apply_contributions`，每宿主实例带 `instance_id` 代际隔离防旧宿主事件误清理新实例，`start_host` 安装 `HostSandboxPolicy` 并按清单 `working_directory`/项目根/当前目录显式 cwd 启动宿主；`HostEvent::Closed`/失败经 `withdraw_contributions` 撤回动态贡献（静态清单贡献重新物化保留）并刷新动作表与设置页；`stop_host`/`restart_host`（手动重试绕过并清理退避）/`set_enabled`（持久化 `plugins.disabled`、禁用撤回静态贡献、启用恢复静态贡献且无启动规则保持未激活）/`shutdown_all`（`Workspace::on_app_quit`）与 `client_in` 测试入口；生命周期记录 `extension_host.started/failed/stopped/disabled/enabled` 遥测事件。
      ├─ p2_2_tests.rs INF-P2.2a 产品集成测试：扩展目录清单经 bootstrap 载入并进诊断导出；内存传输外部宿主贡献到达产品设置搜索/语言解析/命令派发/调试适配器/诊断与权限拒绝。
      ├─ p2_2b_tests.rs INF-P2.2b 产品集成测试：真实夹具宿主自动启动/缺失宿主隔离/动态命令/设置「插件」页状态汇总；崩溃撤回贡献与动作/语言恢复、设置页失败状态与重启/停止/重启/退出关闭生命周期。
      ├─ p2_2c_tests.rs INF-P2.2c 产品集成测试：持久化禁用启动跳过宿主/设置页状态与切换启用禁用落盘；清单更新检测/状态文件/诊断/设置页更新行；真实宿主权限代理 fileSystem 放行与 network/processSpawn 拒绝且宿主仍健康。
      ├─ p2_2d_tests.rs PLG-2 产品集成测试（真实夹具进程）：v2 无 onStartup 不启动且静态命令/设置/语言/文件类型/调试适配器立即可见；首次命令激活与握手后转发；静态+动态贡献对账与设置页合并；结构化权限探针（fileSystem 根/读写、network 主机、process program/args）越权拒绝且宿主健康；最小环境/cwd 探针；崩溃后静态贡献保留、动态撤回与重试；停止/禁用/启用状态与设置插件页激活方式/静态计数/权限/失败重试；v2 `onStartup`/工作区 glob/编辑器打开文本触发 `onLanguage`/语言自动触发失败退避与手动重试。
      ├─ p2_3_tests.rs INF-P2.3 产品集成测试：高级设置页凭据切换（真实加密读写不落明文）/遥测统计/更新器静默与非静默通知/崩溃裁剪摘要/远程提供者连接/设置落盘复读；真实 Extension Host 事件受遥测开关控制（默认抑制/开启记录/关闭只增抑制）。
      ├─ dialogs.rs    产品确认对话框入口：open_confirm 打开平台 DialogService 并登记按 DialogId 索引的业务回调，由 keyide-ui DialogRuntime 在 GPUI 上下文执行（仅确认触发）；Workspace/本地历史窗口挂载 DialogRuntime。
      ├─ window_sessions.rs 窗口会话产品适配（P2.1a/P2.1b）：按窗口运行时提供的恢复会话 `reopen_window`（沿用逻辑窗口 id/几何）或新建逻辑窗口写当前几何；每窗口独立绑定（不再 `close_other_windows`）、恢复尺寸夹取、bounds 观察/退出落盘、窗口内切换工程重绑并写几何；启动候选读取已保存活动窗口工程根。
      ├─ notifications.rs 通知入队辅助（push_request/warning/info）与 gpui-kit toast，静音分组抑制；NotificationRuntime 重导出自 keyide-ui。
      ├─ product.rs    P5/PLG-3 产品边界与组合根：`ProductProfile { id, display_name, home_title, logo, plugins }`、`CLION`/`MINIMAL` 描述符与 `KEYIDE_PRODUCT=minimal` 选择、`MINIMAL_LOGO` 自绘内联 SVG、`ProductState` Global + `install/current`；`minimal` 只装独立 `MinimalPlugin`（真实项目树 + 通知面板）不装 platform/cmake/git/terminal/vcs-github；测试断言 minimal 无 GDB/命令测试 runner/Git VCS/CMake 外部系统贡献且核心语言包/命令/设置/文件树/编辑器/通知正常。
      ├─ product_conventions.rs PLG-3 产品约定共享层：`COMPILE_COMMANDS_ARTIFACT_ID`（`compile_commands`，`project_import` 重导出）、`TEST_COMMAND_KEY`（`test.command`，`test_runtime` 重导出）、`gdb_adapter_config()`（默认产品 GDB DAP 配置）；供产品核心与独立静态插件单元共享，平台内核不认识这些约定。
      ├─ workspace_session.rs 产品侧工作区会话 Global：持 `Entity<EditorSession>`、`Entity<FileTreeState>`、`Entity<LanguageRuntime>`、`Entity<ProjectImportState>` 与 P5 的 `Entity<RunRuntime>`/`Entity<DebugRuntime>`/`Entity<VcsRuntime>`、P6 的 `Entity<TestRuntime>`/`Entity<TerminalRuntime>`，面板 observe 重绘；P2.1b 起为活动窗口运行时（`WorkspaceRuntime.session`）的兼容镜像，每窗口实体由 `workspace_runtime.rs` 持有；面板工厂经 `with_window_compat`/捕获 handle 绑定本窗口会话与工具窗口布局。
      ├─ editor_session.rs 编辑区多标签会话：每标签平台 `Document` + `Entity<EditorState>` + 语言描述符/语法快照/全文版本 + 可选 `Arc<dyn LanguageService>`；持有注入的 `SyntaxRegistry` 与 `Project::psi()` 句柄：后台语法解析优先走 `PsiService::parse` 消费其 `SyntaxSnapshot` 兼容桥（provider 不支持/失败则回退 `SyntaxRegistry.parse`），不依赖进程级静态表；`rebind_project` 同步切换 PSI/Syntax 句柄；`InputEvent::Change` 同步文本/脏/语法快照并触发 didChange；打开时装高亮器、provider 并缓存 didOpen；关闭发 didClose；`apply_diagnostics` 写 `DiagnosticSet`，`jump_to_location` 跨文件定位选区；P6.3 增加 `gutter_marks: Option<GutterDecorationCollection>`、`active_tab_id` 与 `apply_breakpoint_marks`（按 1 基行号映射行内字节范围，移除/清空时 `dispose` 集合）；PSI-2 起无 LSP/能力缺失时：`Shift+F6` 重命名回退 `PsiService::prepare_rename_at`/`rename_at` 并把 `PsiRenamePlan` 转 `WorkspaceEdit` 走 `apply_workspace_edit` 跨文件落盘；文档高亮/`Ctrl+Shift+F7` 回退 `references_at`；无 LSP 时 `open_file` 安装 `providers::install_psi_definition`，LSP 可用时持有 `RoutedDefinitionProvider`。PSI-3/PSI-4 起：后台语法解析经 `router::psi_view_diagnostics` 把宿主与注入片段 PSI 语法诊断即时写入 `psi_diagnostics`，`apply_diagnostics` 保存 `lsp_diagnostics` 并经 `router::merge_diagnostics` 生成 `merged_diagnostics` 刷新编辑器 `DiagnosticSet`（LSP 优先、范围/消息去重，LSP 清空后 PSI 诊断恢复可见）；文档高亮与重命名统一走 `LanguageFeatureRouter`（`RenamePromptView.source` 暴露来源，版本戳随文档版本）；`diagnostics_for_path`/`all_diagnostics`/`jump_to_text_range` 供 Problems 面板与测试消费。
      ├─ project_import.rs 外部构建导入编排（P4）：`ProjectImportState` Entity；检测 `EXTERNAL_SYSTEM_EP`、读工程级 `ImportOptions`（key `external.import.options`）、`TaskService` 后台导入 + Readiness `Importing` guard、写 `ProjectModel` 服务/刷新树/通知 `LanguageRuntime`、失败降级回文件夹树。
      ├─ run.rs        P5 运行运行时：`RunRuntime` Entity；读 Project settings `run.configurations`、`start_active` 按配置 spawn 真实进程、消费 `ProcessEvent` 写 `ConsoleBuffer`/更新 `RunStatus`（含退出码）、`stop`、`save_configurations`/`activate_configuration`；P6.1 增加外部任务控制台接口（`begin_external_task`/`append_console`/`finish_external_task`/`fail_external_task`，`pid = 0` 表示非真实进程），测试拆入 `run/tests.rs`。
      ├─ test_runtime/ P6.1/PLG-3 测试运行时：mod.rs（`TestRuntime` Entity：读取项目设置 `test.command` + 合并 `TEST_RUNNER_EP` runner，`TaskService` 后台发现/运行全部套件，结果与汇总写 Run 控制台，`cancel`）、report.rs（`TestRunState`、套件/报告与 Run 控制台报告行渲染）、tests.rs；命令 runner/provider 已迁入 `plugins/platform/command_runner.rs` 作为平台静态插件贡献（只经平台契约/产品约定读取 `test.command`）。
      ├─ terminal_runtime/ P6.4 终端运行时：mod.rs（`TerminalRuntime` Entity：行模式命令会话；`open_project` 重置到工程根目录，`submit` 处理内建 `cd`/`clear`/`cls` 或经系统 shell `spawn_process` 启动真实命令并消费 `ProcessEvent` 维护 `TerminalStatus`/`ConsoleBuffer`，`stop` kill 当前命令；单命令串行，不引 PTY/VT）、tests.rs。
      ├─ debug/        P5 调试运行时：mod.rs（`DebugRuntime` Entity/`DebugStatus`/`DebugBreakpoints`，key `debug.adapter` 与 `KEYIDE_DAP_SERVER` 覆盖命令；默认产品 GDB 配置委托 `product_conventions::gdb_adapter_config`）、breakpoints.rs（按文件持久化 1 基行号，key `debug.breakpoints`）、session.rs（initialize→launch→setBreakpoints/configurationDone、启动客户端时注入产品 `DebugClientInfo`、停止时刷新线程/栈帧/作用域/变量、单步/继续/输出/结束清理）、tests.rs。
      ├─ vcs.rs        P5 版本控制运行时：`VcsRuntime` Entity；检测 `VCS_EP` 提供者、`TaskService` 后台刷新状态/分支/变更、`select_file` 获取 unified diff 并解析为 `UnifiedDiff`、失败/非仓库空闲降级；P6.3 `refresh` 在选中文件仍变更时重读其 diff。
      ├─ language/      产品语言适配层：mod.rs（注册表查询/初始语法快照/UTF-16↔字节↔标量列换算/`language_client_info` 产品 LSP 身份）、highlighter.rs（平台 SyntaxSnapshot→gpui-kit InputHighlighter seam）、router.rs（PSI-3 `LanguageFeatureRouter`：`FeatureSource::{Lsp,Psi,Builtin}`、能力矩阵 `policy_for`/`decision`、`definition`/`references`/`document_highlights`/`prepare_rename`/`rename` LSP 优先+超时竞速+PSI 回退、`Routed`/`RouteMeta`/`FeatureStamp`、`psi_file_diagnostics`/`psi_view_diagnostics`（含注入诊断宿主映射）与 LSP 优先去重的 `merge_diagnostics`；只消费平台中性 DTO/无 LSP 协议类型）、providers.rs（gpui-kit completion/hover/definition/showDocument seam + 中性诊断→编辑器诊断；定义跳转 `RoutedDefinitionProvider` 经 router，LSP 优先/失败超时空回退 PSI；`install_psi_definition` 复用 router）、runtime.rs（LanguageRuntime Entity：按语言懒启 LSP 服务器、消费事件、失败降级、Readiness Indexing guard、c/cpp 追加 `--compile-commands-dir`；服务器停止/失败清空 LSP 诊断并保留 PSI 诊断）、syntax/（Tree-sitter 语法包：原平台 Rust/C/C++ grammar/query/折叠/大纲迁出，`builtin_syntax_contributions` 经 `SyntaxSink` 注册进 Application `SyntaxRegistry`，并暴露 `parse_tree`/`snapshot_from_tree`/`outline_from_tree` 给 PSI 复用，旧 `install_builtin_grammars` 仅兼容测试）、markdown_psi.rs（PSI-4 `MarkdownPsiProvider`：CommonMark 围栏/别名/未闭合围栏扫描、Markdown 标题大纲/围栏折叠、`PsiInjectionProvider` 返回 `markdown.fenced_code` 注入，语言包 `core` 批次注册）、psi.rs（PSI-1/PSI-2 `TreeSitterPsiProvider`：Rust/C/C++ 单次 tree-sitter 解析生成中性 `PsiFile` arena/符号/语法诊断 + `SyntaxSnapshot` 兼容桥；PSI-2 叠加 `psi/queries/{rust,c,cpp}.locals.scm` 提取作用域/局部定义/引用、实现 `PsiStubProvider::stub_tree` 直接 tags 查询构建轻量 stub、校验 Rust/C/C++ 重命名标识符；查询源自 nvim-treesitter 保留 Apache-2.0 SPDX/来源声明并登记 `THIRD_PARTY_NOTICES.md`；`builtin_psi_contributions` 并行贡献 TreeSitter/Markdown provider，由语言包经 `PsiSink` 注册，owner `core` 可撤回/重装）。
      ├─ language_pack.rs 产品核心语言包（`PluginId("core")`）：构造 ContributionBatch 经统一流水线（FileTypeSink/LanguageSink/SyntaxSink/PsiSink）贡献默认 12 文件类型、8 语言描述（rust/c/cpp/header/json/toml/markdown/text/shell + rust-analyzer/clangd 默认服务器；markdown 描述符 `syntax="markdown"` 支持围栏注入视图）、Tree-sitter 语法与 PSI provider（TreeSitter + Markdown 并行贡献），安装回执可撤回/重装并清理 SyntaxRegistry/PsiProviderRegistry/注册表/扩展点；同时登记内置 `core` 目录描述符供运行时插件依赖；失败日志走 `Application::logs()`；只与同语言包单元的 `language::syntax`、`language::psi`、`language::markdown_psi` 及产品约定共享层交互；CMake 插件另贡献 `cmake` 文件类型。
      ├─ workspace_policy.rs 产品默认工作区扫描策略：`WorkspaceScanPolicy` 注入索引忽略目录（`.git/.hg/.svn/node_modules`）与本地历史基线忽略目录（`.git/.hg/.svn/.idea/node_modules/target/build/dist`）。
      ├─ file_tree.rs  真实文件树状态：根目录扫描走 `TaskService::spawn_with_completion` + `ReadinessGuard`（Importing→Ready），子目录懒加载、选择/展开/刷新、`visible_rows()`；有工程模型时按 Module/内容根分组（`set_project_model`/`toggle_module`），空模型保持文件夹树。
      ├─ workspace_actions.rs 工作区领域动作：`OpenFolderAction`（原生文件夹选择器/切换工程）、`SaveAllAction`（Ctrl+S/全部保存）。
      ├─ test_actions.rs P6.1 测试领域动作：`RunTestsAction`（`Ctrl+Shift+F10`，结果进 Run 控制台）。
      ├─ settings_actions.rs 设置领域动作：`ShowSettingsAction`（命令面板/菜单 `ShowSettings` 与 `Ctrl+Alt+S` 直接打开设置窗口）、`ToggleSettingsEntryMenuAction`（标题栏齿轮开关设置入口菜单，P7.4）。
      ├─ settings/      P7 设置窗口（独立模态窗口 + CLion 分类树）：mod.rs（`SettingsView` 状态/窗口选项/`open` 单实例/输入订阅；系统窗口名与自绘标题栏 `设置 - keyide`）、catalog.rs + catalog_ide/build/language/tools.rs（213 静态节点：34 分组 + 176 占位页 + 3 内置页 + `SETTINGS_PAGE_EP` 动态“其他设置”组）、tree.rs（`TreeNode`/`NodeKind`/路径/搜索首命中）、actions.rs（选中/历史/展开/清搜索/侧栏/pin/帮助/应用/校验/Esc）、render.rs + sidebar.rs + chrome.rs（根布局/搜索与树/自绘深色标题栏/顶栏/页脚与 `确定/取消/应用(A)`）、content.rs（总览说明+子页链接/占位页/空态）、forms.rs（原 `pages.rs` 拆出的运行/调试/测试表单与插件页）、icons.rs（CLion 提取图标）、drafts.rs（`TextField`/三草稿：读取工程设置、校验、参数/环境变量解析、保存后刷新基线）、tests.rs + tests_apply.rs（独立窗口/总览/搜索/历史/侧栏/持久化 reload/校验/Esc）。
      ├─ settings_pages.rs 设置页调用点：薄重导出平台 `keyide_platform::settings_pages`（Configurable/SettingsField/SETTINGS_PAGE_EP/contribute/pages/declare_extensions；P1.5c 契约与框架已上移）。
      ├─ settings/plugin_page.rs 插件设置页 schema 字段草稿（Text/Integer/Boolean/Choice、父组）、Apply 事务 raw 写入、校验与 reset 刷新。
      ├─ settings/plugins_page.rs 设置「插件」页（P2.2b/P2.2c/PLG-2，`NodeKind::Plugins`）：实时读取平台 `ExtensionHostService` 与 `ExtensionHostRuntime` Global，汇总清单/运行中/启动中/未激活/失败/已停止/已禁用/清单失败并逐插件展示版本/schema/API/启动项/激活方式/静态贡献计数/权限/贡献计数/更新行/最近激活/最近错误，提供禁用启用切换与启动/重启/重试/停止宿主按钮；v1 卡片保持紧凑只展示旧行，v2 追加激活方式与静态贡献摘要；设置窗口订阅运行时 Global 重绘。
      ├─ settings/operations_page.rs 设置「高级设置」页（P2.3，`NodeKind::Operations`）：凭据存储后端切换、遥测开关与统计、更新频道/静默更新/检查更新与状态、最近崩溃摘要、远程开发提供者/目标摘要；读写 `operations.rs` 与平台服务。
      ├─ operations.rs 产品安全与运维整合（P2.3）：`install` 同步凭据后端/遥测/更新器并启动检查；凭据后端切换/遥测开关/更新频道/静默开关/`check_for_updates`（日志+通知+遥测，静默暂存不通知）/崩溃与远程摘要；`CREDENTIAL_VAULT_FILE`。
      ├─ settings_entry_menu/ P7.4 设置入口菜单：mod.rs（`SettingsEntryMenu` 状态/锚定于标题栏齿轮/键盘上下与 Enter/Esc/外部点击/齿轮切换关闭/焦点恢复/菜单命令与占位通知）、view.rs（CLion 新 UI 列表弹窗度量：Microsoft YaHei UI 12px、200×246 面板、行高 24、选中条左右 8/圆角 4、内容左右 16、图标 16+间距 4、8 项 + 4 分隔线、首项预选 blue-50、快捷键/内联状态 `menu-secondary=gray-80`、`expui` 图标与 16px chevron 子菜单箭头、项 id）、tests.rs（顺序/标签/面板 200×246/行高 24/分隔线/快捷键/状态/箭头/键盘/外部点击关闭/占位通知）。
      ├─ plugin/        工具窗口投影：读平台 `TOOL_WINDOW_EP` 中性描述 + 按面板名 `panels::factory_for` 挂产品面板工厂（`PanelFactory = Fn(&mut Window, &mut App)`）形成内部 Registry；插件贡献不携带 GPUI 类型，保留 `ToolWindowExtensions` 浮窗/最大化/窗口化能力标记。
      ├─ plugins/       产品静态插件单元（PLG-3；实现 `keyide_platform::plugin::Plugin`）：`mod.rs` 只做 `BUILTIN_PLUGINS` 组合表/测试注册表；`platform.rs`（+ `platform/command_runner.rs`）贡献项目/提交/结构/构建/运行/调试/问题/通知 + 数据库/Python 控制台/Rust 占位工具窗、GDB 适配器与命令测试 runner/provider；`cmake.rs`（+ parser/lexer/tests）贡献 `CMakeSystem`（ExternalProjectSystem）+ `cmake` 文件类型 + targets 面板；`git.rs` 贡献 `GitVcs` + Diff 面板（经平台 `diff::VcsRevisionContentSource`）；`terminal.rs`/`vcs_github.rs` 工具窗占位；`minimal.rs` 是第二产品独立单元（真实项目树 + 通知面板，自绘内联竖条图标），不进入 `BUILTIN_PLUGINS`。所有插件单元只经 `keyide_platform` 公共契约/EP 与 `crate::product_conventions` 交互，禁止彼此引用 `crate::plugins::<other>`/兄弟 `super` 或依赖 GPUI/UI 宿主。
      ├─ theme/         设计令牌层：尺寸与颜色的唯一数值来源，任何层都可以引用它。
      │   ├─ mod.rs      `IdeTheme` 结构 + gpui `Global` + 取值入口 `theme(cx)`、`stripe(cx, window_active)`、`chrome(cx, window_active)`。不认识文件，不认识 view。
      │   ├─ schema.rs   主题 JSON 里 `ide` 段的形状（palette / alias / components / alt）。纯数据，无解析逻辑。
      │   ├─ resolve.rs  纯函数：JSON 值 → `IdeTheme`。别名递归展开、环检测、缺键回退都在这，可脱开文件系统单测。
      │   └─ loader.rs   只读 IO 边界：从主题目录取 `ide` 段交给 `resolve`。不写文件，不认识任何 view 类型。
      ├─ action/      M5 动作内核：id 主键 + 呈现纯函数 + 载体无关的成员树。只认注册表，不认载体、不认面板实现。接线共五处 + 面板宿主两处（12·5 更新）：`src/app.rs:90` `action::install(cx)`、`src/app.rs:91` `action::state::install(cx)`、`src/app.rs:96` `action::keymap::install(cx)`、`src/workspace.rs:114` `action::carrier::install_bar(cx)`、`src/workspace.rs:116` `action::carrier::watch(cx, &app_menu_bar).detach()`、`src/workspace.rs:118-119` 命令面板只建不渲染（`Palette::open` 才挂上来）、`src/workspace.rs:249` `GotoAction` 落下来开面板；唯一的状态变更点是 `src/workspace.rs:79` `action::state::bump(cx)`（dock `LayoutChanged` 分支——谁的状态变了谁 bump）。
      │   ├─ mod.rs      类型与注册表：`ActionId` / `Place` / `Kind` / `Entry` / `Member` / `Group` / `ActionRegistry`（`Global`）+ `present()` 与 `install(cx)` 装配。零 kit 菜单部件。
      │   ├─ rules.rs     三条译形规则的纯函数（去首/尾/连续分隔线、有无内容、组可用态）。无状态、无 IO，只有这一层允许被载体直接引用。
      │   ├─ state.rs     状态版本源：`ActionState`（`Global` 递增版本号）+ `install` / `bump`。谁的状态变了谁 bump，载体经 `carrier::watch` 的 `observe_global` 订阅重算。
      │   ├─ catalog.rs   抄来的静态表（顶层 12 组 + FileMenu 整棵 + 键位出处）。未钉到 id 的行一律带 `unverified:` 前缀且只许出现在 Stub 上。
      │   ├─ keymap.rs    集中一份键位表并交给同一条 `cx.bind_keys` 缝；显示串不在这里（库自行反查）。出厂表 + 用户差量表的差量表属可编辑键位，未排期（spec §13）。
      │   ├─ views.rs     视图组现算：窗口菜单成员由 `plugin::Registry` 生成（`Activate<Id去空格>ToolWindow` + mnemonic 优先排序），不写死。
      │   ├─ tree.rs      产出面：内核表 + 一个 `Place` ⇒ 一棵 `Vec<Node>`。**本文件不许出现 kit/gpui 的菜单类型**，图标与子菜单 id 都挂在 `Node` 上留给第二个载体。
      │   ├─ search.rs   面板打分内核（切片 12·1）：`Place::ActionSearch` 候选收集 + 平台打分/权重/比较器纯函数（spec §7 规则表）。只读消费 `tree()` 产出，零视图依赖、零状态。
      │   ├─ carrier.rs   第一个消费者（常驻菜单栏）：`Vec<Node>` → kit `Menu` → `GlobalState` + `reload`。本目录允许出现 kit **菜单部件**（`Menu` / `MenuItem` / `AppMenuBar` / `GlobalState`）的两个文件之一。
      │   ├─ expanded_menu.rs 第二个菜单消费者（汉堡展开的 `ExpandableMenu`）：读 `GlobalState::app_menus()` 快照 → kit `PopupMenu`，自绘 CLion 形状的横向菜单条 + 60% 遮罩；☰ 点击展开并自动打开第一组，悬停切组、dismiss 链收起（PLAN §2.5 第 16 档）。
      │   └─ palette.rs  第二个消费者（命令面板，切片 12·2）：预排序候选喂 kit `CommandState` 并关掉库内过滤，绑 `Ctrl+Shift+A`（`GotoAction` 只当派发载体，确认后先关浮层再派发——决策记录 R1）。本目录唯一允许出现 kit 命令面板组件（`component::command`）的文件。
      ├─ debug_log.rs  诊断日志（`KEYIDE_DEBUG=1`）：竖条点击、工具窗显隐/焦点与布局事件写 stderr 并追加 `<config>/debug.log`（`KEYIDE_DEBUG_LOG` 可覆盖路径）；未开启零输出，不引入日志依赖。
      └─ workspace.rs   根 view：把下面几块拼成一个窗口，订阅 dock 事件，处理本层的 Action；P8.3 在构造 `DockArea` 后启用 `set_bottom_dock_spans_sides(true, cx)`（gpui-kit PR #4852），无头测试在 `workspace/tests.rs` 与 `workspace/tool_window_tests.rs`。
          ├─ chrome/    窗口装饰：标题栏、状态栏、边缘竖条。读停靠区实时状态画样式，开合走 dock 的动作，不自己拼布局。
          │   ├─ rail.rs    工具窗口竖条：只画按钮、只发 FocusToolWindow，判定与改布局都不在这里；背景透明让根渐变透出。左竖条上组=Left 主/split 组、下组=Bottom 主组（build/terminal/problems）；右竖条上组=Right 主/split 组、下组=Bottom split 组（如 database），源出 `ToolWindowPaneNewButtonManager.getStripeFor(BOTTOM -> isSplit ? right : left)`。 P8.5 新增 `rail/drop.rs`（拖拽占位块/5/3 虚线框/分隔线渲蓝）与 `rail/tests.rs`。
          │   └─ status_bar.rs P8.1/P8.2 状态栏：左活动文件面包屑/VCS 分支/工程名，右齿轮 + Cargo Check（12px gray-120）+ 最右 16px 状态图标（`success_dark.svg`），高 32 无顶描边。
          └─ dock/      停靠布局：
              ├─ mod.rs          子模块聚合 + 本层对外 Action（FocusToolWindow / HideToolWindow / ResetToolWindowLayoutAction）与竖条点击语义（shown→Hide，否则 Show）。
              ├─ tool_windows.rs P8.4a/P8.4b 工具窗口布局状态：ToolWindowState（name/anchor/order/is_split/visible）+ 全局可变 ToolWindowLayout（面板 BasePanel::visible 读取，未安装时默认可见）+ 默认分组/迁移 restore_layout/layout_from_area/组内切换隐藏/rail_slots/apply_move 纯移动与 order 重排。
              ├─ dnd.rs         P8.4b/P8.4c/P8.5 工具窗拖拽：ToolWindowDrag 载荷、DropTarget 计算（竖条两半/面板两半/双组取所在组）、`update_rail_section_feedback`/`update_pane_feedback` 先校验指针在元素 bounds 内才写 DragFeedback（GPUI 会把每次拖拽移动派给所有 on_drag_move 监听器）、`clear_stale_feedback` 清残留、commit_move 更新状态并 layout::rebuild（记录诊断日志）。P8.5 拆出 `dnd/geometry.rs`（on_prepaint 记录各组 bounds、target_bounds 双组取实际 bounds/单组切半）与 `dnd/preview.rs`（`ToolWindowDragPreview` 30×30 图标缩略图、Workspace 根 `#366ACF4D` 区域填充、按缩略图 bounds 定位的 HelpTooltip『移至 …』与文案）。
              ├─ skin/           P8.1/P8.2/P8.4b/P8.5 停靠区皮肤（原 skin.rs 拆分）：mod.rs 根帧/dock 4px 缝隙（壳层透明，根背景铺 300 高渐变）；chrome.rs 标签组真圆角（rounded(10)，无四角遮罩）/活动面板包装/面板 drag_move+drop 目标 + `on_prepaint` 记录每组 bounds 与 `placement_and_split` 判主/split 组；chrome/header.rs 41 高面板头（单标题/28 高 chip 标签/⋮·− 动作/底线，透明底继承圆角组，− 派发 HideToolWindow，单标题整带可拖）；chrome/tests.rs 10 条无头几何与令牌断言。
              ├─ layout.rs       纯构建默认布局树，无 IO、无文件路径知识：按注册表每边主组 + split 组构建（左 project 主组 + structure split 组，底 build 主组，右 targets 主组），并安装默认隐藏集合；`apply_default`/`rebuild` 通过 `collect_views`/`view_for` 按名字复用已建面板句柄（保住焦点与面板内部状态），并通过 `sync_dock_open` 同步侧栏开合（空侧栏关闭、拖入可见面板的收起侧栏自动展开），末尾调用 `locator::refocus_if_hidden`。
              ├─ panels.rs       面板实现与工厂；把注册表里的每条贡献登记给 gpui-kit。panel_name 的事实来源是 plugin::Registry；各面板 BasePanel::visible 读 tool_windows。
              ├─ run.rs          真实 Run 面板（P5）：观察 `RunRuntime` 显示活动配置名/状态/退出码与控制台输出行（stdout/stderr/system 分色）。
              ├─ terminal.rs     真实 Terminal 面板（P6.4/P8.1）：观察 `TerminalRuntime` 显示就绪 cwd/运行 PID/退出码/停止状态、控制台输出行（stdout/stderr/system 分色）与底部命令输入行（gpui-kit `InputState`）；JetBrains Mono 13px、31 高状态行 + gray-50 分隔、20 高输出行、无边框透明输入行 + `cwd>` 提示、整行点击聚焦；运行中显示 `terminal-stop` 停止按钮；回车提交当前行。
              ├─ debug.rs        真实 Debug 面板（P5/P6.3）：观察 `DebugRuntime` 显示调试状态/断点列表/线程栈帧/作用域与变量/输出；断点行红色圆点、点击 `jump_to_location` 打开源码定位断点行，行尾 × 调 `DebugRuntime::remove_breakpoint` 并重绘。
              ├─ editor.rs       真实编辑区面板：标签条 + `EditorPanel`；P6.3 观察 `DebugRuntime` 与活动标签变化，驱动 `EditorSession::apply_breakpoint_marks` 在编辑器 gutter 绘制红色断点标记（`GutterDecorationCollection`）；无标签时按 `EditorEmptyTextPainter` 渲染居中的六行快捷键提示（`editor-empty-hint`，令牌 `keyide.editor.empty-hint-*`，仅展示不接动作）。
              ├─ commit.rs       真实 Commit 面板（P5）：观察 `VcsRuntime` 显示提供者/分支/变更列表，选中行发 `ShowDiffAction` 并触发 `select_file`。
              ├─ diff.rs         真实 Diff 面板（P5）：观察 `VcsRuntime` 渲染选中文件 `UnifiedDiff`（文件/hunk/上下文/增删行分色）。
              ├─ locator.rs      按实时布局反查 panel_name → PanelId / 所属标签组；reveal 隐藏同组其他工具窗并 select 后 `cx.notify()`，hide 仅隐藏保留竖条按钮、该边全空时关闭 dock；若焦点在被隐藏面板内则把焦点移回可见 fallback/停靠区，避免 Window::dispatch_action 因焦点句柄脱离渲染帧而丢失后续点击动作；`focused_tool_window`/`refocus_if_hidden` 在拖拽重建布局后保护焦点。
              ├─ structure.rs    真实 Structure 面板：读活动标签语法快照的 `outline_rows()`，显示大纲 detail（注入符号如 `[rust]`），点击行把光标定位到符号宿主起点。
              ├─ problems.rs     PSI-3 真实 Problems 面板：读 `EditorSession::all_diagnostics` 合并 LSP/PSI 诊断（显示来源与消息），点击行经 `jump_to_text_range` 定位。
              ├─ targets.rs      真实 Targets 面板（P4）：观察 `ProjectImportState`，显示导入状态/警告、构建系统、编译数据库路径与 Module 目标/依赖。
              └─ persistence.rs  P1 起是平台 SettingsStore 的消费者（key `dock-layout`，落点仍 `<config>/dock-layout.json`）；兼做布局版本判定与降级归档；P8.4a/P8.4b `LAYOUT_VERSION=2`，并持久化 `tool-window-layout`（ToolWindowLayoutFile { version, entries: Vec<SavedToolWindowState> }）；读写函数接受 `Application::config_dir()`，测试配置隔离不再落到真实 APPDATA。
```

约束：

- `dock/` 不得依赖 `workspace.rs` 或 `chrome/`；它只认 gpui-kit 的类型和自己的面板。
- `action/` 只读 dock/plugin 两个面，共三类东西：`plugin::Registry`（视图组的成员来源）、`dock::FocusToolWindow`（键位派发目标），以及 `catalog.rs:126,132` 给两条 `kit:` 纯键位行垫的 kit 停靠区动作类型 `gpui_kit::component::dock::{ClosePanel, ToggleZoom}`（11·6 更正：原句只列前两样，漏了这第三类——它们不是菜单部件，故不触发下面那条 grep 口径，但确实是一个 kit 依赖面；12·5 重核行号：12·4 表体下移前为 `:114,120`）。不得依赖 `chrome/`、`workspace.rs`，也不得反向要求它们为动作系统改布局——内核换载体不该动壳。
- `action/` 里 kit 的**菜单部件**只许出现在 `carrier.rs` 与 `expanded_menu.rs` 两个文件（先例：切片 10 的 `3c480a8 docs(keyide): 同步切片 10 的模块树与规格改动面`；切片 13b 起 `expanded_menu.rs` 是第二个消费者）。其余文件（`mod.rs` / `rules.rs` / `state.rs` / `catalog.rs` / `keymap.rs` / `views.rs` / `tree.rs` / `search.rs` / `palette.rs`）零菜单**导入与构造**（12·5：`search.rs`/`palette.rs` 随切片 12 入列；`palette.rs` 吃的是 kit 命令面板组件 `component::command::{Command, CommandItem, CommandState}`，不属菜单部件词汇——校验口径补一条：`CommandState` 的**类型引用**只许出现在 `palette.rs`（别的文件注释里提到这个名字不算，同下面那条豁免）。注释里提到这些库侧类型名——记档"组级 `disabled` 被库丢掉"那条差形——不算违例；校验口径是 grep `use gpui_kit::` 里带 `Menu` 的行与 `MenuItem{` / `AppMenuBar::` 在这九个文件 0 命中）——它们照样 `use gpui_kit::{App, SharedString, Action, …}`（宿主框架类型，全仓通用，不算菜单词汇），但不认识 `Menu` / `PopupMenu` / `AppMenuBar` 是谁。这样第二个载体（汉堡）加进来时只是多写一个消费者文件，内核一行不改。
- `crates/keyide-platform` 不得依赖产品 crate 或参考产品资产；扩展点公开契约（`Plugin`/`PluginHost`/`ExtensionPoint` 的值类型）不得暴露 `App`/`Window`/GPUI `Entity`。产品特有的 UI 回调（如 `ActionHandler`）只存在产品侧 EP 值里。
- **PSI-1 轻量 PSI 核心与 Tree-sitter Provider（2026-12-19）**：平台 `language/psi` 是 Project 级 `PsiService`（`Project::psi()`）与 Application 级 `PsiProviderRegistry`（`Application::psi_registry()`）的只读 PSI 层：不可变 `PsiFile` arena（节点/符号/语法诊断 side table）、`PsiElementRef` 视图、`PsiService` 缓存键必须包含 `(language_id, document_version, provider_revision)`，提供 LRU 上限、`parse_uncached`（索引等一次性消费不得污染文档缓存）、显式失效与 provider 撤回后缓存不可见；`language/psi` 不得依赖 `tree_sitter`/`lsp_types`/`gpui`（`boundary_tests.rs` 持续检查）。PSI provider 只能由静态受信语言包经 `ContributionKind::Psi`/`PsiSink` 贡献（owner 覆盖栈，撤回恢复/清缓存），外部运行时插件仍只走 LSP。产品 Tree-sitter provider 必须从同一 CST 同时产出 PSI 快照与 `SyntaxSnapshot` 兼容桥；`EditorSession` 后台语法解析优先消费 PSI 桥并在不可用/失败时回退 `SyntaxRegistry`，`IndexService` 符号提取优先消费 PSI symbols（缺 provider 回退语法大纲）；Structure/高亮/折叠不得因 PSI 引入回退。后续 PSI-2 的 Stub 索引/引用解析、PSI-3 LSP 路由、`PsiFileView` 注入与 PSI-5 检查编辑遵循 IntelliJ PSI 分层（StubTree/StubIndex/LighterAST/PsiReference/PsiModificationTracker/FileViewProvider），开源查询移植须保留许可证与来源声明。
- **PSI-2 Stub 索引与本地语义回退（2026-12-19）**：平台 `PsiService` 的 Stub 索引只维护外部可见声明，随 `parse`/`refresh_stubs_from_text`/`remove_file`/`clear` 与 `PsiStamps` generation 同步更新；`PsiStubProvider::stub_tree` 返回 `Some` 时不得回退完整 PSI parse（LightStubBuilder），`IndexService` 符号索引优先经 `refresh_stubs_from_text` 消费 stub（无 provider/空结果回退 `SyntaxRegistry`），文件移除需同步清理 PSI 文件状态；provider revision 变化或撤回后旧缓存/旧 Stub 必须不可见且不参与搜索，`PsiStubTree::from_psi_file` 只是默认兜底。局部解析必须先走作用域链遮蔽（同作用域最近声明、沿 parent 回溯），全局解析/引用/重命名再回退当前文件符号与同语言 Stub；全局引用/重命名须扫描已知同语言文件（overlay 未保存文本优先于 reader），跳过局部绑定与其他声明，解析失败/多候选/soft 如实返回 `PsiResolveResult`，重命名产出字节范围 `PsiRenamePlan` 由调用方校验版本后应用；`language/psi` 仍不得依赖 `tree_sitter`/`lsp_types`/`gpui`。开源查询移植（当前 nvim-treesitter Apache-2.0 locals 查询位于 `src/language/psi/queries/`）必须在文件头保留 SPDX/来源声明并登记 `THIRD_PARTY_NOTICES.md`，不得引入 GPL/AGPL；Helix/IntelliJ 只可借设计/接口不复制实现。产品 `EditorSession`/`providers.rs` 的 PSI 定义/引用/重命名只作为无 LSP、LSP 不支持或 LSP 失败/空结果时的本地基线（LSP 可用优先），默认 CLion 外观/资产/Structure/高亮/折叠与既有 LSP 行为不得回退。
- **PSI-4 文件视图与多语言注入（2026-12-19）**：平台 `language/psi/view.rs` 是唯一注入视图入口：`PsiInjectionProvider` 仅返回宿主字节区域（内容切片 `host_range` + 容器 `container_range`），`PsiFileViewProvider::build_view` 负责校验（语言非空、字符边界、非重叠、非空内容、最多 64 段、深度 1 不递归）并解析注入片段；`PsiFileView`/`PsiInjectedFile` 必须提供局部↔宿主偏移/范围换算、容器/内容命中、`aggregate_syntax`（高亮字节范围/折叠行/大纲符号映射到宿主、大纲 detail 标记 `[language]`）与注入诊断映射；`PsiDocument.view` 为必需字段，`PsiService` 缓存有效性必须同时校验宿主与所有注入片段 provider revision（变化/撤回后旧视图不可见、Stub 同步清理）；注入 stub 以宿主 language_id 挂索引、`source_language`/`[language]` detail 标记来源。`PsiSink` 同 owner 多 provider 必须经 `register_owned_batch` 原子注册并在批次内拒绝重复语言；注入宿主 provider 若覆盖 `stub_tree` 必须自行包含注入声明，否则返回 `None` 走视图回退。注入片段当前为只读展示/导航（不隐式写回宿主）；无注入文档的视图/快照/Stub 行为必须与无注入路径等价；平台 `language/psi` 不依赖具体 grammar/LSP/GPUI 的边界保持。
- **PSI-3 LSP 统一增强路由与诊断合并（2026-12-19）**：产品 `language/router.rs` 是 LSP/PSI/内置能力的唯一决策点：补全/hover/签名/格式化/code action/语义诊断不得回退 PSI；大纲/折叠/高亮/语法诊断以 PSI/内置为即时来源；定义/引用/重命名/文档高亮 LSP 优先，LSP 未运行、未声明能力、失败、超时（`run_lsp_request` 与超时 future 竞速）回退 PSI，LSP 权威空结果（定义按 PSI-2 约定除外、文档高亮/引用视为权威空）不误合并；工作区符号保持 PSI stub 优先 + LSP 覆盖层合并。每个 `Routed<T>` 必须带 `RouteMeta { feature, source, degraded_reason, stamp(document_version/provider_revision/index_generation) }`，调用方不得丢弃失败/超时降级原因（日志改用 `failure_reason`，正常无 LSP 的 PSI 回退不刷警告）。诊断：PSI 语法诊断（来源 `keyide.psi`）由后台语法解析即时写入标签，LSP 诊断到达后由 `merge_diagnostics` 按同范围或归一化消息去重且 LSP 优先、LSP 原始 source 透传；`EditorSession` 必须分别保存 `lsp_diagnostics`/`psi_diagnostics` 并合并到 `DiagnosticSet`，LSP 清空/服务器停止/失败只清 LSP 层，PSI 语法诊断不得丢失；Problems 面板只消费合并结果并展示来源，不得出现 `lsp_types`/GPUI 类型泄漏到平台/UI 公共契约（router 只用平台中性 DTO；gpui-kit provider seam 转换留在 `providers.rs`）。产品新增直接依赖 `futures` 须保留许可证登记。
- **PLG-3 产品静态插件边界（2026-12-19）**：根产品静态插件单元（`platform` 含命令测试 runner、`cmake`、`git`、`vcs-github`、`terminal`、`minimal`、`language_pack`/`language::syntax`）只能经 `keyide_platform` 公共契约/EP 与产品约定共享层 `crate::product_conventions`（及语言包同单元的 `crate::language::syntax`）交互；禁止插件间直接 `crate::plugins::<other>`/兄弟 `super::*` 引用、禁止插件依赖 GPUI/UI 宿主、禁止插件绕过契约引用其他产品核心内部。产品核心/UI 生产源码不得直接引用具体插件模块（组合根 `src/product.rs` 与 `src/plugins/mod.rs` 例外）；`ProductProfile` 只做产品组合、品牌/外观与插件表声明，`minimal` 不加载 CLion/CMake/Git/platform 单元且核心编辑区/文件树/命令/设置/搜索/通知能力不得回退。平台/`keyide-ui` 不得出现产品/生态默认名称、品牌适配器身份、CLion/IntelliJ 资产或主题依赖；DAP `clientInfo` 与语言 `clientInfo` 由产品侧注入，平台只给中性默认；默认产品 GDB 配置与产物/设置 key 留在产品约定/产品层。`crates/keyide-platform/src/boundary_tests.rs` 持续扫描产品静态插件与产品 UI 边界（含注入违规自测），并把 `python`/`clangd`/`rust-analyzer` 等生态词列入平台生产源码禁用词表。
- **PLG-2 运行时插件协议 v2 与权限边界（2026-12-19）**：运行时清单以显式 `schema_version=2`/`api_version=2` 启用 `contributes`/`activation`；v1 清单缺省仍按 API 1 + 隐式 `onStartup` 精确兼容，不得夹带 v2 字段。v2 顶层未知字段、权限约束未知/非法字段、静态贡献重复/缺权限/约束 ids 越界必须在校验阶段拒绝并进入 `manifest_failures`。`RuntimePermission` 字符串写法保持可用；结构化约束只能经 `RuntimePermissionGrant`/`PermissionConstraints` 进入描述符，`HostSandboxPolicy` 是反向能力请求与约束裁决的唯一入口，`ExtensionHostProcess` 必须使用最小环境白名单 + 清单 env、显式 cwd 与独立进程组/进程树；诊断与文档必须写明进程隔离是稳定性边界，不等同于 OS/Wasm 强安全沙箱。v2 静态贡献由 `materialize_static_contributions[_for]` 经流水线物化（owner=插件 id），`Inactive` 快照不代表进程已启动；握手贡献必须先与静态声明对账（精确重复去重、冲突/越权拒绝），动态增量应用后保存回执；动态回滚前必须考虑同 owner 静态贡献（撤回后重新物化静态并保留设置磁盘值），静态贡献仅在禁用/卸载时由 `withdraw_static_contributions` 撤回。产品运行时只按激活规则拉起宿主（v2 无规则保持未激活），`onCommand` 命令先排队并在握手成功后转发，`onLanguage`/`onWorkspaceContains` 自动触发遵守失败退避，手动重试绕过；`app.rs` 启动必须在扩展点投影后物化静态贡献，`EditorSession::open_file` 解析语言后必须触发 `activate_for_language`。
- **PLG-1 插件目录与贡献流水线（2026-12-19）**：`PluginCatalog` 统一解析内置/运行时插件（`PluginOrigin`）；运行时插件可依赖内置 id（产品语言包登记 `core`），产品 runtime/设置插件页/诊断必须用 `resolve_default_with_application` 混合解析。`PluginContext` 不再暴露 `Application`，`PluginScope` 持有插件清理；`ContributionPipeline` 的六类平台 sink 在 `PlatformServices::install` 注册，校验先于一切写入，应用失败按回执逆序回滚并恢复 owner 覆盖前的注册表条目；设置 schema 键、扩展点条目、服务实例、文件类型、语言与语法 provider 均有 owner，撤回清理不得留下缓存/订阅/注册记录。`SyntaxRegistry` 是 Application 服务（`IndexService` 构建请求与 `EditorSession` 后台任务持有克隆句柄），除兼容 facade 外不得在生产解析路径调用静态 `SyntaxEngine`；`app.rs`/`extension_host` 的 file type/language/settings 旁路投影必须走流水线。
- **PLG-0 中性边界（2026-12-19）**：平台生产代码/正式依赖不得出现 `gpui_kit` 或 GPUI 类型（`App`/`Window`/`Entity`/`BackgroundExecutor` 等）；稳定插件形状与窄服务能力（`TaskRuntime`/`ProcessLauncher`/`FileSystem`/`SettingsAccess`/`EventSink`）经 `keyide_platform::contract` 导出，平台服务公开签名只接受中性 `Runtime`/DTO。GPUI 执行器适配只在 `keyide_ui::runtime::GpuiRuntime`；产品组合根 `app::bootstrap_for` 经 `Application::with_runtime` 注入，运行中的 Build/Index/ProjectImport/ExtensionHost 优先消费注入运行时。`application.rs` 只做内核与 Project 身份/生命周期编排，应用默认服务和工程服务构造分别归 `PlatformServices::install` 与 `ProjectServicesBuilder`（`application/assembly.rs`）；`boundary_tests.rs` 持续校验公共 API、产品/生态硬编码、模块单向依赖（`file_types` ← `vfs` ← `language` ← `index`）与 Cargo 依赖方向，并自测能抓注入违规。
- 插件贡献只经 `PluginContext`（兼容别名 `PluginHost`；`declare_extension_point`/`register_extension`/`register_service`/`register_setting`/`register_cleanup`/`fail`，不暴露裸 `Application`/`Project`）与平台/产品侧 EP 助手（`plugin::contribute_tool_window`、`action::contribute_plugin_action`、`settings_pages::contribute`、`external_system::contribute`）。声明式贡献（命令/设置/语言/文件类型/语法/调试适配器）统一走 `ContributionPipeline` + 模块 sink 并带 owner 回执；扩展点必须先声明后贡献，id 一经发布不改；贡献失败进 `PluginFailure` 清单，不许静默吞。
- **工程模型边界（P4；切片 A）**：平台 `project_model` 只持有中性 `ProjectModelSnapshot` 与 `ProjectFileIndex`，不读构建系统文件；`ProjectModel` 是 Project 级服务，`replace`/`clear` 递增 revision 并发布 `PROJECT_MODEL_CHANGED`。构建系统细节只住产品 `src/plugins/cmake*`；`external_system` 只定义 `ExternalProjectSystem` trait、中性请求/结果与 `EXTERNAL_SYSTEM_EP`（Application 级），平台核心不得出现 `cmake`/`CMakeLists`/`compile_commands` 等字样；导入产物统一走 `ImportResult.artifacts`/`SyncSnapshot.artifacts`/`WorkspaceModel.artifacts` 中性路径表，产品约定 key `compile_commands` 只出现在产品层。平台 `WorkspaceScanPolicy` 默认空表，产品 `src/workspace_policy.rs` 注入忽略目录列表；`RemoteKind` 为提供者定义字符串。CMake 命令默认 `cmake`，可用 `KEYIDE_CMAKE` 覆盖；工程级导入选项统一走 Project settings key `external.import.options`（`ImportOptions` JSON），不得写进全局设置。
- **导入与降级（P4）**：`ProjectImportState` 在工程打开/切换时检测外部系统，在 `TaskService` 后台导入并持 Readiness `Importing` guard；成功才替换模型、分组 Project 树、更新 Targets 面板并给 `LanguageRuntime` 设置编译数据库目录；失败/取消/无系统必须清空模型并退回 P2 文件夹树，不得阻塞编辑器或语言服务。`LanguageRuntime` 仅对 `c`/`cpp` 的 clangd 追加 `--compile-commands-dir=<dir>`（已有同参数不重复），切换工程/清空模型时清除。
- `persistence.rs` 不依赖任何 view 类型，输入输出只有 `DockAreaState` 与存档路径；落盘走 `SettingsStore`。除 `crates/keyide-platform/src/vfs.rs`（平台 VFS 文件系统边界）、`crates/keyide-platform/src/settings.rs`、`theme/loader.rs`、`debug_log.rs`（仅 `KEYIDE_DEBUG` 诊断日志追加）与测试外，任何文件不得出现 `std::fs`。
- 交互诊断：统一用 `crate::debug_log!`；设置 `KEYIDE_DEBUG=1` 后竖条点击、`FocusToolWindow` 到达、`reveal/hide`（含焦点渲染状态）与布局变化同时写 stderr 和 `<config>/debug.log`，`KEYIDE_DEBUG_LOG` 可覆盖日志路径。
- 后台任务统一走 `TaskService`（`Application::tasks()`）：前台持有 Entity 与 `TaskHandle`，后台经注入的中性 `Runtime` 只收 `Send` 数据/快照并返回数据，不碰 Entity；取消用 `CancelToken` + generation，进度用 `ProgressReporter` 最新快照（不逐项发事件），工程就绪用 `Project::readiness()`。禁止自建 `std::thread` 池或引 tokio/rayon；只有线程亲和/阻塞调用才用 `Runtime` 的 dedicated 任务（GPUI 适配由 `keyide_ui::runtime::GpuiRuntime` 提供，平台生产代码不依赖 GPUI）。
- **语言服务与语言中立边界（P3；切片 A / PLG-1）**：LSP 协议类型（`lsp_types`）不得进入平台公开 API、插件 API、UI 与 `editor_session.rs`；只允许出现在平台 `language/lsp/{convert,capabilities,client,documents,incoming,service}.rs` 的内部转换层，以及产品 `src/language/providers.rs`（gpui-kit provider trait 的 seam）。UI/插件/编辑器会话只消费 `keyide_platform::language` 的中性类型。平台 `language::syntax` 提供中性 `SyntaxRegistry`/`SyntaxLanguage`/`SyntaxSnapshot`（旧 `SyntaxEngine` 仅兼容 facade），不依赖任何具体语法 grammar；Tree-sitter Rust/C/C++ grammar/query/折叠/大纲归产品 `src/language/syntax/`，产品语言包经统一贡献流水线 `SyntaxSink` 注册进 Application `SyntaxRegistry`（owner `core`）并可撤回/重装，索引与编辑器后台任务持有注入的注册表克隆句柄。`FileTypeRegistry`/`LanguageRegistry` 默认空表，不内置具体语言/生态；产品 `src/language_pack.rs` 经流水线贡献内置文件类型、语言与默认服务器，`CMakePlugin` 经 `FILE_TYPE_EP` 贡献 `cmake` 文件类型（bootstrap 统一 materialize 投影）；产品 `PlatformHighlighter` 只消费平台 `SyntaxSnapshot`，不启用 gpui-kit 内置 tree-sitter highlighter；LSP `clientInfo` 由产品 `language_client_info()` 注入 `LanguageClientInfo`，平台不硬编码产品名/版本。
- **语言服务器生命周期**：进程阻塞 IO 只经 `LspServer::spawn` 的 dedicated 任务（PLG-0 起走注入的中性 `Runtime` dedicated 任务，GPUI 适配在 `keyide_ui::runtime`）；`LanguageRuntime` 每个（工程，语言）一个槽位，启动/初始化期持 `ReadinessKind::Indexing` guard，进入 Running/Failed/Stopped 或槽位销毁时释放；服务器启动失败只向首次打开该语言的文件返回 `Err` 触发一次通知，后续静默降级为仅语法高亮。服务器命令可由 `KEYIDE_LANGUAGE_SERVER_<LANGUAGE_ID大写>` 覆盖。
- **Extension Host 边界（P2.2a–P2.2c）**：平台 `extension_host` 公开契约不出现 GPUI 类型；`ExtensionHostProcess` 经 `ProcessService` 原始 stdio 管道 + 注入运行时的 dedicated 任务承载（stdout JSON-RPC framing、stderr 进统一日志、退出/EOF/协议错误只关闭客户端并失败待响应）；`ExtensionHostService::apply_contributions` 先校验描述符/API 版本/重复 id/声明权限（Command/Settings/Language/DebugAdapter/ProcessSpawn/Network/FileSystem）再原子写入 `COMMAND_EP`/`SETTINGS_PAGE_EP`/`LANGUAGE_EP`/`DEBUG_ADAPTER_EP`，设置动态 key 走 `SettingsService::register_raw`（typed `get` 返回 `TypeMismatch`）；`withdraw_contributions` 原子撤回扩展点贡献、注销 raw 设置（保留磁盘值）并按快照恢复 `LanguageRegistry` 覆盖；`PluginId::interned` 承接运行时插件 id；产品启动从 `<config>/extensions/*.json` 载入清单并暴露在诊断 `runtime_plugins`，坏清单只记日志/清单失败不阻断启动。产品 `extension_host_runtime` 在 `app::finish_install` 自动启动启用宿主（依赖宿主启动失败则阻断依赖方），握手贡献经 `action::refresh_application_actions` 动态重建 `ActionRegistry` 并 `ActionState::bump`；宿主崩溃/停止/重启前撤回贡献并刷新动作表；设置「插件」页只读平台服务与运行时 Global，退出在 `Workspace::on_app_quit` 调 `shutdown_all`。持久化状态：`ExtensionHostService::with_state_path` 写 `<config>/extensions-state.json` 记录已装版本与升级/降级 `RuntimePluginUpdate`（损坏/版本不符退回空状态并保留 `state_error`），启用/禁用复用 `plugins.disabled` 设置 key；权限沙箱为声明白名单 + `HostSandboxPolicy` 反向请求代理（`host/requestPermission` 在客户端读线程裁决，未声明返回 `-32003`；内核级网络/文件系统隔离留后续）。真实子进程集成测试用 `gpui_kit::platform::current_platform(true)` 的真实 `BackgroundExecutor`（dedicated 任务各占独立 OS 线程）并保持平台存活至测试进程结束；产品 `#[gpui_kit::test]` 驱动真实宿主时测试先 `cx.executor().allow_parking()` 允许 OS dedicated 线程跨线程唤醒测试调度器，并通过 `set_test_io_executor` 注入真实执行器；夹具宿主 `fixture/checkPermission` 经反向权限请求验证真实进程能力裁决。
- **安全与运维边界（P2.3）**：`EncryptedFileCredentialStore` 仅在 Windows 使用 DPAPI 用户作用域加密落盘到 `<config>/credentials.vault.json`（只存密文十六进制；账号/服务 key 十六进制编码；非 Windows 返回 Unavailable，系统密钥库仍为首选），秘密始终只经 `CredentialStore` 不写入普通 settings JSON。`TelemetryService` 默认关闭、只记录事件名（不含路径/源码/输入/凭据）；关闭时计入抑制；`UpdaterService` 只读本地 `<config>/updates/feed.json` 不内置网络下载/安装，静默更新开启时发现更新只进入 `SilentStaged` 不弹通知，非静默时经通知服务提示；`CrashReporter` 唯一序号命名/有界保留并可上报 `crash.reported` 事件；`remote` 仅提供 `REMOTE_DEVELOPMENT_EP`/提供者契约/目标与连接委托边界，不实现远程传输（PLAN §1.1 不做项）；设置「高级设置」页只读写这些平台服务与产品设置。安全/遥测/更新器设置 schema key：`security.settings`、`telemetry.settings`、`updater.settings`（Application 作用域）。
- **运行/测试/调试边界（P5）**：平台 `execution`/`test_runner`/`debugger` 只产出中性类型与状态机；产品 `RunRuntime`/`DebugRuntime`（`workspace_session.rs` 实体）消费事件并驱动 Run/Debug 面板。进程/DAP 阻塞 IO 一律走 GPUI dedicated 任务；禁止在 `#[gpui_kit::test]` 里等待真实阻塞进程/DAP IO（TestScheduler 的 dedicated 是协作式本地任务，会挂起），平台单测只覆盖配置/控制台/缺失程序/缺失适配器与 fake transport，真实运行/调试走实机验证。工程级持久化 key：`run.configurations`（RunConfigurationList）、`debug.adapter`（DebugAdapterConfig）、`debug.breakpoints`（按文件 1 基行号）；命令覆盖：`KEYIDE_DAP_SERVER`（适配器命令）、`KEYIDE_GIT`（git 命令）。Run/Debug/Diff 面板 `icon: None`，仅由动作 `reveal` 打开，不占竖条和默认布局；标题栏运行/调试按钮只派发 `RunActiveConfigAction`/`DebugActiveAction`。
- **VCS/差异边界（P5）**：`VcsProvider: Send + Sync` 是平台唯一版本控制抽象（`VCS_EP` Application 级）；Git CLI 细节只住产品 `plugins/git.rs`（`status --porcelain=v1 -b` / `diff --no-color -- <file>`），不引入 git 库依赖；`diff.rs` 只做标准统一差异（`---`/`+++`/`@@` 与 hunk 行数边界，忽略额外元数据行、不识别 `diff --git`、路径原样保留）与冲突标记解析，不读写文件/不认识 Git。`VcsRuntime` 以 `TaskService` 后台刷新，缺失 git/非仓库降级为空状态+可见说明；本轮不做 commit 执行、stage/unstage、历史/merge 编辑器。
- **产品与品牌边界（P5）**：启动产品由 `product::active()` 选择（默认 `CLION`，`KEYIDE_PRODUCT=minimal` 或测试显式传 `&MINIMAL` 选第二产品）；`app::bootstrap_for` 按 `profile.plugins` 装载插件、声明扩展点并安装 `ProductState` Global。标题栏 logo/Home 标题与原生窗口标题只读 `ProductState`/产品描述符，不在核心控件里按产品名分支；默认 CLion 的 logo 字节、Home 标题与 `BUILTIN_PLUGINS` 表保持不变。`minimal` 用独立插件表（仅真实项目树 + 通知面板；核心 editor 仍由 `PluginId("core")` 直接贡献），不加载 platform/cmake/git/terminal/vcs-github 单元；默认布局遇到该侧没有任何已注册默认面板时跳过空停靠区，CLion 三侧均非空不受影响。
- **设置 UI（P6.2）**：`ShowSettingsAction` 由 `Workspace::on_show_settings` 调 `settings::open(window, cx)`，用 gpui-kit `Dialog` 承载自定义 `SettingsView`；外观只读 `theme::settings(cx)`（`clion-islands-dark.json` 新增 `keyide.settings.*` 20 项，来源 ManyIslandsDark `dialog-bg`/`dialog-bg-inline`/`control-border`/`blue-*`/`red-100` 等）。侧栏固定三页（运行配置 / 调试适配器 / 测试命令）+ 动态 `SETTINGS_PAGE_EP` 插件页；搜索按标题/id/keywords 过滤。保存只经 `RunRuntime::save_configurations`、Project settings `debug.adapter` + `DebugRuntime::reload_settings`、Project settings `test.command` + `TestRuntime::reload_project`，`settings` 模块不出现 `std::fs`；Apply 应用到全部脏页，校验失败切到出错页并保留对话框，Cancel/关闭丢弃草稿。catalog 的 `ShowSettings` 从 Stub 升 Live（文件菜单/命令面板可用），键位 `ctrl-alt-s`；默认首屏/主题/布局不变。
- **工作流联动（P6.3）**：`Workspace::on_save_all` 成功保存任意文档后调用 `VcsRuntime::refresh`；`refresh` 重读状态并在选中文件仍变更时重新 `select_file` 刷新 diff（非仓库/无 VCS 保持 Idle）。`DebugPanel` 断点行红色圆点、点击行经 `EditorSession::jump_to_location` 打开源码定位断点行；行尾 × 调 `DebugRuntime::remove_breakpoint`（内部 toggle + 持久化 `debug.breakpoints`）。`DebugRuntime::toggle_breakpoint`/`reload_settings`/`remove_breakpoint` 通知驱动 `EditorPanel::sync_breakpoint_gutter`，`EditorSession::apply_breakpoint_marks` 用 `GutterDecorationCollection` 为各标签按 1 基行号设置 6px 红色 gutter 标记，活动标签切换/断点移除/工程切换同步。gpui-kit 当前 gutter 左键只支持折叠图标/行号定位，没有公开的 gutter 左键回调，因此本轮不实现点击 gutter 切换断点，保留 `Ctrl+F8` 主路径并记为缺口。
- **Test Runner 产品化（P6.1）**：`TestRuntime` 在 `WorkspaceSession`；打开工程先按项目设置 `test.command`（`RunConfiguration` JSON 形状）构造 `CommandTestRunner`，再合并 `TEST_RUNNER_EP` 贡献的 runner；发现/运行在 `TaskService` 后台执行，结果与汇总通过 `RunRuntime` 外部任务控制台接口写 Run 控制台（`pid = 0` 只作非进程占位，`RunPanel` 不显示 PID；已有真实运行进程时拒绝启动测试）。`RunTestsAction`（`ctrl-shift-f10`）由 `Workspace` 消费并 reveal Run 面板；无 runner/无套件/运行中/启动失败均可见通知或控制台/状态失败，不崩溃。命令 runner 以整条命令退出码映射单个用例 Passed/Failed（不解析 unittest/cargo 等框架子用例明细，明细保留在命令输出），不引入新依赖，也不在 `#[gpui_kit::test]` 里等待真实阻塞命令/DAP IO。
- **终端真进程（P6.4）**：`TerminalRuntime` 在 `WorkspaceSession`，是行模式命令会话而非交互式 PTY/VT：每行命令经系统 shell 启动单个真实子进程（Windows `COMSPEC`/`cmd.exe /C`，其他 `$SHELL`/`sh -c`，工作目录为会话 cwd，stdin 为 null），复用平台 `execution::spawn_process`、`ProcessEventStream` 与 `ConsoleBuffer` 回显 stdout/stderr/退出码；`cd`/`clear`/`cls` 在会话内处理，`cd` 用平台 `LocalFileSystem.is_dir` 校验并词法规范化路径。单命令串行，运行中提交新命令被拒绝并写系统行；`TerminalPanel` 使用 gpui-kit `InputState` 回车提交、运行中显示停止按钮；`PanelFactory` 签名带 `&mut Window` 以便面板构造输入状态。边界：无 ANSI/VT 解析、无交互 stdin、无历史/补全，`stop` 只 kill 直接子 shell 进程（子进程树/作业对象留后续）；默认布局、面板名与外观令牌不变。
- **P6.5 验收（2026-12-17）**：P6.0–P6.4 全部落地并同步文档；最终门禁 `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿：**平台 151 + 根包 255 = 406 passed**。默认 CLion 外观/标题栏/主题/布局冻结，minimal 产品边界不变；静态 catalog 35、装配 47、键位 18、候选 32、窗口组 12、默认 13 面板/minimal 3 面板未漂移。P6 已知边界：命令测试 runner 整条命令单用例、设置 UI 仅文本字段+只读插件页、gutter 左键回调缺失（保留 `Ctrl+F8`）、终端行模式非 PTY/VT 且 `stop` 只杀直接子 shell；发布前阶段去 CLion 化/打包与 P6 不做项另排期。验收记录见 `docs/2026-12-17-p6-productization-mvp-plan.md` §5。
- **设置窗口（P7）**：`settings::open` 仍由 `Workspace::on_show_settings` 调用，但改为 `gpui_kit::open_window` 打开 `WindowKind::Dialog` 独立模态窗口（`TitleBar::window_options()` + gpui-kit `TitleBar` 自绘 36px 深色标题栏，系统/自绘标题均为 `设置 - keyide`；`SettingsWindowSlot` Global 单实例激活；默认 1040×700 含标题栏、最小 900×700、居中）。左侧搜索 + 分类树（根分组粗体、chevron 展开折叠、蓝色整行选中 `row-selected-bg=blue-50`、修改蓝点/错误红点、搜索过滤自动展开命中分支）；右侧顶栏（页面图标+`settings-title`、后退/前进/ pin 占位/侧栏切换）、内容区（复合页总览：说明 + `link=blue-100` 子页链接；占位页“此页面尚未实现”卡片；内置三页与插件页仍可编辑）、底部帮助占位 + 消息 + `确定/取消/应用(A)`。保存只经 `RunRuntime::save_configurations`、Project settings `debug.adapter` + `DebugRuntime::reload_settings`、`test.command` + `TestRuntime::reload_project`；`settings` 模块不出现 `std::fs`；Apply 无改动禁用、校验失败切错误页并保留窗口、Esc 先清搜索再关窗。主题新增 `keyide.settings.titlebar-bg`/`link`/`link-hover`（palette 补 `blue-50`/`blue-100` 防 `try_parse_color` 回落内嵌 shadcn 色阶）；默认主窗口标题栏/主题/布局不变。已知边界：除三内置页与插件页外均为占位；pin 仅视觉占位；帮助不打开在线文档；标题固定 `设置 - keyide`；搜索无 Spotlight 内容高亮。
- **设置入口菜单（P7.4）**：标题栏齿轮改派发 `ToggleSettingsEntryMenuAction`，`Workspace` 持有 `SettingsEntryMenu` 并用 `deferred(anchored().position(gear_left, titlebar_height + 2).snap_to_window_with_margin(8))` 在窗口最上层画 CLion `SettingsEntryPointGroup` 菜单（`menu-bg=gray-30`/`menu-border=gray-40`，选中 `row-selected-bg=blue-50`）：`运行任何内容… / Ctrl Ctrl` ｜分隔｜`设置… / Ctrl+Alt+S`、`插件…`｜分隔｜`Backup and Sync… / 关闭`｜分隔｜`主题…`、`按键映射…`、`视图模式…`｜分隔｜`自定义主工具栏 >`（8 项 + 4 分隔线，首项预选）。`设置…` 关闭菜单后调 `settings::open`；其余 7 项关闭菜单并弹 `Notification::info(...尚未接入（占位）)`；支持悬停/↑↓/Enter/Esc/点击外部关闭/齿轮切换关闭并恢复焦点；`ShowSettingsAction`（`Ctrl+Alt+S`/命令面板/菜单）仍直接打开设置窗口。像素口径（`32f6c50` 校正）：字体 `Microsoft YaHei UI` 12px（中文环境系统字体，`other.xml fontSize=12`）；面板 200×246（1px 边框 + 上下 8 + 8×24 + 4×9 分隔线）；行高 24、选中条左右缩进 8/圆角 4、内容左右 16、图标 16 + 间距 4；快捷键未选态/内联状态 `menu-secondary=gray-80`，正文/选中态 `text=gray-130`；`Backup and Sync… 关闭` 的 `关闭` 文本内联；图标取自 CLion `runAnything_dark.svg` / `expui/general/settings_dark.svg` / `statusDisabled_dark.svg`、子菜单箭头 `chevronRight_dark.svg` 16px。边界：除 `设置…` 外仅占位通知，`自定义主工具栏` 不展开二级子菜单；菜单宽 200px 吸附窗口边缘 8px。
- 设置/状态持久化优先 `SettingsStore`；路径解析统一 `keyide_platform::paths`（显式环境变量 > APPDATA / XDG/HOME > `.keyide`），产品层不再复制环境变量链。
- Action 定义在**触发它的领域层**，不放进 `app.rs`：`app.rs` 只做绑定，`workspace.rs` 与 `chrome/` 只消费。
  同一个 Action 允许多个入口（快捷键与竖条按钮），但处理逻辑只写一处。
- 每个模块一个变更理由。一个文件被两类不相关的原因修改，就该拆。
- 单文件目标 250 行以内；超过 400 行必须先拆再提交。示例代码、测试数据不计入。

## 3. 命名

- 类型 `PascalCase`，函数与变量 `snake_case`，常量 `SCREAMING_SNAKE_CASE`。
- 不用缩写；`placement`、`pane`、`dock` 这类领域既有词保留 gpui-kit 的原名，不自创同义词。
- 动作类型与 gpui 惯例一致：无字段动作用 `actions!`，带字段用 `#[derive(Action)]` 单字段元组结构体。
- 模块名描述职责而非实现手段：`persistence` 而不是 `json_io`。

## 4. 错误处理

- 跨过函数边界的失败用 `Result` 表达，错误类型手写 `enum` + `Display`，不引 `anyhow`/`thiserror`。
- 只在系统边界（文件系统、环境变量、反序列化）判断错误；内部代码信任调用方，不重复校验。
- UI 回调与渲染路径里禁止 `unwrap`/`expect`。允许 `expect` 的位置必须满足两点：真的不可能失败，且写明为什么。
- 降级要可见：持久化读失败退回默认布局、写失败只记日志不打断用户，两种情况都不许静默 panic，也不许把错误吞成 `let _ =`。

## 5. 持久化契约

- 写入必须是原子替换：先写同目录 `.tmp`，再 `rename` 覆盖目标。
- 布局带版本号。版本不匹配时提示重置，用户拒绝则沿用旧数据，不得直接丢弃。
- `panel_name` 是磁盘上的契约，不是类型名：一经确定不得改名，改名等同于破坏已有用户布局。事实来源是 `plugin::Registry`（由 `src/plugins/` 的单元与核心贡献写入），`dock/panels.rs` 只做登记。
- 未知面板类型由 gpui-kit 的占位面板承接，不在本项目里做兼容分支。

## 6. GPUI 使用约定

- `&mut Window` 与 `&mut Context<T>` 永远放在参数列表末尾，顺序与 gpui-kit 保持一致。
- `cx.spawn` / `cx.spawn_in` 返回的 `Task` 一旦 drop 就取消：长生命周期任务必须存进实体字段，字段名以 `_` 前缀表明"只为保活而存在"。
- 订阅显式 `.detach()`，短生命周期订阅存入字段，两者不混用。
- 先改状态，再 `cx.notify()`；渲染函数内不得改状态、不得发 IO。
- 后台数据入前台只走平台 `TaskService`（前台持有 Entity/`TaskHandle`，后台 `background_spawn` 只收 `Send` 快照返回数据；取消 `CancelToken` + generation，进度 `ProgressReporter` 最新快照，工程就绪 `ReadinessTracker`）。不自创第三种线程/通道模型。
- 全局可变态优先用 gpui 的 `Global` 机制，不用 `thread_local!` 或 `lazy_static` 绕开生命周期。
- **根视图自带焦点锚点**：`workspace.rs` 持一个 `FocusHandle`，render 的根 div 上 `track_focus`，建窗时窗口没有焦点就
  `window.focus(&handle, cx)` 补一次。gpui 在无焦点时只从 dispatch tree 的**根节点**往上冒泡，后代节点上的
  `on_action` 一律收不到，动作会被静默丢弃——不写这一条，快捷键和竖条按钮看着接好了，实际点不动。
- 主题的明暗在 `app::init` 里显式钉死，不依赖 `gpui_kit::init` 的默认值（它固定落在 Light）。

## 7. 注释与文档

- 默认不写注释。名字能说清的，注释是噪音。
- 该写的只有三类：隐藏约束、不成立的直觉（"这里看着能优化但不能，因为 X"）、跨层不变量。
- `///` 用于对外函数与类型，写契约（前置条件、返回含义、稳定性承诺），不复述实现。
- 禁止保留注释掉的代码、禁止写"用于 X 流程""见 issue #123"这类会过期的出处说明——那些内容属于提交信息。
- 注释里引仓库行号锚点必须开文件核到当轮真实行；动了文件之后全仓按四个模式复扫并逐条核真：`mod\.rs:[0-9]`、`现居 :`、`\.rs:[0-9]`、`` `:[0-9]``（裸冒号锚点）——第四个是切片 12·3/12·4 连续抓到漏网的形状，最容易漏。

## 8. 测试

- 纯逻辑必须有单测：布局构建的结构、持久化往返（存→读→等价）、版本不匹配的降级路径、路径解析的环境变量缺失分支。
- 渲染结果不做单元测试；靠手工验证清单，逐条写在提交信息或里程碑记录里。
- 测试命名说明行为而非方法名：`a_denied_layout_falls_back_to_default`，不用 `test_save`。
- 不为凑覆盖率写断言空的测试。

## 9. 提交前门槛

顺序固定，任一失败不得提交：

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo check
cargo test
```

工作区默认成员是根包与 `crates/keyide-platform`，以上命令同时覆盖两包。

- 提交信息 `<type>(<scope>): <summary>`，scope 用模块名，例如 `feat(dock): 接入停靠区与布局持久化`。
- 一个提交只做一件事；功能改动不与格式化、重构混在一起。

## 10. 明令禁止

- `dbg!`、`todo!`、`unimplemented!`。
- 为"将来可能需要"添加抽象、配置项、feature flag。三处重复才考虑提取。
- 顺手重构与当前任务无关的代码。看到脏代码，记进里程碑，另开提交。
- 把示例代码整段复制进来。参照结构，按本规范重写。
- 一次提交里既改行为又改工具链设置。

## 11. 视觉取数契约

界面上的每个数值都要能回答"从哪抄的"。取数顺序与已抽到的真值记在 PLAN.md §2.5，这里只定写法：

- 尺寸、颜色、字号一律经 `theme/`，**不在控件处写字面量**。`px(37.)` 出现在 `rail.rs` 里算违规；出现在内置主题
  JSON 的 `ide.components` 里才是定义。控件只经 `theme::theme(cx)`、`theme::stripe(cx, window_active)` 或
  `theme::chrome(cx, window_active)` 取字段，不自己解析、不自己混色。
  gpui-kit 自己在 `render` 里写死的尺寸（`TITLE_BAR_HEIGHT`、`StatusBar` 的 padding 撑高）不在此列：
  它的 `TitleBar`/`StatusBar` 都在 `render` 末尾调 `refine_style`，**调用点 `.h(令牌值)` 顶得住**，
  所以覆盖发生在 `chrome/` 的调用点，不改库、也不把库的默认值抄进本项目。
- 表里每个值必须带出处，写在同一个部件键旁边的 `_note.*` 里：主题文件名 + 键名，例如
  `"_note.keyide.stripe.cell-height": "ManyIslandsDark: StripeToolbar.Button.size = 40，实测间距同为 40"`。
  `_` 前缀的键由 `schema::is_note` 识别，读取时一律跳过，不参与渲染。
  没有出处的数值属于自创设计，不许进表；确实取不到就先按 §2.5 第 4 档实测，实测没做就把缺口写进 PLAN，不用"看着差不多"顶替。
- 参照对象的可变状态不是规格：CLion 的工具窗口宽度是用户拖出来的（`UISettings.toolWindowLeftSideCustomWidth`），
  抄结构与默认值，不抄他机器上的拖动结果。
- 图标按用户指令（2026-12-15）一律从本机 CLion / IntelliJ Platform 安装包**逐字节提取**（PLAN §2.3 许可边界修订版），
  文件保留 jar 内 entry 原名与 Apache-2.0 版权注释头；每条出处（jar 相对路径 + entry / 安装目录文件）登记在
  `tools/extract-platform-icons.py` 的 TABLE，不自绘、不改名使用、不拿 Lucide 或别的目录顶替。产品 logo 是 JetBrains
  注册商标，仅作占位，**对外发布前必须换掉**。
- 多色 SVG（产品 logo）走 `img(Image::from_bytes(ImageFormat::Svg, …))` 保留原色；单色图标一律 `Icon::data(bytes)`
  + 令牌 `.text_color(…)` 染成主题色，不要把烘焙色直接画上屏（真值图的图标色是 `icon-default-stroke = gray-120 #C3C5CB`、
  运行/调试绿是 `icon-green-stroke = green-90 #4E9D6C`，不是 SVG 文件里的字母色）。新图标必须先进提取脚本的 TABLE
  并落盘到 `src/assets/icons/`，不许靠目视发现缺图。

## 12. 令牌分层与主题可替换

结构对齐 IntelliJ Platform 的 `theme.json`：一个主题一份 JSON，数值按层解引用，控件只认最外一层。判断标准是
**加一套主题、改一处配色、调一个尺寸，都不该改动 `src/` 里的任何一行。**

| 层 | 对应 IntelliJ | 内容 | 允许出现什么 |
| --- | --- | --- | --- |
| L0 调色板 | `colors` 的直接值 | 名字 → 十六进制 | 唯一允许写 `#RRGGBBAA` 的地方 |
| L1 语义别名 | `colors` 的别名链（`layer-0-bg: gray-10`） | 名字 → 名字 | 只准引用 L0/L1 的名字，递归展开，成环即报错 |
| L2 部件键 | `ui.ToolWindow.Button.selectedBackground` | 键 → 名字或直接值 | 键名照抄 IntelliJ；`alt` 段是同一层的非激活态覆盖 |
| L3 消费 | `JBUI.CurrentTheme.ToolWindow.*` | `theme::stripe(cx, true).background` | 只读字段 |

- **载体**：主题 JSON 放主题目录，`colors` 段归 gpui-kit 解析，`ide` 段归本项目的 `theme/` 解析。serde 忽略未知键，
  所以两段共用一个文件而互不干扰——这是不 fork、不改 gpui-kit 就能扩展的前提。热加载沿用
  `ThemeRegistry::watch_dir` 的回调，keyide 在自己的回调里重解析 `ide` 段。
- **值语法**：复用公开的 `try_parse_color`，认 `#26282C`、`neutral-800`、`white/18`。查找顺序固定为
  **L0/L1 → gpui-kit 色阶**。不能反过来，也不能省掉 L0：CLion 的 `gray-10…160` 与 shadcn 的 `50…950` 不同源，
  直接写 `gray-30` 会被 shadcn 的 gray 色阶接走，静默取到一个错的灰。
- **半透明不许预先混色**：`white/18` 就写 `white/18`，不要算成 `#4E4E50` 填进去。混过一次色，底色一改叠加就跟不上了。
- **尺寸也是数据**：L2 里的尺寸是整数逻辑像素，渲染时乘 `ui.scale` 再包 `px()`。改"竖条按钮 40 → 44"是改 JSON。
- **形状与内缩也是数据**：圆角半径、高亮块边长、盒内偏移同尺寸一样进 L2，控件里写 `rounded(6.)` 算违规。
  参照侧的度量口径要换算后再进表，并把换算过程写进 `_note.*`——例如 IntelliJ 的 `stripeButtonArc = 12`
  是当 `RoundRectangle2D` 的 arcWidth 用的，即**直径**，表里存的 6 是半径。不注明换算，后人无从判断这个 6 从哪来。
- **状态色按参照侧的状态机取，不按 Rust 字段的字面名取**：竖条按钮的状态由 `SquareStripeButtonLook.getState` 决定，
  "面板已打开"落在 **PUSHED**（`ActionButton.pressedBackground`），`selectedBackground` 只对应键盘焦点。
  所以 `Button::selected(bool)` 这个 Rust 字段语义上是"面板可见"，它吃 pressed 值；hover 吃 hover 值。
  键名对不上是组件库的命名问题，不许为了对上名字去用错状态的色，也不许在控件里按状态硬写十六进制。
- **回退只在 resolve 一处**：缺键由 `resolve.rs` 逐键回退内置默认主题，与 gpui-kit `apply_config` 的做法一致。
  控件里出现 `.unwrap_or(...)` 补默认值算违规——那等于把某个主题的假设写死进了布局代码。
- **禁止**按主题名分支（`if theme == "clion-dark" { … }`）。主题之间的差异只允许体现在 JSON 里。

## 决策记录

| 日期 | 决定 | 理由 |
| --- | --- | --- |
| 2026-12-14 | 工具链钉 `1.100.0`，不升级默认 stable | 本机已装且组件齐全；抬 stable 只增加下载与缓存成本，无收益 |
| 2026-12-14 | `IO 集中在 persistence.rs` | 布局读写是唯一的外部副作用，隔离后其余模块可纯逻辑测试 |
| 2026-12-14 | 面板用单一泛化类型 + 名称注册，不为一块面板写一个 struct | 六个占位面板若各写一套 trait 实现，M3 接真实内容时要重写六遍 |
| 2026-12-14 | Action 定义在领域层（`dock/mod.rs`），`app.rs` 只做绑定 | 键位是装配，开合是语义；都堆进 `app.rs` 会让它随功能线性膨胀 |
| 2026-12-14 | ~~工具窗口动作负载用停靠方位，不用面板名~~ **已被下面两条推翻** | 原理由是"按名选面板要把 `panel_name` 反查成 `PanelId`，做出来是半套"；实测 `DockArea::select_panel` 与 `PaneTree::panels()` 都是公开 API，反查不需要自建注册表 |
| 2026-12-14 | 工具窗口动作用 `FocusToolWindow(PanelKind)`，`ToggleToolWindow(DockPlacement)` 删除 | CLion 的竖条按钮是**按面板**的：同一区域里"项目"和"结构"要各自激活，负载放方位表达不了这件事 |
| 2026-12-14 | 面板身份不建注册表，`dock/locator.rs` 按实时布局反查 | 另存一份 name → id 只会在面板被关掉、标签被点走后留下脏映射；布局本身就是唯一真相 |
| 2026-12-14 | 竖条自写 `chrome/rail.rs`，不用 gpui-kit 的 `Sidebar` | `Sidebar` 的 `COLLAPSED_WIDTH` 是 48，CLion 是 37；而且它是"整条侧栏收成图标宽"的应用导航，不是永远在的工具窗口条（PLAN §2.2） |
| 2026-12-14 | 关掉 `DockSkin` 的 toggle 按钮（标签条上那个收起箭头） | CLion 没有这个入口，开合全走竖条；留着就是自加控件，已记进 PLAN §2.1 偏差表 |
| 2026-12-14 | ~~`theme.rs` 只放**当前画面上用到**的令牌，抽到但还没用的值留在 PLAN §2.5 的真值表~~ **已被下面的 JSON 令牌层取代** | 原理由是"空放的常量会被 `dead_code` 拦下，正好当提醒"；改成主题文件后数值出处搬进 `_note.*`，这条约束的载体变了，原则（不许写没出处的值）不变 |
| 2026-12-14 | 取数顺序钉死：CLion 自带 jar → 克隆的 IntelliJ platform 源码 → 运行时 UIA 实测 | 前两步静态、可复现、不打扰用户；实测要激活 CLion 窗口抢焦点，只在前面都取不到时才做（PLAN §2.5） |
| 2026-12-14 | 快捷键对齐 JetBrains 的 Windows 默认 keymap，不抄 OpenIDEA 的键位表 | OpenIDEA 的 keymap 是 React 侧自定义的；用户手上的肌肉记忆来自 CLion |
| 2026-12-14 | 面包屑移出壳语义，工程标签色并入工程模型 | 已核实 breadcrumb 在 OpenIDEA 里只是编辑器层 `navigate.navigationBar`（`when: "projectOpen"`）；颜色槽的着色对象是工程实体 |
| 2026-12-14 | `app::init` 在 `gpui_kit::init` 之后显式 `Theme::change(Dark)` | 组件库的 `init` 硬写 Light（`crates/component/src/theme/mod.rs:36-42`，随 v1.0.0）；不翻这一层整窗白底，`theme::rail` 的深色令牌成了画面里唯一的深色块 |
| 2026-12-14 | 新建 `assets.rs`：`icon_assets!` 内嵌自用图标，`AppAssets` 合并后回退组件包 | 默认 `Assets` 只嵌 `default-icons.txt` 的 107 条，缺图**不报错只留空位**；`with_assets` 是唯一的注入口，README 也确认全量 `AllAssets` 要多付 1 MiB |
| 2026-12-14 | 根视图带 `FocusHandle` 并在建窗时补一次 `window.focus` | 无焦点时 `dispatch_action` 只走 dispatch tree 的根，后代 div 的 `on_action` 收不到；`App::on_action` 的回调拿不到 `&mut Window`，而 `toggle_dock`/`reveal` 必须要 window |
| 2026-12-14 | 第 4 档实测先用截图量像素，UIA 语义档挂起 | 量尺寸不需要语义边界，且不抢用户焦点；代价是"这块像素属于哪个控件"只能看图认，已作为缺口 5 登记进 PLAN §2.5 |
| 2026-12-14 | 令牌层做成 JSON 驱动的四层解引用（§12），不用 Rust `const` 表 | 用户要求加主题与自定义选项不必大动干戈；`const` 表改一处配色要动源码重编译，且数值出处散在代码里，与 §11 的取数契约冲突 |
| 2026-12-14 | keyide 的扩展段走同一份主题 JSON 的 `ide` 键，不 fork 也不改 gpui-kit | `ThemeConfigColors` 是 `#[non_exhaustive]` 固定字段，加不进 IDE 专有键；serde 忽略未知键使"一个文件两段读"成立；§1 已禁止 fork |
| 2026-12-14 | 自带 L0 调色板，查找顺序定为 L0/L1 → gpui-kit 色阶 | CLion 的 `gray-10…160` 与 shadcn 的 `50…950` 不同源；若让 gpui-kit 先接，`gray-30` 会静默解析成 shadcn 的灰，取错值还不报错 |
| 2026-12-14 | 竖条取 `theme::stripe(cx, window_active)`，`window_active` 用 `Window::is_window_active()` | IntelliJ 的 `alt.*` 语义就是"窗口没被系统聚焦"；gpui 的 `is_active` 只挂在 `WindowHandle` 上，`Window` 上对应的是 `is_window_active()`（`gpui-0.3.0/src/window.rs:3663`） |
| 2026-12-14 | 主题全局经 `cx.global::<CurrentTheme>()` 读，不用 `default_global` | 后者要 `&mut App`，渲染路径只有 `&App`；更要紧的是"没装配就静默退回内置值"会掩盖 `app::init` 漏调 `install`，缺了就该炸在明处 |
| 2026-12-14 | `Stripe::KEYS` 连同 `unread_keys` 一起关进 `#[cfg(test)]` | 这张表只服务"抄进表却没人读"的守卫测试，生产路径按字段取值；挂在 `pub` 上既进二进制又触发 `dead_code` |
| 2026-12-14 | 测试里的颜色字面量统一写 `0xrrggbbaa`，与主题 JSON 同序 | `close_to` 第一版按 `0xaarrgb` 拆通道，三条对拍测试全红才发现顺序写反——字面量本身合法，编译器不拦，只有断言拦得住 |
| 2026-12-16 | 组不置灰：`carrier` 对顶层 `Menu` 与嵌套 `MenuItem::Submenu` 一律投影 `disabled: false`，叶子照旧 `disabled: !enabled`（用户终审裁定 C，切片 11·7） | kit 的 `submenu()` 写死 `disabled: false`、转换处丢掉 `submenu.disabled`、顶层横条 0 次 `disabled`；写 `!enabled` 是"算得出、画不出"的死写入。改库违反只读约束、自绘要整条替换 `AppMenuBar`，都不值得 |
| 2026-12-16 | 状态版本源用 gpui `Global` 广播：`ActionState`（递增 `revision`）+ `observe_global`（用户终审裁定 C"基础设施要建好"，切片 11·7） | 谁的状态变了谁 `bump`，载体不用轮询；`global_mut` 推通知且同轮同类型通知合并（`gpui-0.3.0` `src/app.rs:2818/:2379/:1039`）；`observe_global` 挂在实体上，漏装 `state::install` 会在首次 `bump` 时炸在明处 |
| 2026-12-16 | 命令面板动作确认**先关浮层再派发**（裁定 R1，切片 12·2） | 浮层与 Workspace 视图子树是兄弟节点，浮层里的确认冒泡不到视图根的 `on_action`——原地派发等于静默丢弃；先关再派，目标动作统一由 Workspace 消费。后面所有宿主（SE 全量、弹出菜单）都要踩这条 |
| 2026-12-17 | 汉堡展开菜单做成第二个菜单消费者 `action::expanded_menu`，下拉用 kit `PopupMenu` + 自绘菜单条 | 平台 `ExpandableMenu` 在 ☰ 点击时把 headerContent 换成「菜单条面板 + 60% 遮罩」并自动打开第一组；kit `AppMenuBar` 是静态快照且无打开指定菜单的 API，所以新增一个消费者文件读同一份 `GlobalState::app_menus()` 快照，内核与 `carrier` 零改动；渐变生成挪到 `theme::gradient` 让覆盖层复用同一张图。GPUI `anchored()` InPlace 的 bounds 在本组合里为 `(0,0)`（弹层被 `.snap_to_window_with_margin(8)` 吸到左上角），弹层改用 `.position(point(x,y))`，x 由菜单项 `canvas` prepaint 量到的左缘给出 |
| 2026-12-17 | 设计目标改为 IntelliJ Platform 式通用 IDE 平台；CLion 降为第一个参考产品/产品包，**现阶段冻结外观** | 用户确认（PLAN §1）。最终要真实文件夹 + 真实生产力；验证可用示例/假插件；去 CLion 化/品牌/资产替换只在发布前做 |
| 2026-12-17 | 插件模型：编译期 Rust 插件内核 + 通用 ExtensionPoint/Service/描述符；未来第三方走进程外 Extension Host；不做 dylib 通用 ABI | Rust 无稳定 ABI、GPUI 类型不能安全跨 DLL、崩溃无法隔离；进程外可复用 LSP/DAP 且隔离好；WASM 按需再评估（PLAN §1.2 D-P1） |
| 2026-12-17 | 语言智能：LSP 为主 + Tree-sitter 本地语法层 + 平台自有 VFS/工程/文档/文件索引（C 方案） | 最快获得真实生产力且可跨语言；平台定义自己的 LanguageService 接口，LSP 只是首个适配器；构建导入与 DAP 调试独立于 LSP（PLAN §1.2 D-P2） |
| 2026-12-17 | 后台任务：GPUI 执行器 + 平台 TaskService（CancelToken + generation + ProgressReporter + 工程级 Readiness） | 状态只住前台，后台只算 Send 快照；不照搬 IntelliJ EDT/读写锁；禁止自建线程池/tokio/rayon；协作取消与快照进度可测试（PLAN §1.2 D-P3） |
| 2026-12-17 | P1 拆出 `crates/keyide-platform` 库 crate 与 Cargo workspace；产品侧 `kernel.rs` 持 Application/Project Global | 平台核心不得依赖 CLion 资产；测试可脱离产品直接建 Application/插件/任务；库 API 天然是平台边界（P1 切片计划） |
| 2026-12-17 | Tree-sitter 归平台 `language::syntax`，产出中性 `SyntaxSnapshot`；产品 `PlatformHighlighter` 只做 gpui-kit `InputHighlighter` 适配，不启用 kit 内置 highlighter | 语法层是平台能力（高亮/折叠/大纲同源一份解析），产品不碰 grammar/查询；避免双解析，换编辑器组件或后端不改平台。捕获名沿用 Tree-sitter 生态名，样式交给主题样式解析器 |
| 2026-12-17 | LSP 只是 `LanguageService` 的首个适配器；`lsp_types` 仅限平台内部转换层与产品 `providers.rs` seam；阻塞 IO 走 GPUI dedicated 任务 | 协议细节不泄露到 UI/插件 API，以后可加原生 PSI/其他后端；不建线程池、不引 tokio/rayon；registry gpui 0.3.0 用 `scheduler_executor().spawn_dedicated` 封装 |
| 2026-12-17 | 语言服务器失败降级：每个（工程，语言）一个槽位，启动/初始化期间持 Readiness `Indexing` guard；缺失/启动失败首次通知一次，后续静默仅语法高亮；`KEYIDE_LANGUAGE_SERVER_<ID>` 覆盖命令 | 服务器是外部可选依赖，缺失/崩溃不能拖垮 UI 或卡住工程就绪；通知不重复刷屏；本机 clangd 路径不一，环境变量覆盖便于验证且不硬编码绝对路径 |
| 2026-12-17 | 工程模型归平台（`project_model` 服务 + Topic）、构建导入用 `EXTERNAL_SYSTEM_EP` 抽象、CMake 细节只住产品 `plugins/cmake` | 平台核心不点名 CMake/Gradle；模型快照中性可测；换构建系统或第二产品只换插件贡献；Project View 与 clangd 只消费模型/编译数据库，不改平台核心 |
| 2026-12-17 | CMake 导入 = 轻量 CMakeLists 声明解析（Module/源码根/依赖）+ 真实 `cmake` 配置生成 `compile_commands.json`；缺工具保留解析模型并警告、配置失败降级文件夹树 | 完整 CMake 解释器不在 P4 范围；编译数据库必须由真实 cmake 生成才可靠；解析模型服务 Project View/目标列表，失败不能拖垮编辑器 |
| 2026-12-17 | 工程级导入选项持久化在 Project settings key `external.import.options`（`ImportOptions` JSON）；设置变更经 `ProjectImportState::update_options` 触发重新导入 | 工程级设置跟工程走（config/projects/<name>/settings），重启可恢复；为后续 CMake 设置页 UI 留单一入口 |
| 2026-12-17 | P5 运行：平台 `execution` 定义配置/控制台/真实进程；产品 `RunRuntime` 消费 `ProcessEvent` 写控制台与状态 | 子进程 stdout/stderr/wait 三路都走 dedicated 任务，wait 用短轮询 `try_wait` 便于 stop 拿锁 kill；避免在 GPUI test scheduler 中等待真实阻塞 IO（会挂起），平台单测只覆盖配置/缺失程序，真实进程由实机 Run 按钮验证（stdout/stderr/非零退出码） |
| 2026-12-17 | P5 调试：共享 `json_transport` framing；`DapClient` 纯状态机 + `DapServer` 真实子进程；产品 `DebugRuntime` 走 `initialize→launch→setBreakpoints/configurationDone→stopped 刷新` | LSP 的 `protocol` 仅 re-export 保持公开 API；DAP 只覆盖核心请求/事件，反向请求回复失败；阻塞读写走 dedicated；`debug.breakpoints` 按文件持久化 1 基行号，适配器配置 `debug.adapter` 可被 `KEYIDE_DAP_SERVER` 覆盖命令；本机 GDB 17.2 读不了 MSVC PDB，实机用真实 DAP over stdio 的 Python 适配器夹具 |
| 2026-12-17 | P5 VCS：平台只留 `VcsProvider`/`VCS_EP`/`UnifiedDiff` 解析；Git CLI 细节只住 `plugins/git.rs`，`KEYIDE_GIT` 覆盖命令 | 平台核心不依赖 git 库或 CLI；`VcsRuntime` 在 `TaskService` 后台刷新，非仓库/缺 git 降级为空状态；Commit 面板显示真实分支与变更、点选后 Diff 面板显示 unified diff；`MergeConflict` 仅解析与单测，不做 commit/stage/历史/merge 编辑器 |
| 2026-12-17 | P5 产品边界：`ProductProfile` + `ProductState` Global；`KEYIDE_PRODUCT=minimal` 显式选第二产品，测试可传 `&MINIMAL`；标题栏 logo/Home 标题/原生窗口标题均读产品描述符，不按产品名写分支 | 默认 CLion 的 logo 字节、Home 标题与内置插件表原样保留；`minimal` 独立插件表只装真实项目树 + 通知面板（+核心 editor），不加载 CLion/CMake 专属单元；默认布局跳过无已注册默认面板的侧栏，避免最小产品出现空白停靠区，CLion 不受影响 |
| 2026-12-17 | P6.1 Test Runner 产品化：项目设置 `test.command` 构造 `CommandTestRunner` + 合并 `TEST_RUNNER_EP` runner，`TestRuntime` 后台运行并把结果/汇总写入 Run 控制台 | 复用 P5 平台 Test Runner 契约与 Run 控制台，不新增测试面板/新依赖；命令退出码映射单用例 Passed/Failed，框架子用例明细留在命令输出；Run 控制台外部任务用 `pid = 0` 占位，原真实进程行为不变；`Ctrl+Shift+F10` 作为唯一入口（`shortcut_only` 不进面板候选）；实机 `python -m unittest` 与无头 fake/命令 runner 双验证 |
| 2026-12-17 | P6.2 设置 UI：用 gpui-kit `Dialog` 承载自定义 `SettingsView`（左搜索+页列表 / 右分组卡片 / 底部取消/应用/确定），外观使用新增 `theme::settings` L2 tokens，不复用 kit `Settings` 组件与默认 shadcn 深色 | kit 默认 dark 为 neutral-950，与 CLion Islands（#191A1C/#212326/#26282C/#3871E1）不一致；参考 ManyIslandsDark 的 dialog/control/blue/red 叶子与 IntelliJ 设置对话框结构，自绘列表/表单用 kit Input 样式覆盖；编辑器/默认布局/标题栏令牌不变；Apply 全页校验失败切页；不直接碰文件，只走 SettingsStore/Runtime |
| 2026-12-17 | P6.3 工作流联动：保存成功触发 `VcsRuntime::refresh`（保留选中文件并重读 diff）；Debug 面板断点行点击跳转 + 行尾 × 移除；编辑器 gutter 断点标记用 gpui-kit `GutterDecorationCollection` 只读红条，观察 `DebugRuntime`/活动标签同步 | gpui-kit gutter 左键只命中折叠图标/行号定位，没有公开的 gutter 左键回调，故不硬改库也不叠加遮挡 gutter 的覆盖层；`Ctrl+F8` 仍是切换主路径，Debug 面板行点击提供跳转与移除；`GutterDecorationCollection` drop 不会自动清理，移除/清空时必须 `dispose`；保存 VCS 刷新只在确有文档保存成功时触发，避免空保存刷 git |
| 2026-12-17 | P7 设置窗口：独立模态窗口（`TitleBar::window_options` + 自绘深色标题栏 `设置 - keyide`、1040×700/最小 900×700、单实例）+ 213 节点 CLion 分类树（分组/总览/占位/内置三页/插件“其他设置”）+ 自绘侧栏搜索树/顶栏历史/页脚按钮 | IntelliJ `SettingsDialog`/`SettingsEditor`/`SettingsTreeView`/`SettingsFilter`/`ConfigurablesListPanel` 与 CLion 2026.3 注册/中文资源/主题取证；Windows 原生标题栏被系统强调色染蓝，故用 gpui-kit `TitleBar` 自绘并新增 `titlebar-bg`/`link`/`link-hover` 令牌、palette 补 `blue-50`/`blue-100`（防回落内嵌 shadcn 浅蓝）、选中行改 blue-50；运行/调试/测试与插件页保存路径沿用 P6.2，`settings` 生产代码无 `std::fs`；pin/帮助/占位页仅占位并登记边界；主窗 CLion 外观冻结 |
| 2026-12-17 | P7.4 设置入口菜单：齿轮先弹 CLion `SettingsEntryPointGroup` 菜单（8 项 + 4 分隔线、首项预选、图标/快捷键/状态/子菜单箭头），`设置…` 才打开设置窗口；其余项占位通知 | `PlatformActions.xml`/`settingsSync.core.xml`/`SettingsEntryPointAction.java`/`SettingsEntryPointGroup.java`/`$default.xml`/`SettingsSyncStatusAction.kt` 与 CLion 2026.3.1 资源取证；菜单用 `Workspace` 内 `deferred(anchored)` 自绘（新增 `menu-bg`/`menu-border` 令牌与 3 个 CLion 图标），齿轮区域内的外部点击让位给齿轮切换避免关闭后立刻重开；`ShowSettings`（Ctrl+Alt+S/命令面板）保持直接开窗；菜单宽度固定 200px 吸附窗口边距 8px；除设置…外仅占位通知 |
| 2026-12-17 | P7.4 菜单像素校正：按 CLion 新 UI 列表弹窗度量改为 Microsoft YaHei UI 12px、行高 24、面板 200×246、内容左右 16/图标间距 4、快捷键/I 状态 gray-80、内联『关闭』、expui settings 图标与 16px 子菜单箭头 | 依据 `PopupListElementRenderer`/`PopupUtil`/`GroupHeaderSeparator`/`JBUI.CurrentTheme.Popup` 与 CLion `other.xml fontSize=12.0`、JBR `win.messagebox.font` 探针（`w(运行任何内容…)=82`、`w(     Ctrl Ctrl)=64`）；新增 `menu-secondary` 令牌；旧粗齿轮 `gearPlain_dark.svg` 删除换 `settings_dark.svg`；无头断言面板/行高几何，实机像素验证 |
| 2026-12-17 | P8.1 主窗口 Islands 壳层：DockArea 4px 缝隙 + 10px 圆角（反圆角 SVG 遮罩）、面板头 28 高 chip + `⋮`/`−`、状态栏分支/面包屑 + Cargo Check、终端 JetBrains Mono | 按用户 CLion 2026.3 截图（1384×991）实测：`Islands.emptyGap=4`、`Island.arc=20`→半径 10、窗口底 `#26282C`、chip 高 28/圆角 6/间距 4/内边距 6/左 8/选中 gray-30+gray-50、状态栏右齿轮+文字落点 x1242..1333、终端等宽 13px/31 高分隔行；GPUI 无圆角裁剪，故四角盖 10×10 反圆角 SVG；`dock/skin` 拆 4 文件保持 <400 行；底部跨左列/顶部渐变底/右竖条 4 图标/标题栏 42 等差异登记 P8 文档 §4 待续 |
| 2026-12-17 | P8.3 底栏跨列：采用 gpui-kit opt-in `DockArea::set_bottom_dock_spans_sides(true, cx)`，keyide `Workspace::new` 启用，底栏横跨左/中/右工具窗下方 | gpui-base 根布局原固定 `row[Left, column[Center, Bottom], Right]`；PR #4852 从 `origin/main` 加默认关闭的运行时开关，开启后 `column[row[Left, Center, Right], Bottom]`，不改布局树/持久化/RTL/zoom/拖拽/缩放；上游复用 `DockAreaRenderer` 钩子与 dock story/docs；PR #4852 已合入 main（squash `6ae4b255`），本地 gpui-kit main 同步至 `f75c04d7`，keyide 继续用同仓 path 依赖；未改 keyide 持久化版本（开关不落盘） |
| 2026-12-18 | P8.5 工具窗拖拽预览照抄 CLion：区域高亮 `#366ACF4D`、竖条 24×1 蓝色分隔线 + 30×30 圆角占位填充 + 手绘 1px 虚线框（5/3 节拍）、30×30 图标缩略图（`#40434A` 底 + `#C3C5CB` 图标 + 0.85 透明）、HelpTooltip 104×34/`#33353B`/`#D1D3D9`/12px，文案『移至 …』；`dnd` 拆 `geometry`/`preview`，`rail` 拆 `drop`/`tests` | 依 CLion `ToolWindowDragHelper`/`AbstractDroppableStripe`/`SquareStripeButtonLook` 与参考图逐像素；GPUI `border_dashed` 在 Windows 后端不落像素故逐段铺 1px；tooltip 按缩略图 bounds 定位而非光标；`ElementExt::on_prepaint` 取每组真实 bounds 让双组高亮只盖所在组；单文件 <400 行 |
| 2026-12-18 | 标题栏窗口三键（最小化/最大化还原/关闭）修复：窗口按钮外层补 `h_full` 保持 47×40 全栏高；窗口图标前景独立为白色 `icon-over-accent`；Windows 端按钮 `occlude + window_control_area`、不挂 `on_mouse_down`，非 Windows 仍 `on_click` | 参考图实测窗口图标纯白 #FFFFFF、按钮 47×40 全高；GPUI Windows 命中从 `window_control_hitboxes` 正序取第一个命中，按钮嵌在 `#bar` Drag hitbox 内必须先 `occlude`；`handle_nc_mouse_down_msg` 遇 `stop_propagation` 会提前返回 `Some(0)` 导致 `nc_button_pressed` 不写入，三键完全失效 |
| 2026-12-18 | 不新增 `DockArea::refresh_panels`；keyide `locator::reveal/hide` 只 `cx.notify()`，新增首帧重绘无头回归 | 评审要求真实 app 出现一帧延迟才保留 1.0 公开 API；实测 keyide 隐藏/恢复拆分面板首帧即可重绘、全量测试通过，无法复现可见延迟；撤回 PR #4856（保留分支历史），gpui-kit 当时退回 PR #4852 的 8c959574；随后 #4852 合并并同步 main 至 f75c04d7 |
| 2026-12-18 | 同步 gpui-kit 上游 main 至 `f75c04d7`（PR #4852 已合入 `6ae4b255`）；keyide 继续同仓 path 依赖；PR #4856 关闭后不再引用 `refresh_panels` | PR #4852 获 huacnlee/madcodelife APPROVED 且全 CI 通过后合并；本地 main fast-forward；keyide fmt/clippy/check/test 全绿 **平台 151 + 根包 286 = 437 passed** |
| 2026-12-19 | PLG-0：平台新增 `contract`/`runtime`/`version.rs` 与 `application/assembly.rs`，服务公共签名改收中性 `&Runtime`，正式依赖移除 `gpui-kit`；`keyide-ui` 增 `GpuiRuntime`/`TaskServiceGpuiExt`，产品经 `Application::with_runtime` 注入；边界检查测试化 | GPUI 依赖只留在 `keyide-ui` 与平台 dev-dependency 单测夹具，平台公共 API 稳定可测；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 412 + 平台 360 + 进程集成 3 = 775 passed**（5 ignored） |
| 2026-12-19 | PLG-1：`plugin` 拆为 descriptor/catalog/context/scope/mod，`PluginCatalog` 统一内置/运行时解析；`PluginContext` 去裸 Application、`PluginScope` 管清理；`ContributionPipeline` + 六类 sink（Command/Settings/Language/FileType/Syntax/DebugAdapter）统一校验/应用/owner 回滚，运行时 withdraw 与 `language_pack` 改走流水线；`SyntaxRegistry` 服务化并由索引/编辑器持有克隆句柄 | 目录/流水线/owner 清理可执行可测试，运行时插件依赖内置 `core` 可解析；静态语言包可撤回/重装并清理语法/语言/文件类型/扩展点；旧 `SyntaxEngine` 仅兼容 facade；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 414 + 平台 368 + 进程集成 3 = 785 passed**（5 ignored） |
| 2026-12-19 | PLG-2：清单/API v2（`contributes` 静态贡献 + `activation` 规则 + 结构化 `RuntimePermissionGrant`/`PermissionConstraints`），v1 精确兼容；`PluginCatalog::resolve_supported` 多 API；服务物化静态贡献/握手对账/动态回滚后重新物化静态、设置页合并同 owner；`HostSandboxPolicy` 约束裁决 + 宿主最小环境/显式 cwd；产品 `ActivationHook` 按启动/命令/语言/工作区触发、命令握手冲刷、自动触发失败退避、禁用撤回/启用恢复静态；夹具 v2 模式与设置插件页静态/激活/重试元数据 | v2 无 onStartup 不启动进程且静态贡献可见可测；真实夹具进程集成覆盖命令首次激活、握手对账、结构化权限越权拒绝不影响健康、最小环境/cwd、崩溃静态保留与重试、语言/工作区/启动触发与退避；v1 既有测试语义不变；进程隔离口径如实标注非强沙箱；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 416 + 平台 372 + 进程集成 3 = 791 passed**（5 ignored） |
| 2026-12-19 | PLG-3：平台/UI 中性收口（运行模板去 `"python"`、DAP `DebugClientInfo` 可注入且默认中性、stderr 去品牌、去 CLion/IntelliJ 注释）；平台 `diff::VcsRevisionContentSource` 抽出；产品新增 `product_conventions.rs`，`platform` 单元自包含 GDB+命令测试 runner/provider（删 `test_runtime/command.rs`），所有静态插件直接走平台公共契约/EP、去 `crate::plugin`/`crate::debug`/`crate::test_runtime`/`crate::diff` 等内部引用；`boundary_tests.rs` 扩展扫描产品静态插件/UI 模块边界与注入自测；`minimal` 组合测试扩断言无 GDB/测试 runner/VCS/CMake 贡献且核心能力保留 | 插件间互相引用与 UI 直接引用具体插件被架构测试拦下；`minimal` 真实组合运行且核心编辑区/文件树/命令/设置/语言包/通知不回退；平台/UI 无产品品牌/生态默认硬编码；默认 CLion 外观/资产/功能不回退；物理拆 crate/feature 按收益留后续；门禁全绿 **根包 416 + 平台 374 + 进程集成 3 = 793 passed**（5 ignored） |
| 2026-12-19 | PSI-1：参考 IntelliJ Community PSI 分层，平台新增 `language/psi`（不可变 arena `PsiFile`/`PsiNode`/`PsiSymbol`/`PsiDiagnostic`/`PsiElementRef`、`PsiLanguageProvider`/owner 覆盖 `PsiProviderRegistry`、Project 级 `PsiService` 版本化 LRU 缓存/`parse_uncached`/失效/取消、`ContributionKind::Psi`+`PsiSink`）；产品 `src/language/psi.rs` Tree-sitter provider 由 Rust/C/C++ CST 生成 PSI 与 `SyntaxSnapshot` 桥并随语言包 owner `core` 贡献/撤回；`EditorSession` 后台解析优先 PSI 并回退旧语法，`IndexService::with_psi` 优先消费 PSI symbols，Structure 经兼容桥不回退；调研确定 Helix/nvim-treesitter 查询移植与许可证策略 | 平台 PSI 模块无 tree_sitter/lsp_types/GPUI 依赖；PSI provider 仅静态经流水线注册，撤回后缓存不可见；Rust/C/C++ 大纲/高亮/折叠/索引符号与既有测试保持；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 420 + 平台 379 + 进程集成 3 = 802 passed**（5 ignored） |
| 2026-12-19 | PSI-2：平台新增语义 DTO（`PsiScope`/`PsiLocalDefinition`/`PsiLocalReference`/`PsiTarget`/`PsiResolveResult`/`PsiReferenceMatch`/`PsiRenamePlan`）、窄能力 trait（Symbol/Resolve/Reference/Rename/Stub）、`PsiStubTree`/`PsiStubIndex`/`PsiStamps` 与 overlay/source reader；`PsiService` 增 `definition_at`/`references_at`/`prepare_rename_at`/`rename_at`（局部作用域遮蔽 + 跨文件 Stub 回退 + poly variant/soft/取消）与 LightStubBuilder 入口；产品移植 nvim-treesitter Rust/C/C++ locals 查询（Apache-2.0 SPDX/来源声明 + `THIRD_PARTY_NOTICES.md`），provider `stub_tree` 直接 tags 查询并校验新名；`IndexService` 符号索引改消费 `refresh_stubs_from_text` 并清理移除文件，`providers.rs` 定义跳转 LSP 优先/失败或空回退 PSI，`EditorSession` 重命名/文档高亮无 LSP 回退 PSI 并复用 `apply_workspace_edit` 跨文件落盘 | 局部作用域遮蔽、跨文件定义/引用/重命名、Stub 失效/清理、LightStubBuilder 不触发完整 parse 均有平台契约与产品集成测试；LSP 优先/失败回退/空结果回退与纯 PSI provider 均有测试；语言包撤回/重装与 Structure/索引符号保持；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 426 + 平台 383 + 进程集成 3 = 812 passed**（5 ignored） |
| 2026-12-19 | PSI-3：产品新增 `language/router.rs` `LanguageFeatureRouter`（能力矩阵、`Routed`/`RouteMeta`/`FeatureStamp` 来源与版本戳、`run_lsp_request` 超时竞速、定义/引用/文档高亮/重命名 LSP 优先+PSI 回退、`psi_file_diagnostics`/`merge_diagnostics` LSP 优先去重）；`futures` 直接依赖登记 notice；`providers.rs` 定义跳转改 `RoutedDefinitionProvider`，`EditorSession` 高亮/重命名统一 router、维护 LSP/PSI/合并诊断并即时显示 PSI 语法错误、`RenamePromptView.source`；`LanguageRuntime` 停服/失败清 LSP 保留 PSI；新增真实 `dock/problems.rs` 面板显示来源并点击跳转；`platform` 工具窗提示更新 | 能力矩阵与 LSP 优先/失败/空/超时回退、纯 PSI/provider 路由、结果来源与文档/provider/index 版本戳均有 router 契约测试；诊断同范围/消息去重 LSP 优先与来源保留、LSP 清空/停服保留 PSI 有 EditorSession/Runtime/Problems 集成测试；文档高亮/重命名既有 LSP 行为与无 LSP 本地基线不回退；默认 CLion 外观/资产/功能不回退；门禁全绿 **根包 433 + 平台 383 + 进程集成 3 = 819 passed**（5 ignored） |
| 2026-12-19 | PSI-4：平台新增 `language/psi/view.rs`（`PsiInjectionRegion`/`PsiInjectedFile`/`PsiFileView`/`PsiFileViewProvider` 偏移与范围映射、`aggregate_syntax` 高亮/折叠/注入大纲 `[language]` 标记、注入诊断映射、注入校验/上限/深度 1 与 `view_is_current`）；`PsiInjectionProvider` 纳入 provider 窄能力，`register_owned_batch`+PsiSink 批次支持同 owner 多 provider；`PsiDocument.view`、PsiService 视图构建/聚合快照/注入 provider revision 缓存校验/`file_view`、`PsiStub.source_language`+`from_file_view` 合并注入 stub；产品新增 `language/markdown_psi.rs`（CommonMark 围栏/别名/未闭合、标题大纲/围栏折叠、`markdown.fenced_code` 注入），Markdown 描述符补 syntax，`psi_view_diagnostics`/EditorSession 消费注入诊断，Structure 显示 `[rust]` 并点击映射宿主，IndexService 符号搜索命中 Markdown 内 Rust 符号 | 平台视图契约测试覆盖局部↔宿主映射/容器内容命中/非法注入过滤/高亮折叠大纲诊断聚合/注入 stub/源码来源标记，以及注入 provider revision/撤回、宿主 revision 与 remove_file 缓存失效清理；产品 Markdown 单测、language_pack 混合文档集成（未知语言跳过、聚合高亮/折叠/大纲/诊断、Stub/IndexService 搜索）与 Structure 面板注入大纲点击测试；无注入文档行为与既有路由/诊断/索引/语言包撤回重装不回退；注入只读展示/导航；门禁全绿 **根包 436 + 平台 385 + 进程集成 3 = 824 passed**（5 ignored） |
| 2026-12-19 | UIF-0：按 `docs/2026-12-19-ui-framework-intellij-plan.md` 建立 UI 框架基线与照搬清单；新增 `crates/keyide-ui/src/boundary_tests.rs`（产品/生态/根包引用、gpui-kit 优先/直接 gpui 仅已登记 `gpui_ext/` 白名单、资产/`std::fs`、Cargo 依赖方向、注入违规自测、根包生产源码无直接 gpui）；`crates/keyide-platform/src/ui/mod.rs` 文档骨架（`lib.rs` 导出 `pub mod ui;`）、`keyide-ui/src/lib.rs` 模块骨架文档、`keyide-ui/src/gpui_ext/mod.rs` 隔离层骨架；落盘 `docs/2026-12-19-ui-framework-parity-checklist.md`（命名/API/impl 规则、现状→目标归属、全部 parity 行）与 `docs/2026-12-19-ui-framework-uif0-baseline.md`（测试/视觉/几何基线） | 工具链铁律可执行：`keyide-ui` 默认只用 gpui-kit，`REGISTERED_GPUI_EXT_FILES` 当前为空，未登记直接 `gpui` 即红；平台正式依赖无 gpui/gpui-kit，根包不直接依赖 gpui；IntelliJ UI 机制/EP 全部登记状态与切片，CLion/minimal 外观/资产/既有测试不回退；门禁全绿 **根包 436 + 平台 385 + 进程集成 3 + keyide-ui 6 = 830 passed**（5 ignored） |
| 2026-12-19 | UIF-1：平台新增 `ui::data`（DataKey/DataSink/DataSnapshot/DataProvider/DataContext/UiDataProvider/UiDataRule/`keyide.uiDataRule` EP/常用 keys/懒值与显式空值）与 `ui::action`（AnAction/ActionGroup/DefaultActionGroup/Presentation/AnActionEvent/ActionUpdateThread/ActionManager/ActionToolbar/ActionPopupMenu/ActionPlaces/ActionPromoter/AnActionWrapper/ShortcutSet/ActionContribution/ActionGroupContribution/AddToGroup/`keyide.action`/`keyide.actionGroup`/`keyide.actionPromoter` EP + `ContributionPipeline` Action sink）；`keyide-ui` 新增 `data`/`context`/`actions`（SimpleDataContext/CustomizedDataContext/DataManager/UiContext、ActionManagerImpl 组树/呈现/readiness 门禁/add-to-group 锚点、ActionToolbarImpl/ActionPopupMenuImpl/ActionPromoterImpl、ActionUpdateSession+SendDataContext 后台更新/代际丢弃/取消、LegacyCommandAction/DeclarativeAction、carriers menu_bar/popup 投影）；产品根 `ActionRegistry` 持 `ActionManagerImpl`，`present` 经 `UiContext` 计算，CLion 目录 DTO 注册到 ACTION_EP/ACTION_GROUP_EP，菜单/弹出项投影改走 keyide-ui carriers，Workspace 30+ 动作处理器拆到 `workspace_action_handlers.rs` | 同一 action id 在多载体 presentation 一致；后台更新/旧代际丢弃/取消有 gpui-kit 测试；Action DTO 经流水线应用/校验/按 owner 撤回；CLion 动作表 42/装配 57/12 组/占位灰显/键位/命令面板既有测试保持；`keyide-ui` 边界测试保持全绿；门禁全绿 **根包 437 + 平台 397 + 进程集成 3 + keyide-ui 22 = 859 passed**（5 ignored） |
| 2026-12-19 | UIF-2：平台新增 `ui::theme`（ThemeTokenMetadata/TokenKind/TokenScope/IconDescriptor/IconSource/`keyide.themeTokenMetadata`/`keyide.iconDescriptor` EP）与 `ui::dialog`（ValidationInfo/Modality），`ThemePackage`/`IconThemePackage` 扩 parent/version/metadata/descriptors；`keyide-ui` 新增 `design`（UITheme/LafManager 父子继承+监听/失败、UIThemeProviderListManager、ThemeMetadataRegistry、UiColor/NamedColor/ColorUtil/UiUtil、UiMetrics/UiScale/UiValue/UiInsets/UiBorders/CurrentTheme、IconRegistry/IconLoader/IconPathPatcher/SvgColorPatcher/AllIcons、EditorColorsScheme/EditorColorsManager）、`components`（UiComponentStyle + 21 个 Ui* 薄封装 + FormBuilder/UiDsl/ComponentValidator/DialogValidation）、`dialogs`（DialogWrapper/DialogWrapperPeer/DialogPanel/Messages/AlertSpec）、`popups`（JBPopupFactory/ListPopup/PopupChooserBuilder/Balloon）；产品 `theme::ui_theme`/`ui_theme_metadata`/`ui_component_style`/`ui_icon_registry` 适配 CLion 主题与图标表并注册元数据 EP，插件设置页迁 `FormBuilder`/组件，`DialogRuntime` 迁 `Messages::present_alert` | 主题元数据覆盖/废弃检测/父子继承/监听/失败清单、图标深色变体/patch/SVG 颜色、组件无障碍/测试 id/表单校验、DialogWrapper 校验/OK/Cancel/错误文本/取消、ListPopup 禁用项/选择器/balloon 均有测试；插件设置页 schema 字段编辑/应用/重置与 DialogService 集成测试保持；CLion 默认主题/资产/外观不回退；`keyide-ui` 边界测试保持全绿；门禁全绿 **根包 440 + 平台 399 + 进程集成 3 + keyide-ui 42 = 884 passed**（5 ignored） |
