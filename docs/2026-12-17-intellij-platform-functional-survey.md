# IntelliJ Platform 功能调查与 keyide 现状对比

日期：2026-12-17
状态：调查报告（2026-12-17 结论已写入 `PLAN.md` §1 并定案；调查时未改代码）
范围：功能性调查。回答「IntelliJ Platform 作为 IDE 基础设施实现了哪些功能」以及「keyide 现在有什么、差什么」；不展开逐 API 移植设计。

## 0. 结论摘要

- **IntelliJ Platform 不是「一个功能很多的 IDE」，而是「用来组装 IDE 的应用平台 + 插件宿主」**。官方文档定位是 *not a product in and of itself*：它提供应用/工程宿主、插件与扩展点机制、VFS、文档与编辑器、PSI/语言框架、索引、工程模型、构建系统导入 API、运行/调试框架、VCS API、动作/键位/工具窗口/设置/主题等 UI 基础设施；具体语言（Java/Kotlin/C++/Go/Rust…）、构建系统（CMake/Gradle/Maven）、VCS（Git/SVN…）和调试器由插件提供，产品只是「平台 + 一组插件 + 主题/品牌/布局」的组合。
- **keyide 目前是一个高保真 CLion 外壳纵向切片，不是一个平台**。全仓 `src/` 约 12,013 行 Rust、39 个文件、189 项单测；十块面板中 8 块是占位面板，Project 是静态演示树，Editor 是 17 行静态样文；标题栏里的工程名/分支/profile/运行配置是常量，运行/构建/调试按钮只是外观。
- **已经具备「平台形状」的只有四处种子**：JSON 主题令牌系统、gpui-kit 停靠区 + 工具窗口 + 布局持久化、动作注册/菜单树/键位/命令面板、编译期插件注册缝（只有「工具窗口」一种扩展点）。它们方向对，但都偏 CLion 产品外壳，离通用基础设施还有距离。
- **按本文 13 个功能域对照：4 个有雏形或部分实现，9 个未起步，没有一个域达到平台级完备度。** 最关键的空白不是「少几个控件」，而是：
  1. 没有真正的 Application / Project 实体与生命周期；
  2. 没有通用的扩展点 / 服务 / 消息总线 / 插件运行时（现在只有编译期 `Plugin` trait 的一个工具窗口扩展点）；
  3. 没有数据模型栈（VFS → Document/Editor → Project/Module → Language/Index），所以绝大多数功能只能是静态占位；
  4. 没有通用设置存储、凭据、后台任务/进度/取消与降级态（dumb mode 对应物）；
  5. 产品细节（CLion 常量、文案、主题语义、图标资产、布局）硬编码在核心里，核心不是中立的。

## 1. 调查方法与证据边界

| 项 | 内容 |
| --- | --- |
| IntelliJ 侧一手来源 | 本机 `_ref/intellij-community`（稀疏检出 `platform/` + `images/` + `resources/`，HEAD `7f5226889`）；`platform/` 下 **192 个模块、约 34,998 个 Kotlin/Java 文件** |
| IntelliJ 侧官方说明 | IntelliJ Platform Plugin SDK：The IntelliJ Platform、Extensions 等页（2026-12-17 访问；页面标注更新于 2026-11-25）。文档给出「平台本身不是产品」「1700+ 扩展点（平台 + 随IDE捆绑插件）」「产品 = 平台 + 插件集合」等定位 |
| keyide 侧来源 | `programs/keyide/src/`（12,013 行）、`PLAN.md`、`CONVENTIONS.md`、`docs/2026-12-15-plugin-architecture-design.md`、`docs/2026-12-16-m5-action-layer-design.md`、最新提交 `7a90cca` |
| 统计口径 | IntelliJ 模块文件数含测试代码，用于量级参考而非精确工时；keyide 行数为当前 `src/` Rust 源码（不含测试产物） |
| 已知盲区 | 本机 clone 只检出 `platform/`，**不含** Java/Kotlin/C++ 等语言插件、CMake/Gradle、Git 等 bundled plugins 的实现源码。所以语言/构建/VCS 的「插件如何实现」只看平台侧 API 与官方文档，不在本次调查里拆插件源码。本文只做功能调查，不做许可或代码搬运判断 |

## 2. IntelliJ Platform 功能地图

先给一张总图。下表里「层」是本文为方便对比做的归纳，不是 JetBrains 官方分层：

| 层 | 域 | 一句话职责 |
| --- | --- | --- |
| 内核层 | D1 应用宿主与生命周期 / D2 插件与扩展点 / D3 配置与持久化 / D4 线程、进度与降级 | 让平台和插件「能安全地启动、装配、扩展、存状态、做慢活」 |
| 数据层 | D5 VFS / D6 文档与编辑器 / D7 语言与 PSI / D8 索引与搜索 / D9 工程模型与构建导入 | 让 IDE 有统一的「文件—文档—语法—工程」模型 |
| 能力层 | D10 运行/调试/测试 / D11 VCS 与差异合并 / D13 终端、LSP、远程、诊断等 | 标准 IDE 功能的通用 API 与框架，具体实现多由插件提供 |
| 表现层 | D12 UI 框架与交互层 | 动作、键位、菜单、工具窗口、对话框、设置页、主题/图标、编辑器 UI |

### D1 应用宿主与运行时内核

**职责**：承载整个应用，管理工程打开/关闭、服务生命周期、跨模块通信和基础运行环境。

**平台做了什么**：

- **Application / Project 实体与生命周期**：`Application` / `ApplicationManager` 管应用级状态；`Project` / `ProjectManager` 管工程实体、打开/关闭/重载；支持多工程、多窗口（每个工程可对应 Frame）。
- **组件 / 服务容器（DI）**：`ComponentManager`、`Service`、`ServiceManager`、`@Service`；服务分应用级（application）、工程级（project）、模块级（module），按需懒加载，通过构造器/`getService` 获取；`extensions` 模块保留旧式组件模型。
- **生命周期树**：`Disposable` / `Disposer`，子对象挂到父对象（应用、工程、服务、窗口），父释放时级联释放；订阅、监听、后台任务都靠它收尾。
- **消息总线**：`MessageBus` + `Topic`，应用级/工程级发布订阅；插件可在 `plugin.xml` 声明 listener 订阅 topic，无需知道发布者。
- **运行环境基础**：`PathManager` 等路径服务、`ApplicationInfo`、`Logger`、`ModalityState`、异常/崩溃处理、应用级只读/可写约束等。

**证据**：`platform/core-api/.../openapi/application/Application.java`、`ApplicationManager.java`；`core-api/.../openapi/project/Project.java`；`projectModel-api/.../openapi/project/ProjectManager.java`；`extensions/.../openapi/components/ComponentManager.java`；`core-api/.../openapi/components/Service.java`、`ServiceManager.java`；`util/.../openapi/Disposer.java`；`extensions/.../util/messages/Topic.java`。

### D2 插件系统与扩展点

**职责**：让平台功能可拆分、可组合、可被第三方扩展；这是「JetBrains 所有 IDE 都在同一个平台上建起来」的机制核心。

**平台做了什么**：

- **声明式插件描述符 `plugin.xml`**：`id`/`name`/`version`/`vendor`/`idea-version(since/until-build)`/`depends`（含 optional、config-file）/`incompatible-with`/content modules / `<extensions>` / `<extensionPoints>` / `<actions>` / `<applicationListeners>`/`<projectListeners>` / 服务声明 / 资源包等。见 `pluginSystem/parser/.../PluginXmlConst.kt` 的完整元素表。
- **插件发现与生命周期**：`PluginManagerCore`（bundled 插件、插件目录、插件 XML 路径、兼容性检查、启用/禁用状态）、`PluginSet`、`DisabledPluginsState`；支持动态插件（安装/更新/卸载不重启）与 `DynamicPluginListener`；支持插件间依赖、可选依赖与 PCI（content modules）。
- **隔离**：每个插件一个 `PluginClassLoader`（`core-impl/.../ide/plugins/cl/PluginClassLoader.kt`）。
- **扩展点（Extension Point, EP）模型**：EP 分 `interface` 型与 `beanClass` 型；支持 application/project/module area、`order`/`id`（排序）、动态扩展点；扩展对象应无状态，由服务承载状态。官方文档称平台 + 捆绑插件提供 **1700+ 扩展点**。
- **插件如何扩展平台**：工具窗口（`com.intellij.toolWindow`）、设置页（`applicationConfigurable`/`projectConfigurable`）、动作、语言支持、运行配置、VCS、构建系统…全部走扩展点或 service EP。
- **插件管理**：`pluginManager` 模块提供安装/更新/卸载的 API 与 UI 后端；插件仓库/市场是分发层。
- **产品即插件组合**：官方文档明确「IntelliJ 平台的功能大量以可插拔插件实现，产品只需声明包含哪些插件」。CLion、IDEA、PyCharm、RustRover 等就是不同的插件集合 + 产品配置/主题。

**证据**：`platform/pluginSystem/parser/impl/.../PluginXmlConst.kt`；`pluginSystem/parser/impl/.../PluginDescriptorBuilderImpl.kt`；`core-impl/.../ide/plugins/PluginManagerCore.kt`、`PluginSet.kt`、`DisabledPluginsState.kt`、`cl/PluginClassLoader.kt`；`extensions/.../openapi/extensions/ExtensionPointName.kt`、`PluginDescriptor.java`、`ExtensionsArea.kt`；`core-api/.../ide/plugins/DynamicPluginListener.kt`；官方文档 `plugin-extensions.html`。

### D3 配置、持久化与凭据

**职责**：让平台和插件把应用级/工程级状态可靠落盘、迁移、导入导出，并安全保存敏感信息。

**平台做了什么**：

- **状态组件**：`PersistentStateComponent<T>` + `@State`/`@Storage`，组件状态由平台自动加载/保存，支持按应用/工程/模块存储；`XmlSerializer` 负责对象 ↔ XML。
- **多层存储**：`configuration-store-impl`（`ApplicationStoreImpl`、`ProjectStoreImpl`、`ModuleStoreImpl`、`StateStorageManagerImpl`、`FileBasedStorage`、`DirectoryBasedStorage`、默认值/重置/导入导出等）；`settings.v2` 是新的分层设置模型（多 provider、覆盖层、迁移、模板/槽位、缓存与广播，测试覆盖很细）。
- **键值属性**：`PropertiesComponent` 存应用/工程级小配置；路径宏/存储宏、`PathManager` 管配置目录、系统目录、插件目录、日志目录。
- **设置界面框架**：`Configurable`（设置项接口）、`SettingsEditor`、`applicationConfigurable` / `projectConfigurable` 扩展点，构成 Settings 对话框的页树。
- **凭据**：`CredentialStore`（`platform/credential-store`）与 `PasswordSafe`（系统密钥链/加密存储）。
- **同步/导入导出**：`settings-sync-core`、导入导出/默认设置恢复动作。

**证据**：`projectModel-api/.../openapi/components/PersistentStateComponent.java`；`configuration-store-impl/src/{ApplicationStoreImpl,ProjectStoreImpl,ModuleStoreImpl,StateStorageManagerImpl,ImportSettingsAction,ExportSettingsAction}.kt`；`settings.v2/`（173 个文件）；`core-api/.../ide/util/PropertiesComponent.java`；`ide-core/.../openapi/options/Configurable.java`；`credential-store/.../CredentialStore.kt`、`ide/passwordSafe/PasswordSafe.kt`。

### D4 线程、进度与降级

**职责**：把耗时的解析/索引/IO 放到后台，同时保证 UI 流畅、模型访问一致、可取消、可显示进度，并在索引未完成时安全降级。

**平台做了什么**：

- **线程模型**：EDT（UI 线程）与后台线程池；`Application.invokeLater` / `ModalityState` 控制回 UI 线程的时机。
- **读写模型锁**：`ReadAction` / `WriteAction` 保护 PSI、VFS 等模型访问；`NonBlockingReadAction` 支持可取消、可链式、智能模式等待的异步只读任务。
- **进度与取消**：`ProgressManager`、`Task`（含 `Task.Backgroundable`）、`ProgressIndicator`、`ProcessCanceledException`；长任务带进度、可取消、可进后台队列。
- **降级态（Dumb Mode）**：`DumbService` / `DumbModeTask` / `IndexNotReadyException`。索引更新期间进入 dumb mode，只允许 `DumbAware` 功能，索引完成后恢复「smart mode」。
- **诊断**：卡顿冻结检测（freeze detector）、`TransactionGuard` 等诊断设施；协程（结构化并发）已是平台内部重要实现方式。

**证据**：`core-api/.../openapi/application/{ReadAction,WriteAction}.java`；`core-api/.../openapi/progress/{ProgressManager,Task}.java`；`core-api/.../openapi/project/DumbService.kt`（类注释直接说明 dumb mode 语义）；`platform-impl/.../openapi/project/DumbServiceImpl.kt`。

### D5 VFS 虚拟文件系统

**职责**：用统一抽象表示「本地文件、压缩包内文件、内存文件、远程文件、VCS 历史版本…」，屏蔽真实文件系统差异，并负责刷新与事件。

**平台做了什么**：

- `VirtualFile` / `VirtualFileSystem` / `VirtualFileManager`；可插件化文件系统（`LocalFileSystem`、jar/zip、内存、远程等）；`StandardFileSystems` 暴露常用实例。
- **缓存与层次**：VFS 按需构建父子目录缓存；`VirtualFilePointer`（含 `VirtualFilePointerManager`）保存跨刷新稳定的文件引用。
- **刷新与事件**：`VirtualFileListener`、`BulkFileListener`、`AsyncFileListener`、`VirtualFileManagerListener`；文件系统 watcher 或显式 refresh 触发增量更新；支持异步刷新与只读状态。
- **周边**：`FileTypeManager`/`FileType` 判定文件类型；`FileDocumentManager` 连接 VFS 文件与 `Document`；`ProjectLocator` 从 `VirtualFile` 反查所属工程；`SavingRequestor` 标记正在保存。
- VFS 是应用级（同一文件在多个工程共享同一个 `VirtualFile`），PSI 才是工程级。

**证据**：`core-api/.../openapi/vfs/{VirtualFile,VirtualFileSystem,VirtualFileManager}.java`、`vfs/newvfs/BulkFileListener.java`、`vfs/VirtualFileListener.java`、`vfs/pointers/`；`analysis-api/.../openapi/vfs/LocalFileSystem.java`；`vfs-impl/`（144 个文件）；`core-api/.../openapi/fileEditor/FileDocumentManager.java`。

### D6 文档与编辑器基础设施

**职责**：把文件内容变成可编辑的文本模型，并把文本模型接到编辑器 UI、撤销/重做、高亮、折叠、补全、保存等设施上。

**平台做了什么**：

- **文本模型 `Document`**：文本缓冲、换行符、只读片段、文档监听（`DocumentListener`）、修改事件；`CommandProcessor` / `UndoManager` 管可撤销命令与撤销/重做栈；`PsiDocumentManager` 同步 PSI 与 Document。
- **文档与文件桥**：`FileDocumentManager` 负责按 `VirtualFile` 取/存 Document、保存全部、重载；`SavingRequestor` 标记保存中。
- **编辑器对象**：`Editor` / `EditorFactory`（每文件可有多个 Editor）、`CaretModel`、`SelectionModel`、`ScrollingModel`、`FoldingModel`、`MarkupModel` + `RangeHighlighter`、`InlayModel`（inlay hint/block）、`EditorColorsScheme`；`EditorEventMulticaster` 广播编辑器事件。
- **编辑器 UI**：`FileEditorManager` / `FileEditor` 管标签页、分屏、文件切换；gutter/行号、语法高亮（`SyntaxHighlighter`）、代码折叠、括号匹配、自动缩进、注释切换、实时模板、补全弹窗、查找替换、面包屑等；编辑器动作走 Action 系统。
- **分析接入**：`DaemonCodeAnalyzer` 调度后台检查/高亮；`CompletionContributor` 提供补全；`Inspection`/Annotator 提供诊断与标注。
- 这些是「基础设施」：具体语言的语法着色规则、折叠规则、补全逻辑由语言插件注册。

**证据**：`core-api/.../openapi/editor/Document.java`、`command/CommandProcessor.java`、`editor/event/`、`editor/markup/`；`editor-ui-api/.../openapi/editor/{Editor,EditorFactory,CaretModel,SelectionModel,InlayModel}.java`；`analysis-api/.../openapi/fileEditor/FileEditorManager.kt`；`core-api/.../openapi/fileEditor/FileDocumentManager.java`；`foldings/.../CodeFoldingManager.java`；`analysis-api/.../codeInsight/completion/CompletionContributor.java`、`daemon/DaemonCodeAnalyzer.java`。

### D7 语言支持框架与 PSI

**职责**：为任意编程语言提供统一的词法/语法/语义模型，是补全、导航、检查、重构、高亮、查找用法的共同基础。这是 IntelliJ Platform 最具分量的部分。

**平台做了什么**：

- **语言注册**：`Language`、`FileType`、`LanguageFileViewProviders` / `FileViewProvider`（一文件多语言视图）、`LanguageSubstitutor`。
- **解析基础设施**：`ParserDefinition`、`Lexer`、`PsiBuilder`、`TokenType`、`ASTNode`、语法树遍历/访问者；`PsiFileFactory` 创建内存文件。
- **PSI 元素模型**：`PsiElement`、`PsiFile`、`PsiDirectory`、`PsiNamedElement`、`PsiManager`；PSI 与 Document 双向同步（`PsiDocumentManager`），`PsiTreeChangeListener` 监听 PSI 树变化。
- **引用与解析**：`PsiReference`、`PsiReferenceContributor`/`PsiReferenceProvider`、`PsiPolyVariantReference`、`ResolveResult`、`ResolveState`、`SmartPsiElementPointer`；作用域与可见性由语言插件实现。
- **Stub 与索引衔接**：`StubBuilder`、`StubBasedPsiElement`、`StubIndex`（不建完整 PSI 也能索引符号）。
- **语言特性扩展点**：语法高亮、Annotator、Inspection、快速修复/Intention、CompletionContributor、FindUsagesProvider、GotoDeclarationHandler、DocumentationProvider、Rename/Refactoring、CodeStyle/Formatter、FoldingBuilder、StructureView、Breadcrumbs、ParameterInfo、LiveTemplate 上下文等，全部通过 EP 由语言插件提供。
- **语言注入**：`PsiLanguageInjectionHost`（如字符串里嵌 SQL/HTML）。

**证据**：`core-api/src/com/intellij/psi/`（约 115 项接口/类）、`core-api/src/com/intellij/lang/`（`Language.java`、`ParserDefinition.java`、`PsiBuilder.java`）、`core-api/src/com/intellij/lexer/`；`lang-api/`、`lang-impl/`（4,299 个文件）、`analysis-api/`、`analysis-impl/`、`syntax/`、`completion/`、`inspect/`、`code-style-api/`、`refactoring/`、`foldings/`。

### D8 索引、搜索与导航

**职责**：在大型工程里不必每次全量解析也能快速定位文件、符号、引用、文本；为搜索/跳转/查找用法/问题面板提供数据。

**平台做了什么**：

- **文件级索引**：`FileBasedIndex`、`FileBasedIndexExtension`、`ScalarIndexExtension`、`CompositeDataIndexer`、`IdIndex`、`IndexableSetContributor`、`FileIndexDependencies`、`GlobalIndexFilter`。
- **Stub 索引**：`StubIndex`（基于 PSI stub，避免构建完整 AST）。
- **索引引擎**：`indexing-impl` 实现（`FileBasedIndexImpl`、`StubIndexImpl`）负责扫描、持久化索引、增量更新、重建、索引状态；与 DumbService 配合在索引未就绪时降级。
- **缓存**：`CacheManager`、`CachedValuesManager`/`CachedValue`、基于修改追踪器的失效机制。
- **搜索范围**：`GlobalSearchScope` / `ProjectScope` 等定义可见范围。
- **建立在索引/PSI 上的功能**：Search Everywhere（`SearchEverywhereContributor` 扩展点）、Find in Files、Go to Class/File/Symbol/Line、Find Usages + Usage View、Call Hierarchy、Structure View、Problems View、TODO、Bookmarks、Recent Files、Navigation Bar、Project View。

**证据**：`indexing-api/src/com/intellij/util/indexing/{FileBasedIndex,FileBasedIndexExtension,CompositeDataIndexer}.java`；`indexing-api/.../psi/stubs/StubIndex.java`；`indexing-impl/.../{FileBasedIndexImpl,StubIndexImpl}`；`searchEverywhere/`、`polySymbols/`、`scopes/`、`usageView/`、`structure-view-impl/`、`problemsView/`、`todo/`、`bookmarks/`、`recentFiles/`、`navbar/`、`projectView/`；`indexing-api/.../psi/impl/cache/CacheManager.java`。

### D9 工程模型与构建系统导入

**职责**：描述「一个工程由哪些模块/源码根/依赖库/SDK 组成」，并让外部构建系统（CMake/Gradle/Maven…）把其模型导入成这套工程模型。

**平台做了什么**：

- **工程 / 模块**：`Project`（工程级服务、配置、VFS 根）、`Module` / `ModuleManager`；模块是编译/依赖单位。
- **根与内容**：`ModuleRootManager`、`ContentEntry`（内容根）、`SourceFolder`（源码根，带包前缀/测试标记）、`ExcludeFolder`（排除目录）；`ProjectFileIndex` / `ModuleFileIndex` 反查文件所属模块与根。
- **依赖与类路径**：`OrderEntry` 体系（`ModuleOrderEntry`、`LibraryOrderEntry`、`JdkOrderEntry`、`ModuleSourceOrderEntry`）、`OrderEnumerator`、依赖作用域（`DependencyScope`）；`Library` / `LibraryTable`（工程库/全局库）；`Sdk` / `SdkTypeId` / `ProjectJdkTable`。
- **Facet**：`Facet` / `FacetManager` / `FacetType`（框架支持，如 Web/Spring 等给模块附加配置）。
- **项目配置存储**：工程/模块配置（`.idea`、`.ipr`/`.iml` 或新存储）由配置存储与 `WorkspaceModel` 管理。
- **构建系统导入 API**：`external-system-api`（`ExternalProjectSystem`、`ProjectData`、数据节点、导入构建器）把 Gradle/Maven/CMake 的外部模型转成工程模型；`external-system-impl` 管解析/同步/UI；`buildView`、`projectImport` 提供导入与构建视图；平台本身不实现 CMake/Gradle，具体由插件做。
- **项目视图**：Project View 树、目录/包/模块视图都由工程模型 + VFS 派生。

**证据**：`core-api/.../openapi/module/Module.java`；`projectModel-api/.../openapi/{module,roots,projectRoots,roots/libraries}`（`ModuleManager.kt`、`ModuleRootManager.java`、`SourceFolder.java`、`OrderEntry.java`、`Library.java`、`ProjectRootManager.java`、`ProjectFileIndex.java`、`Sdk.java`）；`lang-core/.../facet/{Facet,FacetManager}.java`；`external-system-api/.../model/project/ProjectData.java`；`workspace/`（928 个文件）；`projectView/`。

### D10 运行、调试与测试

**职责**：定义「怎么运行/调试一个工程」的通用框架，把语言/工具链插件的具体命令、进程、调试协议接进统一 UI。

**平台做了什么**：

- **运行配置**：`ConfigurationType`（配置类型）、`ConfigurationFactory`（模板/实例创建）、`RunConfiguration`（持久化的配置数据）、`RunnerAndConfigurationSettings`、`RunConfigurationProducer`（从上下文自动产生配置）、`BeforeRunTaskProvider`（运行前任务）。
- **执行管线**：`RunManager`（配置列表/选中态/持久化）、`Executor`/`ExecutorRegistry`（Run/Debug/Coverage…）、`ProgramRunner`/`RunnerRegistry`（按配置类型+执行器决定执行者）、`ExecutionManager`（启动/停止/重跑）、`RunContentDescriptor`（运行结果页）、`ExecutionListener`、`ExecutionTarget`/`ExecutionTargetManager`、`ProcessHandler`（进程生命周期与输出）、`ConsoleView`（控制台 UI）。
- **运行 UI**：Run 工具窗口、运行/调试工具条、配置下拉、重跑/停止按钮、控制台、执行仪表盘/服务视图。
- **调试器框架（XDebugger）**：`XDebuggerManager`、`XDebugSession` / `XDebugProcess`（会话与进程桥）、`XDebugSessionListener`；断点（`XBreakpointManager`、`BreakpointType`、`XLineBreakpointType`、断点分组/条件/日志）、`XStackFrame`、`XValue`、`XDebuggerEvaluator`（表达式求值/变量树）、单步（stepping）、热交换（hotswap）、`DapMode`（DAP 模式）。具体调试协议由语言/调试器插件实现。
- **测试**：`testRunner`（测试运行/树/结果）、`testFramework`（平台/插件测试夹具与断言框架，741 个文件）。

**证据**：`execution/src/com/intellij/execution/`（`ConfigurationType`、`RunConfiguration`、`Executor`、`ExecutionManager.kt`、`RunManager.kt`、`ExecutionTarget`、`RunContentDescriptor` 等）；`execution/runners/ProgramRunner.java`、`runners/RunnerRegistry`；`util/.../execution/process/ProcessHandler.java`；`consoleView/.../ConsoleView.java`；`execution-impl/`；`xdebugger-api/.../xdebugger/`（`XDebuggerManager.java`、`XDebugSession.java`、`XDebugProcess.java`、`breakpoints/`、`frame/`、`evaluation/`、`stepping/`、`DapMode.kt`）；`xdebugger-impl/`；`testRunner/`；`testFramework/`。

### D11 VCS、差异合并与本地历史

**职责**：给所有版本控制系统一套统一抽象，并把变更列表、提交、更新、历史、注解、差异/合并、本地历史等能力接到 IDE UI。

**平台做了什么**：

- **VCS 抽象**：`AbstractVcs`、`ProjectLevelVcsManager`（VCS 根与目录映射）、`VcsRoot`、`VcsDirectoryMapping`、`VcsType`、`VcsListener`；`vcs-impl` 是平台内置的映射/管理实现。
- **变更模型**：`ChangeListManager`、`ChangeList`、`FileStatus`、`ContentRevision`（文件版本内容）驱动文件着色、变更列表、提交面板。
- **操作框架**：checkout/update、commit/checkin（`CheckinHandler`、`CheckinProjectPanel`、`CommitMessageI`）、rollback、merge、annotate/blame（`annotate/`）、历史（`history/`、`CommittedChangesProvider`、`vcs-log`）、shelve/补丁等。
- **差异/合并引擎**：`diff-api` / `diff-impl`（`DiffManager`、`DiffRequest`、`DiffContent`、MergeRequest 等），供版本历史、变更、文件比较共用。
- **本地历史**：`lvcs-api` / `lvcs-impl`（不依赖 VCS 的编辑历史/回滚）。
- **具体 VCS 实现**：Git/SVN/Mercurial 等是插件，实现 `AbstractVcs`、change provider、checkin handler 等，接入同一套 UI。

**证据**：`vcs-api/src/com/intellij/openapi/vcs/`（`AbstractVcs.java`、`ProjectLevelVcsManager.kt`、`VcsRoot.java`、`VcsDirectoryMapping.java`、`changes/ChangeListManager.java`、`checkin/`、`checkout/`、`history/`、`annotate/`）；`editor-ui-api/.../openapi/vcs/FileStatus.java`；`vcs-impl/`（1,227 个文件）；`vcs-log/`；`diff-api/`、`diff-impl/`；`lvcs-api/`、`lvcs-impl/`。

### D12 UI 框架与交互层

**职责**：提供 IDE 的公共界面骨架与交互机制，让插件只写「动作/内容/设置页」，而不是各自拼窗口。

**平台做了什么**：

- **高层 UI 套件**：窗口/Frame、工具窗口、对话框（`DialogWrapper`）、弹出菜单、树/列表/表格（带快速搜索）、通知（`NotificationGroup`/`Notifications`）、状态栏部件（`StatusBarWidget`）、进度条、设置页（`Configurable`/`SettingsEditor`）、欢迎页/向导等。平台实现基于 Swing，并引入 Jewel/Compose 新 UI 组件。
- **动作系统**：`AnAction` / `ActionGroup` / `ActionManager` / `Presentation` / `ActionUpdateThread`（动作状态更新线程规则）/ place 与上下文；`ActionToolbar`；菜单栏、主工具栏、工具窗口工具条、右键菜单、弹出菜单都由动作组投影；支持动作 id、分组、排序、`add-to-group`、条件可见/可用。
- **键位系统**：`KeymapManager`、`Keymap`、`KeyboardShortcut`；内置默认键位、按平台/产品/用户键位方案层叠，冲突处理，设置 UI 编辑键位。
- **工具窗口系统**：`ToolWindowManager`、`ToolWindow`、`ToolWindowFactory`（EP `com.intellij.toolWindow`）；支持锚点（left/right/bottom）、stripe 按钮与分组、内容标签、显示/隐藏/最大化/浮动/窗口化、状态持久化；由 `ToolWindowEP`/layout provider 决定默认布局。
- **编辑器外壳**：`FileEditorManager` 管标签页/分屏/切换；编辑器标签条、欢迎/无文件态、`Editor` 的 UI 组件化。
- **主题/外观**：LaF（Look and Feel）、颜色方案（编辑器语法配色）、主题 JSON（调色板→别名→组件键）、图标主题（expui 等）、字体/缩放、主题插件；`ui.alt` 等开关语义。
- **其他**：Search Everywhere 统一搜索界面、导航栏、工具窗口头部动作、欢迎屏、通知气泡、状态栏、i18n 资源包与 NLS 注解。

**证据**：`editor-ui-api/.../openapi/actionSystem/`（`AnAction.java`、`ActionManager.java`、`ActionGroup.java`、`ActionToolbar.java`、`KeyboardShortcut.java`、`ActionUpdateThread.java`）；`platform-api/.../openapi/keymap/KeymapManager.java`；`platform-api/.../openapi/wm/{ToolWindowManager.kt,ToolWindowFactory.kt}`；`ide-core/.../openapi/wm/{ToolWindow.java,StatusBarWidget.kt}`；`analysis-api/.../openapi/fileEditor/FileEditorManager.kt`；`ide-core/.../notification/NotificationGroup.kt`；`ide-core/.../openapi/options/{Configurable.java,SettingsEditor.java}`；`analysis-api/.../ide/presentation/Presentation.java`；`platform-impl/` 中 toolWindow、ui、settings UI 等实现；主题/方案在 `platform-resources`、CLion 的 `ManyIslandsDark.theme.json` 等。

### D13 外围集成与平台服务

**职责**：现代 IDE 常见的集成能力与平台级运维设施。

| 能力 | IntelliJ Platform 现状（模块/类） |
| --- | --- |
| 集成终端 | `platform/terminal`（终端 API/UI 后端）；具体 shell 会话由产品/插件接 |
| LSP | `platform/lsp` + `lsp-impl`（LSP 客户端/服务端集成框架，277+ 文件） |
| 远程开发 / WSL | `remote-core`、`remote-driver`、`remote-servers`、`wsl-impl`、`built-in-server`；`ui.jcef`（内嵌浏览器） |
| 协作 | `collaboration-tools`（Code With Me 类能力） |
| 诊断/日志/追踪 | `diagnostic`（日志、错误报告、线程转储）、`tracing` / `tracing-ide`、`threadDumpParser` |
| 统计/反馈/更新 | `statistics`（特性使用统计）、`feedback`、`smart-update`（更新检查/下载）、`featureStatistics` |
| 国际化 | `plugin.xml` 的 `resource-bundle`、`*Bundle.properties`、`@Nls` 注解体系 |
| 测试框架 | `testFramework`（轻型平台测试、fixture、TestLogger、临时目录/工程/编辑器夹具）、`testRunner` |
| 分发/插件管理 | `pluginManager`（安装/更新/卸载 API）、插件仓库/市场、产品描述符/插件包组合 |

## 3. keyide 现状盘点

### 3.1 代码规模与结构

`programs/keyide/src/` 共 39 个 Rust 文件、12,013 行；按模块：

| 模块 | 行数/文件 | 实际职责 |
| --- | --- | --- |
| `main.rs` + `app.rs` | 26 + 134 | 启动 `gpui_kit::application()`；`app::init` 顺序装配 gpui-kit、深色主题、主题 JSON、插件、面板注册、动作表、键位；打开一个 `Workspace` 窗口 |
| `workspace.rs` | 357 | 单一根视图：标题栏 + 左右竖条 + `DockArea` + 状态栏 + 通知；建窗、加载/保存布局、挂 `AppMenuBar`/`ExpandedMenu`/`Palette`；消费 `FocusToolWindow`/`GotoAction`/`ToggleMainMenu` |
| `theme/` | 5 文件，约 2,600 行 | JSON 主题加载/解析（palette→alias→components、alt 段）、`IdeTheme` 各类令牌结构、Islands 渐变生成、PNG 编码；内置一份 CLion Islands Dark 主题 + `KEYIDE_THEMES_DIR` 目录覆盖 |
| `chrome/` | 5 文件，约 1,150 行 | 自绘标题栏（三态、渐变、窗口按钮、48 个令牌）、左/右工具窗口竖条（插件注册表驱动槽位 + 分隔线）、32 高状态栏（只有高度/底色/顶描边，无内容） |
| `dock/` | 9 文件，约 2,200 行 | 面板贡献工厂、停靠布局权重（0.25 / 0.33，按客户区尺寸截断）、面板定位器、布局 JSON 持久化（版本 + 原子写）、自定义停靠皮肤/面板头（41 高带、条件底线）、静态演示树、静态编辑区表面、测试夹具 |
| `plugin/` + `plugins/` | 6 文件，约 700 行 | 编译期 `Plugin` trait、`Host::tool_window`、`Registry`（名字唯一、同 anchor `order` 唯一）、4 个内置来源单元（platform / vcs-github / terminal / cmake）、9 个面板贡献 + 核心 editor 贡献 |
| `action/` | 11 文件，约 4,300 行 | 动作 id/注册表/呈现/分组树/三条译形规则/状态版本号/静态抄表（12 顶层菜单组）/键位（6 条）/视图组（窗口菜单由面板注册表现算）/两个菜单载体（`AppMenuBar`、`ExpandedMenu`）+ 命令面板（`GotoAction`，`Ctrl+Shift+A`）+ 动作搜索打分 |
| `assets/icons/` | 31 个 SVG | 从本机 CLion/IDEA jar 逐字节提取的图标资产（部分含产品 logo、CLion/IDEA 小图标） |

依赖：只有一个二进制 crate（`keyide`），依赖本机路径的 `gpui-kit`、`serde`、`serde_json`；没有对外库 crate，也没有 workspace 多 crate 划分。

### 3.2 真正可运作的机制（不是占位）

| 机制 | 已有能力 | 局限（相对平台化） |
| --- | --- | --- |
| 主题令牌 | JSON 主题 `colors` + `ide` 段；palette→alias→components 解析；缺键/别名环检测；外部主题目录同名覆盖，坏 JSON 降级并出声；渐变生成 + PNG | 只服务 CLion 这套令牌结构；只有一份内置主题；`alt` 已解析但**零消费者**；没有编辑器语法配色方案、图标主题、主题切换设置 UI；令牌命名/几何大量 CLion 产品专属 |
| 停靠/工具窗口 | gpui-kit `DockArea` + 自定义 `KeyideDock`/`KeyideTabGroup` 皮肤；按实测比例 0.25/0.33 计算默认尺寸；面板头 41 高、条件底线；左右竖条注册表驱动（含分隔线/order/split）；布局 JSON 往返、版本陈旧提示重置、原子写、500ms 防抖、退出保存 | 竖条只是 dock 的功能键；没有工具窗口最大化/浮动/窗口化/标签内容多开；面板内容基本是占位；布局/几何绑定 CLion 实测值；只有单窗口 |
| 动作/菜单/键位/命令面板 | `ActionRegistry`（Live/Stub、places、text/icon）、presentation、rules、tree（`Place` → `Vec<Node>`）；两个真载体（常驻 `AppMenuBar`、汉堡 `ExpandedMenu`，自动首组、悬停切组、Esc/点外/选中收起）+ `palette`；6 条键位；状态版本号 `bump` 触发菜单重算；动作搜索打分纯函数 | 目录是静态抄表（12 顶层组里只有 File 与 Window 有真内容，其余 10 组是占位行）；没有上下文相关更新（`ActionUpdateThread` 等价物）、没有 ActionToolbar/右键菜单/工具窗弹层消费者、没有插件贡献动作/键位的通用 EP、没有用户可编辑键位、没有条件启用/勾选/单选状态（只 enabled/visible/text） |
| 插件注册缝 | `Plugin` trait + `Host` + `Registry`；4 个内置插件单元按 jar 出处分组；两条不变量与失败清单；核心 editor 不经 trait 直接注册；假插件单测证明「核心不改一行、竖条多一格、reveal 可打开」 | 只有编译期、内置模块；只有「工具窗口」一种扩展点；不能声明新扩展点、不能贡献 service/action/keymap/settings/editor/run config；没有描述符、依赖/版本/兼容性、启用/禁用、动态装载、隔离、消息总线 |
| 持久化 | 仅 `dock-layout.json`：路径解析（`KEYIDE_CONFIG_DIR` > `%APPDATA%\keyide` 等）、原子 `.tmp` + rename、版本 1 检测与提示、损坏降级 | 没有通用设置存储、工程级状态、状态迁移、导出导入、凭据、路径宏/多目录约定 |
| 测试 | 189 项单测（`gpui-kit` 无头窗口、`TestWindowExt::find`、渲染契约与逻辑测试） | 没有插件/工程/编辑器/语言夹具；大多是针对当前 CLion 外壳的静态断言 |

### 3.3 静态占位与产品硬编码（调查时特别要看到的）

- **工程信息硬编码**：`workspace.rs` 的 `TITLE_PROJECT = { name: "keyide", branch: "main", profile: "dev", run_configuration: "Run keyide" }`；Home 态通过给 `title_bar` 传 `project: None` 模拟，不存在真正的工程生命周期。
- **十块面板**：`project`（静态演示树：写死的 `DEMO_ROWS`，仅两种图标/展开态）、`editor`（`SAMPLE_SOURCE` 17 行静态样例 + 单个 tab chip + gutter + 光标行高亮；只读、单文件、无保存/切换/编辑），其余 8 块（`commit`、`pull-requests`、`structure`、`build`、`terminal`、`problems`、`notifications`、`targets`）都是 `PlaceholderPanel`。
- **顶栏右侧**：`dev`/`Run keyide`、构建/运行/调试/`⋯`/新建会话/搜索/设置按钮中，除窗口按钮与少数派发动作外，没有真实动作/进程驱动的按钮（例如运行/构建/调试仅外观；搜索/设置没有绑定实现）。运行配置/构建/调试/新建会话/搜索等占位由 PLAN §2.1/§4 记录。
- **菜单**：12 个顶层组中除 File（实测抄表，大量 Stub 行）与 Window（由 9 个面板注册表生成）外，其余 10 组共用占位行「（成员待抄）」；二级弹层多为 Stub；当前没有可派发的真实业务动作（`FocusToolWindow`/`ToggleMainMenu`/`GotoAction` 等少数除外）。
- **数据模型缺失**：全仓没有 VFS、Document、Project/Module、Language/PSI、Index、Settings、RunConfiguration、VCS 等实体；`std::fs` 只出现在主题加载、布局持久化与测试代码中；没有进程启动/终端/网络代码。
- **平台/产品耦合**：`chrome/`、`theme/` 中的大量 CLion 几何/色值/图标、`plugins/` 的四个单元、`title_bar` 的 `IntelliJ IDEA Home`/`CLion` 产品名与 logo、`SAMPLE_SOURCE` 都是产品层内容，目前在同一个二进制 crate 的核心里。
- **治理规则**：`PLAN.md` §2.2 的「布局唯一出处是用户屏幕上的 CLion」+ §2.5「无出处不进表」是优秀的产品还原纪律，但作为平台无法直接成立：平台核心的 API/语义不能以 CLion 截图为唯一出处，否则第二款产品无法在不改核心的情况下存在。这条需要平台核心与参考产品（CLion）分开立规。

## 4. 功能对比总表

判定：`✅` 平台级可用（多产品/插件可依赖的抽象与实现）；`🟡` 有雏形/仅产品壳；`❌` 未实现。

| 功能域 | IntelliJ Platform（关键能力） | keyide 现状 | 判定 |
| --- | --- | --- | --- |
| D1 应用宿主与生命周期 | Application/Project、服务容器、Disposable 树、消息总线、多工程/多窗口 | 单个 `Workspace` 窗口；`app::init` 顺序装配；若干 `Global` 单例；无工程实体、无服务/释放树/消息总线 | ❌ |
| D2 插件与扩展点 | `plugin.xml` 描述符、依赖/兼容/动态插件、`PluginClassLoader`、1700+ 扩展点、服务 EP、插件管理 | 编译期 `Plugin` trait；仅 tool_window 一种扩展点；4 个内置单元 + 核心 editor；注册表两条不变量 | 🟡（种子） |
| D3 配置与持久化 | `PersistentStateComponent`、XML 序列化、ComponentStore/settings.v2 分层、属性、路径宏、Configurable/SettingsEditor、凭据存储 | 仅 dock-layout.json（版本/原子写/降级）+ 主题目录覆盖；无设置模型/设置 UI/凭据/工程状态 | 🟡（仅布局） |
| D4 线程/进度/降级 | EDT + 后台池、ReadAction/WriteAction、NonBlockingReadAction、ProgressManager/Task、DumbService | 只有 gpui 主线程/后台执行器与个别 `cx.spawn_in` 防抖保存；无插件级后台任务/进度/取消/降级模型 | ❌ |
| D5 VFS | VirtualFile/VirtualFileSystem/Manager、多 FS 实现、刷新与事件、引用指针、FileType 检测、VFS↔Document 桥 | 无；只有 `std::fs` 读写主题/布局；Project 面板是静态 `DEMO_ROWS` | ❌ |
| D6 文档与编辑器 | Document/命令/撤销、FileDocumentManager、Editor/EditorFactory、Caret/Selection/Markup/Inlay/Folding、FileEditorManager、Daemon/Completion 接入 | 静态 17 行 `SAMPLE_SOURCE` 用 gpui-kit `EditorState` 展示；单 tab、只读、无 Document/文件/撤销/保存/高亮模型 | 🟡（仅 UI 表面） |
| D7 语言与 PSI | Language/FileType、ParserDefinition/Lexer/PsiBuilder、PSI 元素/引用/解析/Stub、语言注入、检查/补全/重构/代码风格等扩展点 | 无；无 Language/Parser/PSI/引用/分析抽象 | ❌ |
| D8 索引与搜索 | FileBasedIndex/StubIndex/Composite/Scalar、持久化缓存、索引服务、Scopes、Search Everywhere/Find Usages/导航/结构/问题/TODO | 仅命令面板的动作搜索（静态动作表打分 + `Ctrl+Shift+A`）；无索引/缓存/文件搜索/用法搜索 | ❌ |
| D9 工程模型与构建导入 | Module/ModuleManager、内容根/源码根、OrderEntry、Library、SDK、Facet、ProjectFileIndex、ExternalSystem 导入、WorkspaceModel、Project View | 无；工程名/分支等常量占位；`targets`/`build` 面板为占位 | ❌ |
| D10 运行/调试/测试 | RunConfiguration/RunManager/Executor/ProgramRunner/ExecutionManager/ProcessHandler/ConsoleView、XDebugger（断点/栈帧/变量/求值/单步）、TestRunner/testFramework | 无；标题栏运行/构建/调试按钮与 `Run keyide` 文本只是外观 | ❌ |
| D11 VCS 与差异合并 | AbstractVcs/VcsRoot/映射、ChangeListManager/FileStatus、checkin/update/history/annotate、Diff/Merge、Local History | 无；`commit`/`pull-requests` 占位面板；分支文案常量 "main" | ❌ |
| D12 UI 框架与交互层 | Action 系统 + Keymap + ToolWindow 系统 + Dialog/Popup/Notification/StatusWidget + Settings UI + 编辑器 UI + 主题/配色/图标主题 + Search Everywhere UI | gpui-kit + 自绘 CLion 标题栏/竖条/状态栏/停靠皮肤、主题 JSON、动作内核 + 3 个载体 + 6 键位；缺插件动作/键位 EP、上下文更新、工具栏、右键菜单、设置页、对话框体系、编辑器 UI 能力、主题/配色/图标主题 | 🟡（CLion 外壳纵向切片） |
| D13 集成/诊断/测试设施 | 终端、LSP、远程/WSL、JCEF、协作、日志/错误报告/追踪、统计/更新、i18n、testFramework、插件管理/仓库 | 无终端/LSP/远程/诊断/统计/i18n/插件管理；有 189 项 gpui-kit 无头单测，无平台级测试夹具 | ❌ |

**计数**：13 个域里，4 个 🟡（D2/D3/D6/D12，其中 D3 只覆盖布局持久化、D6 只是静态 UI），9 个 ❌；没有任何一个域达到平台级完备度。若按「能支撑第二个产品/第三方插件不改核心」的标准，当前平台能力为 **0 域达标**。

## 5. 差距性质：不是补控件，而是补五类基础设施

1. **没有应用/工程实体**：没有 `Application`/`Project` 的分层作用域，也没有 project 打开/关闭、每工程服务与状态、多工程/多窗口。现有 `Workspace` 是「一个窗口的根 View」，不是「工程宿主」。
2. **扩展机制还停在编译期种子**：`Plugin` trait 只能贡献工具窗口，且必须和核心一起编译。通用扩展点（插件可以**声明**新 EP，别的插件可以贡献）、服务容器、依赖/版本/启用禁用、插件描述符、动态加载/隔离方式都没有。没有这些，keyide 只能算「内置功能清单」，不能被其他 IDE 产品当作基础设施复用。
3. **数据模型栈为空**：VFS → Document/Editor → Project/Module → Language/PSI → Index/Search 一条链都没有。现在所有「内容」都是演示数据：树是常量行、编辑器是静态文本、标题是常量、面板是占位。没有 VFS/Document，插件连「打开一个真实文件并编辑保存」都做不到。
4. **缺少插件可依赖的横切设施**：通用设置/状态持久化（含每工程）、后台任务/进度/取消、降级/就绪状态、消息总线、日志/诊断、i18n。当前只有布局 JSON 与 `eprintln!` + 通知；插件无法保存自己的配置、无法安全做慢任务。
5. **产品绑定而非平台中立**：CLion 常量、几何、图标、主题语义、菜单抄表与产品名留在核心 crate；单二进制 crate、模块私有，无稳定 API 面；「布局唯一出处是 CLion 屏幕」的规则会阻止为其他产品复用核心。要成为平台，CLion 必须降级为「参考产品/产品包」，平台核心不认识 CLion。

**可复用的现有资产**（不需要推倒重来）：

- 主题解析/加载器思路（可升级为平台主题服务，并拆出「产品主题包」）；
- gpui-kit 上的停靠区/工具窗口/竖条/面板头皮肤（可升级为通用工具窗口系统，几何与布局策略走主题/产品配置而非写死 CLion 尺寸）；
- 动作内核（id/注册表/presentation/rules/tree/state）+ 菜单载体 + 命令面板（可升级为通用 Action 系统：插件注册动作、上下文、工具栏、右键菜单、用户键位）；
- 插件注册表概念（`Registry` + 不变量 + 失败清单 + 假插件测试）可直接扩展为通用 Extension Point 注册表 + 插件系统；
- 布局持久化（原子写、版本、降级可见）可作为通用持久化/设置服务的一个消费者；
- 工程纪律与测试方式（先取证/先写计划、TDD、无头渲染测试、降级出声、只读引用边界）是平台化最宝贵的软资产。

## 6. 若改成「IntelliJ Platform 式基础设施」，边界应该怎么画（初步提议，未写入 PLAN）

**平台成功的判定标准（建议）**：

> 不改核心代码，仅通过产品配置（插件清单/主题/品牌/默认布局），能组装出第二个与 CLion 不同的 IDE 产品（哪怕是最小产品：只含文件树、文本编辑器、命令面板、设置页）；第三方插件可以声明扩展点并贡献工具窗口、动作、设置、服务，核心不点名任何具体产品/语言/构建系统。

**建议的分层目标模型**（对应现有代码的位置）：

```
产品层（products/clion 等）        CLion：C/C++ 语言插件、CMake 导入、运行配置、Islands 主题、CLion 图标/logo、默认布局
                                          │ 通过插件清单 + 主题 + 产品描述符组合
平台能力层（feature APIs）         Run/Debug/Test 框架、VCS 框架、Diff/Merge、Terminal/LSP 接入、Search Everywhere
                                          │ 由插件实现具体语言/工具链
平台数据层（core IDE models）      Project/Module 模型、VFS、Document/Editor、Language/PSI（或 LSP 抽象）、Index/Cache
                                          │ 通用 API + 服务
平台内核层（kernel）               Application/Project 生命周期、Service/DI/Disposable、Extension Points、Plugin Host、
                                          MessageBus、Settings/Persistence、Paths/Credentials、Background Task/Progress/Smart Mode
表现层（platform-ui / gpui）       Action 系统 + Keymap、Tool Window/Dock、Dialog/Notification/StatusBar、
                                          Settings UI、Editor UI、Theme/ColorScheme/IconTheme、i18n
```

**现有 keyide 代码的归属建议**：

- `theme/` 的解析器/令牌机制 → 平台主题服务；`clion-islands-dark.json`、CLion/IDEA 图标与 logo → 产品/主题包。
- `dock/` 的布局树、定位、持久化、通用停靠皮肤 → 平台工具窗口系统；`SAMPLE_SOURCE`、`DEMO_ROWS`、CLion 尺寸实测参数 → 产品演示/默认主题值。
- `action/` 内核、`palette`、菜单载体 → 平台 Action/命令面板系统；`catalog.rs` 的 CLion 菜单抄表 → 产品插件（CLion 菜单贡献）。
- `plugin/` 的注册表模式 → 平台插件/扩展点内核；`plugins/` 四个内置单元 → 平台自带/产品自带插件的起点。
- `chrome/` 标题栏/竖条/状态栏的 CLion 外观 → 参考产品的界面包；平台只提供窗口装饰/活动栏/状态栏扩展 API 与默认实现。

## 7. 需要先拍板的问题与建议第一步

### 7.1 先拍板的问题（功能调查后的决策点）

1. **平台与 CLion 产品的边界**：是否接受「CLion 是平台上的第一个参考产品，核心不含 CLion 常量/图标/主题/菜单」？若不接受，平台化会被 CLion 像素还原持续绑住。
2. **插件模型做到哪一档**：
   - 编译期 Rust trait/模块（最快，接近现状）；
   - 动态库 ABI（Rust 无稳定 ABI，版本/安全成本高）；
   - WASM/独立进程（隔离好，类似 OpenIDEA，但需要 ABI/宿主协议与能力授权）。
   无论哪档，都需要「描述符 + 通用扩展点 + 服务 + 依赖/启用禁用」；区别只在装载隔离与是否热插拔。
3. **语言智能路线**：做原生 PSI/索引体系（最接近 IntelliJ，但工程量最大），还是 **LSP 优先/混合**（平台提供文档/编辑器/项目模型，语言智能通过 LSP 接入，类似 Rider 把 C# 语义放到进程外的思路），或两者并存？这会决定 Document/Editor/Index/Project 模型的接口形状。
4. **GPUI 并发模型怎么映射 IntelliJ 语义**：没有 EDT/ReadWriteLock，需要定义平台级的「主线程更新 + 后台任务 + 取消 + 进度 + 模型读写快照/批处理 + smart/dumb 就绪态」契约，否则插件会在主线程卡死或数据竞争。
5. **多工程/多窗口与配置目录**：是否一期就支持多窗口/多工程？配置/缓存/日志目录、每工程存储、设置导入导出/凭据做到什么程度？
6. **第一片平台切片的验收物**：是「内核先行 + 假产品插件」还是「真实数据最小闭环」（打开真实文件夹→VFS/工程模型→树真实行→编辑器打开/编辑/保存真实文件→插件贡献一个动作与设置页）？

### 7.2 建议的第一步（供讨论，不代替用户决策）

不建议先做 PSI/索引或先补更多 CLion 视觉细节；建议先建立「**最小可运行平台内核 + 一个真实数据闭环**」，用第二个产品/插件验收：

1. **拆 crate / 建 API 面**：从单二进制拆出库 crate（如 `keyide-platform`/`keyide-ui`/`keyide-product-clion`），先冻结最小公共 API 和错误/降级约定。
2. **内核（D1–D4 的最小集）**：Application/Project/Module 作用域 + Service 注册/获取 + Disposable 生命周期；通用 Extension Point（interface/bean 两种，支持插件声明 EP 与贡献）；基础 Settings/State 持久化；后台任务 + 进度/取消 + 就绪状态；MessageBus 轻量实现。
3. **数据主干（D5/D6/D9 的最小集）**：真实 VFS（本地文件 + 事件/刷新 + 文件类型）+ Project/Module/内容根 + Document 模型接入 gpui-kit 编辑器（真实文件打开/编辑/保存/多标签），把 Project 树接真实 VFS 行。
4. **把现有资产平台化**：动作内核扩成插件可贡献（action/group/keymap/context），主题/工具窗口/布局从 CLion 包迁移为平台服务 + 产品预设；新增一个设置页 EP。
5. **验证**：写一个「假产品」或第二个最小产品插件（例如 Markdown/纯文本 IDE），不改核心即有文件树、编辑器、命令面板、设置页、工具窗口；再决定语言智能路线（原生 PSI vs LSP 优先）并进入 D7/D8/D10/D11。

## 8. 证据索引与限制

**IntelliJ Platform（`_ref/intellij-community`，HEAD `7f5226889`）**

- 规模：`platform/` 192 个模块；Kotlin/Java 文件约 34,998 个（含测试）。关键模块文件数：`platform-api` 1,140、`platform-impl` 4,924、`core-api` 903、`core-impl` 747、`lang-api` 577、`lang-impl` 4,299、`analysis-api` 468、`analysis-impl` 514、`indexing-api` 105、`indexing-impl` 321、`projectModel-api` 146、`projectModel-impl` 236、`execution` 224、`execution-impl` 480、`xdebugger-api` 110、`xdebugger-impl` 706、`external-system-api` 186、`external-system-impl` 403、`vcs-api` 291、`vcs-impl` 1,227、`vcs-log` 587、`diff-api` 77、`diff-impl` 416、`testFramework` 741、`workspace` 928。
- 关键证据文件：`platform/pluginSystem/parser/impl/src/com/intellij/platform/pluginSystem/parser/impl/PluginXmlConst.kt`；`platform/core-impl/src/com/intellij/ide/plugins/{PluginManagerCore.kt,PluginSet.kt,DisabledPluginsState.kt,cl/PluginClassLoader.kt}`；`platform/extensions/src/com/intellij/openapi/extensions/{Extensions.java,ExtensionPointName.kt,PluginDescriptor.java}`；`platform/core-api/src/com/intellij/openapi/{application/Application.java,project/Project.java,project/DumbService.kt,components/Service.java,vfs/VirtualFile.java,editor/Document.java,progress/ProgressManager.java}`；`platform/projectModel-api/src/com/intellij/openapi/components/PersistentStateComponent.java`；`platform/configuration-store-impl/src/{ApplicationStoreImpl,ProjectStoreImpl,ModuleStoreImpl,StateStorageManagerImpl}.kt`；`platform/credential-store/src/credentialStore/CredentialStore.kt`；`platform/core-api/src/com/intellij/psi/{PsiElement,PsiFile,PsiManager,PsiReference}.java`；`platform/core-api/src/com/intellij/lang/{Language,ParserDefinition,PsiBuilder}.java`；`platform/indexing-api/src/com/intellij/util/indexing/{FileBasedIndex,FileBasedIndexExtension,CompositeDataIndexer}.java`；`platform/indexing-api/src/com/intellij/psi/stubs/StubIndex.java`；`platform/projectModel-api/src/com/intellij/openapi/roots/{ModuleRootManager,SourceFolder,OrderEntry,ProjectRootManager,ProjectFileIndex}.java`；`platform/external-system-api/src/com/intellij/openapi/externalSystem/model/project/ProjectData.java`；`platform/execution/src/com/intellij/execution/{ExecutionManager.kt,RunManager.kt,configurations/ConfigurationType.java,configurations/RunConfiguration.java,Executor.java}`；`platform/xdebugger-api/src/com/intellij/xdebugger/{XDebuggerManager,XDebugSession,XDebugProcess}.java`；`platform/vcs-api/src/com/intellij/openapi/vcs/{AbstractVcs.java,ProjectLevelVcsManager.kt,changes/ChangeListManager.java}`；`platform/editor-ui-api/src/com/intellij/openapi/actionSystem/{AnAction,ActionManager,ActionGroup,ActionToolbar,ActionUpdateThread}.java`；`platform/platform-api/src/com/intellij/openapi/wm/{ToolWindowManager.kt,ToolWindowFactory.kt}`。
- 官方文档（2026-12-17 访问）：<https://plugins.jetbrains.com/docs/intellij/intellij-platform.html>、<https://plugins.jetbrains.com/docs/intellij/plugin-extensions.html>、<https://plugins.jetbrains.com/docs/intellij/plugin-extension-points.html>；官方文档明确「平台本身不是产品」「产品由平台 + 插件集合组成」「1700+ 扩展点」。

**keyide（`programs/keyide`，HEAD `7a90cca`）**

- 规模：`src/` 39 个 Rust 文件、12,013 行；189 项单测全绿（`fmt --check` / `clippy --all-targets -D warnings` / `cargo test`）。
- 现状入口：`src/main.rs`、`src/app.rs`、`src/workspace.rs`、`src/plugin/mod.rs`、`src/plugins/`、`src/dock/panels.rs`、`src/dock/editor.rs`、`src/dock/tree.rs`、`src/dock/persistence.rs`、`src/action/mod.rs`、`src/action/catalog.rs`、`src/action/keymap.rs`、`src/action/carrier.rs`、`src/action/expanded_menu.rs`、`src/action/palette.rs`、`src/theme/mod.rs`、`src/theme/resolve.rs`、`src/theme/loader.rs`、`src/chrome/title_bar.rs`、`src/chrome/rail.rs`、`src/chrome/status_bar.rs`。
- 计划与设计记录：`PLAN.md` §1（2026-12-17 平台化改版：平台目标/技术裁定 D-P1–D-P4/P0–P5 切片）、§2.2.1（分层规则）、§2.5（UI 真值与偏差）、§4（缺口）、§5（切片进度）；`docs/2026-12-15-plugin-architecture-design.md`（第一层原生贡献点）；`docs/2026-12-16-m5-action-layer-design.md`（动作层）。

**本次调查的明确限制**

- IntelliJ 侧只覆盖开源 `platform/` API/实现与官方文档；JetBrains 闭源产品（CLion 的 C/C++ 语言支持、CMake 插件等）和 bundled plugins 未在本次 clone 范围内逐文件核对。
- 「功能域」与状态标记是本文的分析工具，不是 JetBrains 官方分类；文件数/行数只用于量级参考，不代表工作量估算。
- 本文于 2026-12-17 调查时未修改 `PLAN.md` 或任何代码/令牌；同日用户确认路线后，结论已写入 `PLAN.md` §1（D-P1 插件内核/进程外方向、D-P2 语言 C 方案、D-P3 GPUI TaskService、D-P4 外观冻结/产品边界、P0–P5 切片）。
