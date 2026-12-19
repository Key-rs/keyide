# keyide UI 框架计划：1:1 对标 IntelliJ Platform（重做版·gpui-kit 优先）

日期：2026-12-19
状态：计划中（待评审，未开工；未改生产代码）
本版为 1:1 对标 IntelliJ Platform 的重做版：按 2026-12-19 用户指示，**UI 框架直接照搬 IntelliJ Platform 的架构、接口、职责、生命周期、扩展点和插件贡献方式**，不做“只挑当前需要的简化版”；同时明确工具链铁律：**gpui-kit 优先，gpui 仅受限兜底**。
前置：`PLAN.md` §1（平台目标/D-P1–D-P4）、`CONVENTIONS.md`、`docs/2026-12-19-plugin-model-and-language-psi-plan.md`（PLG-0..3、PSI-1 已完成）
参考源码：`D:\idea\intellij-community`（`platform/platform-impl`、`platform/platform-api`、`platform/ide-core`、`platform/editor-ui-api`、`platform/core-ui`、`platform/platform-resources`、`platform/analysis-api` 等）

## 0. 目标与口径

### 0.1 目标

把 keyide 的 UI 做成 **IntelliJ Platform UI 框架的 Rust + gpui-kit 对应实现**（gpui 仅受限兜底）：

- **接口/职责 1:1**：IntelliJ UI 框架有的机制，keyide 都有对应模块/类型/接口/EP/生命周期；不允许 AI 自创“简化版 UI 框架”替代。
- **扩展性 1:1**：IntelliJ 用 `plugin.xml` + EP 声明的 UI 扩展（工具窗、动作/菜单组、设置页、状态栏 widget、通知组、欢迎屏、文件编辑器提供者、编辑器通知、DataRule、主题/图标等），keyide 用同结构的 `PluginDescriptor`/贡献 DTO/EP/贡献流水线实现；静态插件与运行时插件共享同一套声明语义（运行时通过 manifest/JSON-RPC）。
- **产品定制方式 1:1**：产品（IDEA 参考产品）只通过主题/图标/logo、默认布局 profile、动作/菜单目录、设置目录、产品专属页面/面板/工厂、欢迎屏/onboarding、产品配置来定制；**UI 框架代码中不出现任何具体产品/语言/构建系统分支**。
- **数据流/生命周期/线程语义对齐**：`DataContext`/`UiDataProvider`、`ActionUpdateThread` 的 UI/后台更新分离、`Disposer`、`MessageBus`、`ModalityState`、`Settings` 的 selected/modified/errors 会话、工具窗懒创建/可用性/布局 profile/迁移版本、编辑器区 `FileEditorManager` 等全部照 IntelliJ 的语义实现。
- **外观不回退**：迁移期间 IDEA 默认外观/资产/几何/测试保持现状；每片先搬代码/接配置，再改行为。

### 0.2 “照搬”的技术口径

- **照搬的是架构与契约**：模块划分、接口职责、类型关系、扩展点结构、生命周期、数据流、插件贡献模型、产品定制缝。接口/类型名尽量保留 IntelliJ 原名（Rust 命名习惯可调整大小写；`JB*` 品牌前缀在通用层改为 `Ui*`，如 `JBColor`→`UiColor`、`JBUI`→`UiMetrics`，对照表保留原名）。
- **不是复制 Java/Swing 代码**：实现用 Rust + **gpui-kit** 重写；gpui 仅在 gpui-kit 无法实现目标功能/效果时，在 `keyide-ui` 的隔离适配层内使用（见 0.3）。不引入 Swing/AWT/EDT/ReadWriteLock/旧新 UI 双路径；IntelliJ 中依赖 Swing 的接口在 keyide 中对应为 gpui-kit 视图/实体，但接口职责、方法语义、调用时机保持一致。
- **线程/并发映射**：IntelliJ EDT（UI 线程）+ BGT（后台更新）+ ReadAction/WriteAction 的语义，映射为 keyide 的 gpui-kit/gpui 主线程（UI）+ `Runtime`/`TaskService` 后台/专用线程 + 不可变快照/版本/代际丢弃 + `Disposer` 作用域；不复制读写锁。
- **范围**：只覆盖 UI 框架；语言/PSI/LSP、索引、调试/运行/VCS 等仍按既有平台计划推进。UI 框架与它们通过 `DataContext`/服务/EP 交互。

### 0.3 工具链铁律：gpui-kit 优先，gpui 仅受限兜底

> 用户 2026-12-19 明确：**我们要用的是 gpui-kit，不是 gpui。gpui 还在发展、API 不稳定；能用 gpui-kit 的就用 gpui-kit；如果 gpui-kit 没有办法实现我们的功能、效果与目标不一样，才用 gpui 写。** 这是本计划的硬约束，不是建议。

**铁律 1（默认）**：所有 UI 代码默认只使用 `gpui_kit` 的公开 API、组件、主题、事件、实体/窗口/执行器、测试支持（`#[gpui_kit::test]` 等）。能用 gpui-kit 完成的功能、交互、视觉效果、性能预算，一律用 gpui-kit；不得因为“自己写更顺手/少绕一层”而直接改用 gpui。

**铁律 2（例外条件）**：只有满足以下之一才允许使用 gpui：
- gpui-kit 公开 API 没有对应能力，无法实现目标功能；
- gpui-kit 的实现效果/交互/性能/可访问性达不到与 IntelliJ 对齐的目标，且无法通过 gpui-kit 组合/配置解决；
- gpui-kit 存在明确缺陷/阻塞，上游修复排期不可接受。

**铁律 3（隔离）**：直接使用 gpui 的代码**只允许**集中在 `crates/keyide-ui/src/gpui_ext/`（或经评审登记的极少数适配文件，如 `editor/gpui_impl.rs`），由 `keyide-ui` 封装为稳定、可测试的对外 API。`keyide-platform`、`keyide-product-*`、根包 `src/`、插件/运行时宿主**不得直接依赖/导入 `gpui`**；根包启动入口继续只使用 gpui-kit（现有 `main.rs` 的 `gpui_kit::application()` 不变）。`keyide-ui` 对外/对插件尽量暴露自己的类型与句柄（如 `UiView`/`AnyView` 封装、`WorkbenchHandle`）；直接来自 `gpui` crate 的类型只留在 `gpui_ext` 内部（`gpui_kit` 公开重导出的类型按 gpui-kit 公开 API 使用）。

**铁律 4（上游优先）**：缺的若是通用能力（组件、overlay/glass pane、拖拽、文本/编辑器装饰、可访问性、DPI、主题等），先评估**补 gpui-kit**（keyide 通过本机 path 依赖消费；遵守 CONVENTIONS：不 fork、不绕库）；只有上游不可行/排期不允许时才在 `gpui_ext` 写 gpui 兜底。

**铁律 5（登记与评审）**：每个 gpui 兜底必须登记到“gpui 例外登记表”（见 §10.2）：位置、缺失能力/效果差异、为何 gpui-kit 不可行、所需最小 gpui API 面、是否有上游 gpui-kit 方案、影响范围、测试与验证、计划上游化/移除条件。新增例外需在切片评审中确认；禁止无登记的直接 `use gpui::`。

**铁律 6（依赖与边界检查）**：`Cargo.toml` 中只有 `keyide-ui` 可以按需声明 `gpui` 依赖（如确需；版本跟随 gpui-kit 锁定）；`keyide-platform` 正式依赖不含 `gpui-kit`/`gpui`；`keyide-product-*` 正式依赖**只允许** `keyide-ui` + `keyide-platform`（不直接依赖 `gpui-kit`/`gpui`，产品包所需视图/组件/窗口/实体类型与工厂 trait 由 `keyide-ui` 对外暴露/重导出）；根包不直接依赖 `gpui`。边界测试扫描 `use gpui::`/`gpui::` 路径，只允许 `gpui_ext/` 白名单文件；`use gpui_kit::` 只允许出现在 `keyide-ui` 与根启动入口，产品包不得直接 `use gpui_kit::`（产品/插件契约不泄漏 gpui-kit 类型到 `keyide-platform`）。现有基线（根 `Cargo.toml` 与 `keyide-ui` 均无 `gpui` 直接依赖）保持；任何新增直接 `gpui` 依赖都必须对应例外登记。

**铁律 7（测试）**：UI 测试优先 `#[gpui_kit::test]`/gpui-kit 测试后端；`gpui_ext` 的兜底实现必须有针对性的行为/视觉/边界测试，证明它与 gpui-kit 路径组合后满足目标效果，并尽量保持可替换性（上游支持后可删除）。

**决策流程（每次要做新 UI 能力时按顺序）**：
1. 先查 gpui-kit 是否已有公开组件/API/扩展点（本机 gpui-kit 源码为准）；
2. 能用 gpui-kit 组合/配置/主题/事件实现 → 直接用 gpui-kit；
3. 不能或效果不符 → 评估给 gpui-kit 补能力（上游方案）；
4. 上游不可行/排期不允许 → 在 `gpui_ext` 写最小 gpui 适配，登记例外、测试、封装；
5. 禁止：在产品/平台/根包直接 `use gpui::`；把 gpui 类型放进 `keyide-platform::ui`/插件契约；为了省事绕开 gpui-kit 重写控件/渲染。

### 0.4 目标 crate/模块结构

```text
crates/keyide-platform/                # 对应 IntelliJ core-api/core-ui/editor-ui-api/platform-api/ide-core 的 UI 公共 API（无 gpui-kit/gpui 类型）
  src/ui/                              # 新增：UI 公共 API（只含中性类型/描述符/EP/trait，不出现 gpui_kit/gpui）
    data.rs                            # DataKey<T>/DataContext/DataProvider/UiDataProvider/DataSink/DataSnapshot/UiDataRule
    action.rs                          # AnAction/ActionGroup/Presentation/ActionUpdateThread/ActionManager/ActionToolbar/ActionPopupMenu/ActionPlaces/ActionPromoter/AnActionEvent
    toolwindow.rs                      # ToolWindowEP 描述符/LayoutProfileDescriptor/LayoutApplyMode/布局与状态 DTO/ToolWindowManager 服务契约
    settings.rs                        # ConfigurableEP 元数据/ConfigurableGroup/SearchableConfigurable/SettingsPageDescriptor/SettingsEditor 描述符/search.optionContributor EP
    editor.rs                          # FileEditorProviderDescriptor/EditorNotificationProviderDescriptor/EditorAreaState/EditorTabState/EditorColorsScheme 元数据
    dialog.rs                          # DialogRequest/DialogPanel 数据契约/ValidationInfo/Modality 描述
    status_bar.rs / notification.rs / welcome.rs   # 扩展已有 EP/描述符
    theme.rs                           # ThemeTokenMetadata/IconDescriptor/IconSource/ThemePackage 元数据
  src/{commands,tool_windows,settings_pages,dialogs,status_bar,notifications,appearance,keymap,window_sessions,extensions,plugin,contribution}.rs  # 既有契约保留并增量扩展

crates/keyide-ui/                      # 对应 IntelliJ platform-impl/editor-ui-ex/platform-resources 的 gpui-kit 实现（gpui 仅 gpui_ext/ 受限兜底）
  src/
    runtime.rs                         # 已有 gpui-kit Runtime 适配（保留）
    gpui_ext/                          # 唯一允许直接使用 gpui 的隔离适配层（每个例外登记；优先上游 gpui-kit；封装成稳定 API）
    data/                              # DataContext 实现：SimpleDataContext/CustomizedDataContext/DataManager/UiDataProvider 链/UiDataRule 应用
    actions/                           # ActionManagerImpl/Presentation 计算/更新会话/ActionToolbarImpl/ActionPopupMenuImpl/ActionPromoterImpl/菜单模型/载体
      carriers/                        # 菜单栏、主工具栏、右键菜单、命令面板、工具窗菜单、状态栏动作
    workbench/                         # WindowManager/IdeFrame/IdeFrameEx/ProjectFrameHelper/IdeRootPane/ContentLayout/IdeGlassPane/WorkbenchConfig/启动 gate/焦点恢复/窗口会话
    tool_windows/                      # ToolWindowManagerImpl/ToolWindow/ContentManager/Content/ToolWindowFactory/Stripe/StripeButton/ToolWindowPane/ToolWindowHeader/ButtonManager/DnD/ContentLayout/布局 profile seed+migration/持久化/事件
    editor/                            # FileEditorManagerImpl/FileEditorComposite/FileEditor/TextEditor/FileEditorProvider/EditorWindow/EditorsSplitters/EditorTabbedContainer/EditorNotification/FileEditorManagerListener/Editor/EditorEx/EditorFactory/CaretModel/SelectionModel/FoldingModel/MarkupModel/InlayModel/SoftWrapModel/ScrollingModel/IndentsModel/EditorColorsScheme/EditorColorsManager/EditorHighlighter/EditorEventMulticaster/EditorActionHandler/TypedAction
    settings/                          # SettingsDialog/SettingsNonModalDialog/SettingsDialogFactory/SettingsNonModalDialogFactory/ConfigurableEditor/ConfigurableController/SettingsTreeView/SettingsSearch/SettingsFilter/ConfigurablesListPanel/SettingsFrameMembers/Projects/Tabs/OptionsEditorContext/OptionsEditorColleague/ConfigurableWrapper/ShowSettingsUtil/SettingsEditor/schema+custom 页宿主
    dialogs/                           # DialogWrapper/DialogWrapperPeer/DialogPanel/DialogValidation/ComponentValidator/Messages/validation/button 语义
    popups/                            # JBPopupFactory 对应实现/ListPopup/PopupChooserBuilder/Balloon/BalloonBuilder
    notifications/                     # NotificationService 渲染：balloon/通知中心/通知组/动作
    status_bar/                        # StatusBar 实现/StatusBarWidgetsManager/StatusBarWidgetFactory 消费/显隐/持久化
    welcome/                           # WelcomeScreen 实现/WelcomeScreenProvider 消费/NonModalWelcomeScreen/onboarding
    design/                            # UITheme/UIThemeMetadata/UIThemeBean/LafManager/UIThemeLookAndFeelInfo/UiThemeProviderListManager/UiColor/UiMetrics/UiScale/CurrentTheme/UiUtil/ColorUtil/IconLoader/IconDescriptor/IconPathPatcher/Svg 颜色 patcher/AllIcons 注册表
    components/                        # 对应 JB* 组件与 UI DSL：FormBuilder/UiDsl(panel/row/cell/titledSeparator/collapsibleRow/grid)/UiTextField/UiCheckBox/UiComboBox/UiTable/UiList/UiScrollPane/UiTabs/SearchTextField/ComponentValidator/Banner/EmptyState/Progress/Toast 等（薄封装 gpui-kit，不 fork；缺能力先上游/再 gpui_ext）
    context/                           # UiContext 快照组装/焦点链/Provider 注册/Rule 应用/revision

crates/keyide-product-idea/           # 对应 IntelliJ 产品层：IDEA 产品包（新 crate）
  ├─ product 配置/品牌：名称、logo、home title、欢迎屏/onboarding、产品模式
  ├─ 主题值/图标包：ManyIslandsDark/Light 等主题 JSON 值、expui 图标/提取资产（按现有许可边界）
  ├─ 默认布局 profile：ToolWindowLayoutProfileProvider 数据（apply_mode/migration_version）
  ├─ 动作/菜单目录：IDEA 顶层 12 组、FileMenu、占位动作/动作处理器
  ├─ 设置目录/页面：213 节点目录数据、IDEA 专属 Configurable/SettingsEditor 页实现
  ├─ 产品专属面板：Targets/Commit/Diff/LocalHistory/Database/Python/Rust 占位等（通用面板不在产品包）
  └─ 产品约定：product_conventions 的 UI 部分、产品工厂（WorkbenchConfig/PanelFactoryTable 等）

crates/keyide-product-minimal/（或根内 minimal 包）   # 第二产品验证：复用同一 UI 框架，独立配置/面板/主题

src/（根包 keyide）                    # 最终只剩 main.rs + app bootstrap + 产品选择/组合根
```

依赖方向：`keyide-product-* → keyide-ui → keyide-platform`；`keyide-platform` 正式依赖不含 `gpui-kit`/`gpui`；`keyide-product-*` 正式依赖只允许 `keyide-ui` + `keyide-platform`（不直接依赖 `gpui-kit`/`gpui`，所需视图/窗口/实体/工厂接口由 `keyide-ui` 暴露）；`keyide-ui` 不依赖根包/产品包；产品包不被框架反向依赖；`gpui` 直接依赖只允许 `keyide-ui` 且仅用于 `gpui_ext/` 例外（默认不新增，优先 gpui-kit/上游）。

---

## 1. IntelliJ Platform UI 框架拆解（照搬对象）

### 1.1 分层

1. **公共 UI API 层**（IntelliJ：`core-ui`、`editor-ui-api`、`platform-api`、`ide-core` 的公共接口）
   - `DataKey`/`DataContext`/`DataProvider`/`UiDataProvider`/`DataSink`/`DataSnapshot`/`UiDataRule`；
   - `AnAction`/`ActionGroup`/`Presentation`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionPlaces`/`ActionPromoter`/`ActionUpdateThread`；
   - `ToolWindowManager`/`ToolWindow`/`ContentManager`/`Content`/`ToolWindowEP`/`ToolWindowFactory`；
   - `FileEditorManager`/`FileEditor`/`TextEditor`/`Editor`/`EditorFactory`/`FileEditorProvider`；
   - `Configurable`/`ConfigurableGroup`/`ConfigurableEP`/`SearchableConfigurable`/`SettingsEditor`/`ShowSettingsUtil`；
   - `DialogWrapper`/`DialogPanel`/`JBPopupFactory`/`Messages`；
   - `NotificationGroup`/`NotificationService`/`StatusBarWidgetFactory`/`StatusBarWidget`/`WelcomeScreenProvider`；
   - `UIThemeMetadata`/`IconDescriptor`/`IconLoader`。
2. **实现层**（IntelliJ：`platform-impl`、`editor-ui-ex`、`platform-resources` 等）
   - `ProjectFrameHelper`/`IdeRootPane`/`ContentLayout`/`IdeGlassPane`/`WindowManagerImpl`；
   - `ToolWindowManagerImpl`/`ToolWindowPane`/`Stripe`/`ToolWindowStripeManagerImpl`/`ToolWindowPaneNewButtonManager`/`ToolWindowHeader`/`ToolWindowDragHelper`/`ToolWindowDropArea`/`ToolWindowDefaultLayoutManager`/`ToolWindowLayoutProfileProvider`；
   - `ActionManagerImpl`/`ActionToolbarImpl`/`ActionPopupMenuImpl`/`ActionPromoter`；
   - `FileEditorManagerImpl`/`EditorsSplitters`/`EditorWindow`/`EditorTabbedContainer`/`EditorImpl`/`EditorComponentImpl`/`EditorGutterComponentImpl`/`CaretModel`/`SelectionModel`/`MarkupModel`/`InlayModel`/`FoldingModel`/`EditorHighlighter`；
   - `SettingsDialog`/`SettingsNonModalDialog`/`SettingsDialogFactory`/`ConfigurableEditor`/`ConfigurableController`/`SettingsTreeView`/`SettingsSearch`/`OptionsEditorContext`/`OptionsEditorColleague`；
   - `DialogWrapper` 实现/`DialogPanel`/`JBPopupFactory`/`Balloon`；
   - `UITheme`/`UIThemeMetadata`/`LafManager`/`JBColor`/`JBUI`/`IconLoader`/`IconPathPatcher`/`AllIcons`；
   - `JB*` 组件、`FormBuilder`、Kotlin UI DSL、`ComponentValidator`。
3. **产品层**（IntelliJ：`idea/`、产品描述/打包配置、bundled plugins）
   - 品牌/logo/欢迎屏/onboarding、主题 JSON/图标包、默认布局 profile、菜单/动作目录、设置目录/页面、产品专属工具窗/编辑器/状态栏 widget、产品约定、产品插件集合。
4. **扩展点/插件声明层**
   - `plugin.xml`：`<actions>/<group>/<add-to-group>`、`<toolWindow>`、`<applicationConfigurable>/<projectConfigurable>`、`<statusBarWidgetFactory>`、`<notificationGroup>`、`<welcomeScreen>`、`<fileEditorProvider>`、`<editorNotificationProvider>`、`<uiDataRule>`、`<search.optionContributor>`、`<toolWindowLayoutProfileProvider>`、主题/图标/键位等；平台通过 `ExtensionPointName` 懒加载、按 owner 清理。
5. **运行时/线程/生命周期**
   - UI 线程（EDT）与 BGT；`ActionUpdateThread`（BGT 优先，EDT 仅 UI 状态）；`ReadAction`/`WriteAction`；`ModalityState`；`Disposer` 父子释放；`MessageBus`/监听器；`TransactionGuard`；协程/`StateFlow`。
   - keyide 映射：UI 线程 = gpui-kit 主线程；BGT = `Runtime`/`TaskService` 后台/专用线程；Read/WriteAction = 不可变快照 + 版本/代际 + 后台任务；`ModalityState` = 窗口模态栈/`Workbench`；`Disposer`/`MessageBus` 已有平台实现；协程/`StateFlow` = gpui-kit `Entity`/订阅/`Task`/`futures`。

### 1.2 核心设计原则（照搬）

1. **一切 UI 入口都是 EP/声明式贡献**，框架不写死产品页面/面板/动作/菜单/目录。
2. **Action + DataContext 是交互核心**：一个动作同时服务所有载体，状态由上下文/Presentation 更新决定。
3. **模型/服务与视图分离**：组件不拥有业务状态；`Editor`/`ToolWindow`/`Configurable` 都是模型+生命周期+UI 适配。
4. **产品定制有正式缝**：`SettingsDialogFactory`（open service）、`ToolWindowLayoutProfileProvider`、`WelcomeScreenProvider`、主题/图标 patcher、产品插件集合等。
5. **生命周期/线程/数据流规则明确**：`Disposer`、UI/BGT、上下文快照/规则、设置会话（selected/modified/errors）、工具窗懒创建/可用性/布局 profile/迁移版本。
6. **设计令牌/主题元数据**：UI 主题 JSON + metadata（key 描述/source/since/deprecated）+ 命名色/缩放/CurrentTheme；编辑器配色方案独立。
7. **可测试/可扩展**：EP 贡献/撤回、上下文、Presentation、Configurable 生命周期、布局 profile、编辑器 provider、主题 token 覆盖都有契约测试；插件可贡献同一套 UI 扩展。

---

## 2. keyide 现状与差距（照搬视角）

### 2.1 现状

- 根包 `src/` 持有几乎全部 UI：`workspace.rs`（1138 行，根视图 + 30+ 动作处理器 + 布局保存 + 弹层/对话框宿主）、`dock/*`（停靠/工具窗/拖拽/持久化/皮肤/面板，约 7000+ 行）、`chrome/*`（标题栏/竖条/状态栏，约 1800 行）、`action/*`（动作/载体/IDEA 菜单抄表/键位/命令面板，约 5000 行）、`settings/*`（设置窗口 + 静态 213 节点目录 + 写死内置页，约 6000 行）、`theme/*`（IDEA 主题 JSON/令牌/图标/渐变，约 3900 行）、`editor_session.rs`（3102 行）等。
- `crates/keyide-ui` 只有 `runtime.rs`/`dialogs.rs`/`notifications.rs`（约 530 行）：gpui-kit Runtime 适配、AlertDialog 宿主、通知事件流。
- 平台已有种子契约：`contract.rs`、`commands.rs`（`CommandContribution/CommandAvailability/CommandPlace/CommandContext`，但只有 4 个字符串 data key + `native_app_mut`）、`tool_windows.rs`（`ToolWindowDescriptor`，无工厂/可用性/布局 profile）、`settings_pages.rs`（`Configurable` 仅 4 种字段、无 group/自定义页/搜索贡献者）、`dialogs.rs`、`status_bar.rs`、`notifications.rs`、`appearance.rs`（`THEME_PACKAGE_EP`/`ICON_THEME_PACKAGE_EP`）、`keymap.rs`、`window_sessions.rs`。
- 现有结构是“按 IDEA 截图逐块做出来的纵向切片”，不是 UI 框架：`Workspace` 是 god view；`dock/panels.rs::factory_for(name)` 按名字 match 产品面板；`dock/tool_windows.rs` 把布局状态挂在 `WorkspaceHandle`；`action` 两套模型 + `catalog.rs` 写死 IDEA 菜单；`settings` 的 `NodeKind` + `content.rs` match 写死所有内置页，`SettingsView` 持有 run/debug/test/language_servers/keymap/plugin_pages 业务草稿；`theme` 是 IDEA 专用结构且视图直接 `crate::theme::*`；`editor_session.rs` 混合视图与会话/LSP/PSI；`plugin/mod.rs` 把 `TOOL_WINDOW_EP` 投影成带产品工厂的 `Registry`。

### 2.2 对照 IntelliJ 的关键缺口

| IntelliJ 机制 | keyide 现状 | 需要照搬补齐 |
| --- | --- | --- |
| `DataContext`/`UiDataProvider`/`DataKey`/`UiDataRule` | 无通用 UiContext；`CommandContext` 只有 application/project/place/4 个字符串 data/native_app_mut | 类型安全 `DataKey`/`UiContext`/`UiDataProvider`/`DataSink`/`DataSnapshot`/`UiDataRule` EP；焦点链快照；动作/设置/工具窗/编辑器都用它 |
| `AnAction`/`ActionGroup`/`Presentation`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionUpdateThread`/`ActionPromoter` | 平台 `commands.rs` + 产品 `src/action` 两套；`Entry::Live` 持 gpui `Box<dyn Action>`；IDEA 菜单写死；无 Presentation 更新模型 | 1:1 动作接口与实现；所有载体共用；`plugin.xml` 风格动作/组声明；BGT/UI 更新会话映射 |
| `ToolWindowEP`/`ToolWindowFactory`/`ToolWindowManager`/`ToolWindow`/`ContentManager`/`Content`/`ToolWindowPane`/Stripe/Header/DnD/`ToolWindowLayoutProfileProvider` | 基于 gpui-kit 自建 `dock/*`；`ToolWindowDescriptor` 无工厂/可用性/layout profile；面板工厂按名 match；布局状态在 `WorkspaceHandle` | keyide-ui 完整 ToolWindow 框架（懒创建/可用性/内容 tabs/锚点/split/浮窗/最大化/拖拽/布局 profile/迁移/持久化/事件）；产品只给描述/工厂/布局 profile/专属面板 |
| `FileEditorManager`/`FileEditor`/`TextEditor`/`Editor`/`EditorFactory`/`EditorsSplitters`/`EditorWindow`/`FileEditorProvider`/`EditorNotificationProvider` | `editor_session.rs` 3102 行混合会话/视图；`dock/editor.rs` 手写标签/编辑区；无 FileEditorProvider/通用 EditorArea | keyide-ui 完整 Editor 区框架（模型/标签/分屏/自定义编辑器/通知/导航历史/状态恢复）；`EditorSession` 退为 host/适配器 |
| `Configurable`/`ConfigurableEP`（id/groupId/parentId/groupWeight/displayName/key/bundle/instance/provider/nonDefaultProject/dynamic/children/treeRenderer…）/`ConfigurableGroup`/`SettingsDialog`/`SettingsNonModalDialog`/`SettingsDialogFactory`/`ConfigurableEditor`/`SettingsTreeView`/`SettingsSearch`/`OptionsEditorContext`/`OptionsEditorColleague`/`SettingsEditor`/`ShowSettingsUtil` | 平台 `Configurable` 只有 4 字段；产品 `NodeKind` 写死页面；静态 213 节点目录；`SettingsView` 持业务字段 | 1:1 设置框架；所有页（含 Appearance/Keymap/Plugins/Run/Debug/Test 等）EP/产品数据；通用设置窗口/会话/搜索/校验/Apply；产品只提供目录数据/页面实现 |
| `DialogWrapper`/`DialogPanel`/`DialogValidation`/`ComponentValidator`/`JBPopupFactory`/`ListPopup`/`PopupChooserBuilder`/`Messages` | 平台 `DialogService`/AlertDialog 适配；无 DialogPanel/通用校验/弹层工厂 | 1:1 对话框/弹层/校验语义；宿主 gpui-kit 实现（必要时 gpui_ext 兜底）；产品自定义对话框走同一模型 |
| `NotificationGroup`/`NotificationService`/`StatusBarWidgetFactory`/`StatusBarWidget`/`WelcomeScreenProvider` | 平台有 EP/服务；keyide-ui 只有通知事件流；无通用状态栏/欢迎屏宿主 | 通用通知 balloon/中心、状态栏宿主/widget 生命周期、欢迎屏宿主/provider |
| `UITheme`/`UIThemeMetadata`/`LafManager`/`JBColor`/`JBUI`/`CurrentTheme`/`IconLoader`/`IconDescriptor`/`IconPathPatcher`/`AllIcons`/`EditorColorsScheme` | `src/theme` IDEA 专用结构；无 token metadata/通用主题服务；视图直接 `theme::*`；图标字节分散 | keyide-ui 通用设计系统/主题/Laf/图标/缩放；产品只提供主题值/图标资产；编辑器配色独立 |
| `JB*` 组件、`FormBuilder`、Kotlin UI DSL、`ComponentValidator` | 各视图手写 `div()`+魔法 `px()`；无通用表单/校验/组件层 | keyide-ui 组件/表单/DSL（薄封装 gpui-kit，不 fork）；统一 token/焦点/键盘/无障碍/i18n |
| `plugin.xml` 声明式 UI 扩展 | 平台 `Plugin`/`PluginContext` + 运行时 manifest 已有，但 UI 贡献 DTO/EP 不完整 | 补齐 UI 贡献 DTO/EP/sink：actions/groups/toolwindow/configurable/statusbar/notification/welcome/fileEditor/editorNotification/uiDataRule/search.optionContributor/themeMetadata/iconTheme 等；静态/运行时同语义 |

---

## 3. 照搬对照表（IntelliJ → keyide）

> 说明：表内 keyide 目标位置为最终归属；切片施工时可按依赖先后逐步迁入。`keyide-platform::ui` 只放无 gpui-kit/gpui 类型；返回 gpui-kit 视图/组件的 trait 与实现放 `keyide-ui`（默认 gpui-kit，gpui 仅 `gpui_ext/` 受限兜底）；运行时插件只能声明中性 DTO/Schema 页/RPC 内容，不能直接实现 gpui-kit 工厂（可信编译期插件/产品包可以）。
>
> UIF-0 起施工 parity checklist（含状态/切片/验证、命名/API/impl 规则、UI 现状→目标归属表）见 `docs/2026-12-19-ui-framework-parity-checklist.md`；基线记录见 `docs/2026-12-19-ui-framework-uif0-baseline.md`。

### 3.1 DataContext / UiDataProvider / 动作系统

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `DataKey<T>` | 类型安全 key，静态注册/按名查找 | `keyide-platform::ui::data::DataKey<T>`（`const fn new(id)`；兼容旧字符串 key 常量） |
| `DataContext` / `DataProvider` | 按上下文链取数据；动作/组件只读 | `keyide-platform::ui::data::{DataContext, DataProvider}` trait；`SimpleDataContext`/`CustomizedDataContext` 在 `keyide-ui::data` |
| `UiDataProvider` / `DataSink` / `DataSnapshot` / `UiDataRule` | UI 快照由组件链提供；规则 EP 补充；后台规则；不可覆盖已有数据 | `keyide-platform::ui::data` 定义 trait/EP（`keyide.uiDataRule`）；`keyide-ui::data` 组装焦点链快照/应用规则 |
| `ActionUpdateThread` / `UpdateSession` | BGT 优先，EDT 仅 UI；后台更新有读访问保证 | `ActionUpdateThread::{Background, Ui}` + 更新会话；gpui-kit 映射：后台 `Runtime` 会话持不可变 `UiContext` 快照，结果按代际回到 UI；UI 线程只读 UI 状态 |
| `AnAction` / `AnActionEvent` / `Presentation` | 模板 Presentation + 每 place 副本；`update` 改状态；`actionPerformed` 执行；`getActionUpdateThread`；`isDumbAware`；图标/文本/描述/enabled/visible/checked/toggle/popup | `keyide-platform::ui::action::{AnAction, ActionGroup, AnActionEvent, Presentation, ActionUpdateThread, ActionPlaces, ActionPromoter, ActionUpdateThreadAware, AnActionWrapper}`；`keyide-ui::actions` 实现计算/缓存/更新会话 |
| `ActionGroup` / `DefaultActionGroup` / `ActionRef` / `add-to-group` | 动作树/菜单组/占位/引用/相对排序；可搜索 | 平台动作/组贡献 DTO + `keyide-ui::actions::MenuModel/ToolbarModel`；组树数据由插件/产品声明 |
| `ActionManager` / `ActionToolbar` / `ActionPopupMenu` | 注册/替换/按 id 查找动作；由 group+place 创建工具栏/弹出菜单；`ActionPlaces` 区分载体 | `keyide-platform::ui::action::{ActionManager, ActionToolbar, ActionPopupMenu}` trait；`keyide-ui::actions` 实现（`ActionManagerImpl`/`ActionToolbarImpl`/`ActionPopupMenuImpl`） |
| `ActionPromoter` / `ActionPlaces` / `ActionUpdateThreadAware` | 动作提升/排序/位置/更新线程 | 平台 trait + EP；keyide-ui 实现 |
| `AnAction` 图标/文本 i18n/快捷键 | `Presentation` 动态 supplier、`ShortcutSet`、keymap 绑定 | 平台 `IconSource`/i18n key；`KeymapService`/`KEYMAP_EP` 绑定 action id；keyide-ui 渲染 |
| `plugin.xml` `<actions>/<action>/<group>/<add-to-group>` | 动作/组声明式注册、排序、挂载点 | 平台 UI 贡献 DTO（`ActionContribution`/`ActionGroupContribution`）+ `ContributionPipeline` sink；静态插件 builder，运行时 manifest v2/v3 同 DTO |

### 3.2 Workbench / Window / ToolWindow

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `WindowManager` / `WindowManagerImpl` / `IdeFrame` / `IdeFrameEx` | 按工程/窗口管理 frame；窗口标题/状态/图标；多窗口 | `keyide-platform::ui` 窗口/会话 DTO；`keyide-ui::workbench::{WindowManager, IdeFrame, WindowSession}` |
| `ProjectFrameHelper` / `IdeFrameImpl` / `IdeRootPane` / `ContentLayout` / `IdeGlassPane` | Frame 组合根：标题栏/项目标签/工具栏/工具窗区/编辑区/状态栏/glass pane；实现 `UiDataProvider` | `keyide-ui::workbench::{ProjectFrameHelper, IdeRootPane, ContentLayout, IdeGlassPane, Workbench, WorkbenchConfig}` |
| `ToolWindowEP`（EP `com.intellij.toolWindow`） | `id`/`anchor`/`icon`/`factoryClass`/`secondary`/`canCloseContents`/`doNotActivateOnStart`/`conditionClass` | `keyide-platform::ui::toolwindow::ToolWindowEP` 描述符 + EP `keyide.toolWindow`（扩展既有 `TOOL_WINDOW_EP`；保留旧 `ToolWindowDescriptor` 兼容） |
| `ToolWindowFactory` | 懒初始化 `createToolWindowContent(project, toolWindow)`；`isApplicableAsync`/`shouldBeAvailable`/`anchor`/`icon` | `keyide-ui::tool_windows::ToolWindowFactory`（gpui-kit 面向，可信编译期插件/产品包实现；必要时 gpui_ext 兜底）；可用性/条件描述符在中性层 |
| `ToolWindowManager`（Project 服务） | 注册/查询/激活/显示/隐藏/最大化/浮窗/类型/锚点/split/auto-hide/balloon/监听器 | `keyide-platform::ui::toolwindow` 服务契约；`keyide-ui::tool_windows::ToolWindowManager` 按窗口/工程实现（替代 `WorkspaceHandle.tool_layout`/Global） |
| `ToolWindow` | `id`/`isActive`/`activate`/`isVisible`/`show`/`hide`/`anchor`/`split`/`autoHide`/`type`/`icon`/`title`/`isAvailable`/`setAvailable`/`getContentManager`/`getDecorator` | `keyide-ui::tool_windows::ToolWindow`；内部持状态/内容管理器/事件 |
| `ContentManager` / `Content` / `ContentFactory` | 工具窗内多标签页；内容显示名/图标/组件/焦点/释放/关闭；选择/历史 | `keyide-ui::tool_windows::{ContentManager, Content, ContentFactory}`；gpui-kit 视图句柄/实体 |
| `ToolWindowPane` / `Stripe` / `StripeButton` / `ToolWindowStripeManagerImpl` / `ToolWindowPaneNewButtonManager` / `ToolWindowHeader` / `ToolWindowDragHelper` / `ToolWindowDropArea` / `ContentLayout` | 工具窗 UI 实现：竖条按钮/更多按钮/主副组/头部/标签/拖拽/停靠/按钮管理 | `keyide-ui::tool_windows` 对应组件/管理器；gpui-kit 提供底层 dock/拖拽，keyide-ui 实现 IntelliJ 语义 |
| `ToolWindowLayoutProfileProvider`（EP `com.intellij.toolWindowLayoutProfileProvider`） | 按 `profileId`/newUI 提供 `DesktopLayout`；`applyMode`（`SEED_ONLY`/`FORCE_ONCE`）+ `migrationVersion` | `keyide-platform::ui::toolwindow::{LayoutProfileDescriptor, LayoutApplyMode}` + EP `keyide.toolWindowLayoutProfileProvider`；`keyide-ui::tool_windows::ToolWindowLayoutProfileService`；IDEA profile 数据在产品包 |
| `ToolWindowDefaultLayoutManager` / `ProjectFrameToolWindowLayout` / `ToolWindowStateProjectService` / `WindowState` | 默认布局/每工程布局持久化/恢复/迁移 | `keyide-ui::tool_windows::layout`/`persistence`；持久化经平台 `SettingsStore`/`WindowSessionService`（不直接 `std::fs`） |
| `ToolWindowManagerListener` / 事件 | 工具窗注册/显示/隐藏/选择/布局变化 | 平台 `Topic`/`MessageBus` 或 keyide-ui 事件流；owner 释放 |

### 3.3 Editor 区

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `FileEditorManager` / `FileEditorManagerEx`（Project 服务） | 打开/关闭文件；`FileEditorComposite`（一文件多编辑器）；异步 `requestOpenFile`；导航历史；分屏/窗口；`FileEditorManagerListener` | `keyide-platform::ui::editor` 服务契约/DTO；`keyide-ui::editor::FileEditorManager` 实现（按窗口/工程）；替代 `editor_session.rs` 的通用标签/打开逻辑 |
| `FileEditor` / `TextEditor` | `getComponent`/`getName`/`getState`/`setState`/`isModified`/`isValid`/`selectNotify`/`deselectNotify`/`getActions`/`dispose` | `keyide-ui::editor::{FileEditor, TextEditor}` trait（gpui-kit 视图/实体） |
| `FileEditorProvider`（EP `com.intellij.fileEditorProvider`） | 按文件选择/创建 `FileEditor`；`accept`/`createEditor`/`getPolicy`/`disposeEditor` | `keyide-platform::ui::editor::FileEditorProviderDescriptor` + EP `keyide.fileEditorProvider`；`keyide-ui::editor` 工厂注册/选择/释放；产品专属编辑器（Diff 等）产品包贡献 |
| `EditorNotificationProvider`（EP `com.intellij.editorNotificationProvider`） | 文件顶部通知/Banner；条件/动作/收集 | 平台描述符 + EP `keyide.editorNotificationProvider`；`keyide-ui::editor::EditorNotification` 渲染 |
| `EditorWindow` / `EditorsSplitters` / `EditorTabbedContainer` / `EditorTabs` | 分屏/标签组/标签条/拖拽/激活/历史/空态 | `keyide-ui::editor::{EditorWindow, EditorsSplitters, EditorTabbedContainer, EditorTabs}` |
| `Editor` / `EditorEx` / `EditorFactory` | 数据源（Document/Project/VirtualFile/EditorKind）；状态（Settings/Caret/Selection/viewer/insert/column/oneLine/disposed）；外观（ColorsScheme/Scrolling/SoftWrap/Folding/Highlighter/Markup/Indents/Inlay）；可视部分（component/contentComponent/gutter/header/border/insets）；鼠标/坐标转换/事件 | `keyide-ui::editor::{Editor, EditorEx, EditorFactory}` 作为 gpui-kit 编辑器的适配/宿主：暴露同语义模型/组件/监听；底层文本渲染继续用 gpui-kit，不重写文本引擎 |
| `CaretModel` / `SelectionModel` / `FoldingModel` / `MarkupModel` / `InlayModel` / `SoftWrapModel` / `ScrollingModel` / `IndentsModel` | 光标/选区/折叠/标记/Inlay/软换行/滚动/缩进模型 | `keyide-ui::editor` 对应 trait/实现（桥接 gpui-kit 的选区、装饰、折叠、inlay、gutter 能力；缺的能力补 gpui-kit 或薄适配） |
| `EditorColorsScheme` / `EditorColorsManager` / `EditorHighlighter` / `TextAttributesKey` | 编辑器配色方案独立于 UI 主题；高亮层；文本属性 key | `keyide-platform::ui::editor` 元数据/DTO；`keyide-ui::editor::colors`；语法配色由语言/产品提供 |
| `EditorEventMulticaster` / `EditorFactoryListener` / `EditorActionHandler` / `TypedAction` | 编辑器事件广播；动作处理器；键入动作 | `keyide-ui::editor::events/actions`；与 UIF-1 动作/上下文打通 |
| `FileEditorState` / `EditorAreaState` / `OpenFileDescriptor` | 编辑器状态保存/恢复；打开定位 | `keyide-platform::ui::editor` DTO；`keyide-ui::editor::state`；窗口会话/项目状态持久化 |

### 3.4 Settings 框架

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `Configurable` / `UnnamedConfigurable` | `createComponent`/`isModified`/`apply`/`reset`/`disposeUIResources`/`getDisplayName`/`getPreferredFocusedComponent`/`validate` | `keyide-ui::settings::Configurable` trait（gpui-kit 视图创建/生命周期）；中性元数据 `ConfigurableEP` 在平台 |
| `ConfigurableEP` | `id`/`groupId`/`parentId`/`groupWeight`/`displayName`/`key`/`bundle`/`instance`/`provider`/`nonDefaultProject`/`dynamic`/`childrenEPName`/内嵌 `children`/`treeRenderer`/`searchableInActions` | `keyide-platform::ui::settings::ConfigurableEP` 描述符 + EP `keyide.applicationConfigurable`/`keyide.projectConfigurable`；`ContributionPipeline` sink；运行时插件投影到同描述符（Schema 页） |
| `ConfigurableProvider` | 延迟创建 `Configurable`（`createConfigurable`） | `keyide-ui::settings::ConfigurableProvider` trait；平台 provider 描述符 |
| `ConfigurableGroup` / `Configurable.Composite` | 设置树分组/复合页/子页 | `keyide-platform::ui::settings::ConfigurableGroup` 描述符/EP `keyide.settingsGroup`；`keyide-ui::settings` 构建树 |
| `SearchableConfigurable` / `search.optionContributor` | 设置页 id/关键词/可搜索选项贡献 | `keyide-platform::ui::settings::SearchableConfigurable` 元数据 + `SearchableOptionContributor` EP `keyide.search.optionContributor`；`keyide-ui::settings::search` |
| `SettingsDialog` / `SettingsNonModalDialog` / `SettingsDialogFactory` / `SettingsNonModalDialogFactory` | 模态/非模态设置窗口、单实例复用、open service 可被产品覆盖、`ShowSettingsUtil` 入口 | `keyide-ui::settings::{SettingsDialog, SettingsNonModalDialog, SettingsDialogFactory, SettingsNonModalDialogFactory, ShowSettingsUtil}`；产品包可覆盖 factory |
| `ConfigurableEditor` / `ConfigurableController` / `SettingsTreeView` / `SettingsSearch` / `SettingsFilter` / `ConfigurablesListPanel` / `SettingsFrameMembers` / `SettingsFrameProjects` / `SettingsProjectTabs` | 设置窗口布局/树/搜索/过滤/历史/导航/页脚/项目作用域/校验/Apply | `keyide-ui::settings` 对应模块；gpui-kit 实现（必要时 gpui_ext 兜底）；树/搜索/历史/页脚/校验/Apply 事务完整语义 |
| `OptionsEditorContext` / `OptionsEditorColleague` | 当前页/修改集合/错误集合/父子映射；选中/变脏/错误变化通知（异步） | `keyide-ui::settings::{SettingsSession/OptionsEditorContext, OptionsEditorColleague}`；修改/错误/选中事件；异步任务可取消 |
| `SettingsEditor` / `SettingsEditorProvider`（自定义页编辑器） | 某些页替换为自定义编辑器（如 Keymap） | `keyide-ui::settings::SettingsEditor` trait + 注册表；平台描述符；产品 Keymap 页实现 |
| `ConfigurableWrapper` | 包装 EP 页面/动态子页 | `keyide-ui::settings::ConfigurableWrapper` |
| 平台内置设置页（Appearance/Keymap/Plugins/Notifications/General/Date/Language…） | 全部通过 `applicationConfigurable`/`projectConfigurable` 注册 | keyide 内置页全部改为 EP/产品数据贡献；IDEA 213 节点目录变产品数据；删除 `NodeKind` 硬编码 |

### 3.5 Dialog / Popup / Notification / StatusBar / Welcome

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `DialogWrapper` / `DialogWrapperPeer` | 对话框生命周期：center/south panel、`createActions`、`init`、`doValidate`、`doOKAction`/`doCancelAction`、错误文本、preferred focus、帮助、modality、`show`/`showAndGet`、Disposer | `keyide-ui::dialogs::{DialogWrapper, DialogWrapperPeer}`（gpui-kit 窗口/模态栈；必要时 gpui_ext 兜底）；平台 `DialogService`/`DialogRequest` 兼容 |
| `DialogPanel` | `registerValidators`、`validationsOnInput`/`validationsOnApply`、`apply`/`reset`/`isModified` 回调、集成子面板、`preferredFocusedComponent` | `keyide-ui::dialogs::DialogPanel` + `DialogValidation`/`ValidationInfo`/`ComponentValidator`；通用表单/设置页复用 |
| `Messages` / `JBPopupFactory` / `ListPopup` / `PopupChooserBuilder` / `Balloon` / `BalloonBuilder` | 标准消息框、popup 工厂、列表弹层、选择器、气泡通知 | `keyide-ui::dialogs::Messages`；`keyide-ui::popups::{JBPopupFactory, ListPopup, PopupChooserBuilder, Balloon, BalloonBuilder}`（gpui-kit 实现；必要时 gpui_ext 兜底） |
| `NotificationGroup`（EP）/`NotificationGroupManager`/`Notification`/`Notifications`/`NotificationService` | 通知组声明、通知发送/动作/监听、balloon/中心/状态栏入口 | 平台现有 `NotificationGroup`/`NotificationService`/EP 扩展；`keyide-ui::notifications` 实现 balloon/通知中心；产品数据（IDEA 通知组）产品包贡献 |
| `StatusBarWidgetFactory`（EP `com.intellij.statusBarWidgetFactory`）/`StatusBarWidget`/`StatusBar`/`StatusBarManager` | widget 工厂：`id`/`getDisplayName`/`isAvailable`/`createWidget`/`disposeWidget`/`canBeEnabledOn`；状态栏宿主/显隐/持久化 | 平台 `StatusBarWidgetFactory` 描述符 + EP `keyide.statusBarWidgetFactory`；`keyide-ui::status_bar::{StatusBar, StatusBarWidgetsManager}`；产品状态项由产品包贡献 |
| `WelcomeScreenProvider`（EP `com.intellij.welcomeScreen`）/`WelcomeScreen` | 欢迎屏提供者/实现；产品欢迎屏内容；非模态欢迎屏/onboarding | 平台描述符 + EP `keyide.welcomeScreen`；`keyide-ui::welcome::{WelcomeScreen, WelcomeScreenProvider}`；IDEA 欢迎屏/onboarding 产品包贡献 |

### 3.6 Theme / Icons / Components / UI DSL

| IntelliJ 类型/机制 | 关键语义 | keyide 目标 |
| --- | --- | --- |
| `UIThemeMetadata` / `UIKeyMetadata` | 主题 key 元数据：`key`/`description`/`source`/`since`/`deprecated` | `keyide-platform::ui::theme::{ThemeTokenMetadata, TokenKind}` + EP/主题包 metadata；`keyide-ui::design` 校验/查询/覆盖测试 |
| `UITheme` / `UIThemeBean` / `UIThemeLookAndFeelInfo` / `LafManager` / `UIThemeProviderListManager` | theme JSON（palette/UI colors/background/icon patcher）加载/应用/切换/监听；Laf 管理 | `keyide-ui::design::{UITheme, UIThemeBean, LafManager, UIThemeLookAndFeelInfo, UiThemeProviderListManager}`；产品主题 JSON 值在产品包 |
| `JBColor` / `NamedColorUtil` / `UIUtil` / `ColorUtil` | 命名色随主题解析；颜色工具 | `keyide-ui::design::{UiColor, NamedColor, ColorUtil, UiUtil}`；组件只用 token/命名色 |
| `JBUI` / `JBUIScale` / `JBValue` / `JBInsets` / `JBUI.Borders` / `JBUI.CurrentTheme` | DPI 缩放/insets/border/当前主题 typed 访问器 | `keyide-ui::design::{UiMetrics, UiScale, UiValue, UiInsets, UiBorders, CurrentTheme}` |
| `IconLoader` / `IconDescriptor` / `IconPathPatcher` / `SvgElementColorPatcherProvider` / `AllIcons` | 逻辑图标描述符/加载/主题颜色 patch/产品图标包/生成图标表 | `keyide-platform::ui::theme::{IconDescriptor, IconSource}`；`keyide-ui::design::{IconLoader, IconRegistry, IconPathPatcher, SvgColorPatcher, AllIcons}`；产品 icon pack 产品包贡献 |
| `JB*` 组件（`JBTextField`/`JBCheckBox`/`JBComboBox`/`JBTable`/`JBList`/`JBScrollPane`/`JBTabs`/`SearchTextField`/`JBPanel`…） | 统一主题/缩放/键盘/无障碍的组件 | `keyide-ui::components::{UiTextField, UiCheckBox, UiComboBox, UiTable, UiList, UiScrollPane, UiTabs, SearchTextField, …}`（薄封装 gpui-kit；不 fork） |
| `FormBuilder` / Kotlin UI DSL（`panel`/`row`/`cell`/`titledSeparator`/`collapsibleRow`/`grid`/validation） | 声明式表单布局/校验/状态 | `keyide-ui::components::forms::{FormBuilder, UiDsl}`（Rust builder/macro 等价）；`ComponentValidator` |
| `@Nls` / `DynamicBundle` / `BundleBase` | 本地化/占位符/消息包 | 平台 `i18n.rs` 已有 `I18N_BUNDLE_EP`/`I18nService`；UI API 统一 `NlsString`/`DynamicBundle` 等价；产品文案产品包 |
| `Disposer` / `@RequiresEdt` / `ClientProperty` / `AccessibleContextAccessor` | 生命周期/线程标注/组件属性/无障碍 | 平台 `Disposer`/`Runtime` 已有；keyide-ui 组件集成 `Disposable` scope、线程断言、组件属性、无障碍角色/标签 |

### 3.7 扩展点 / 插件声明目录（目标）

| IntelliJ EP / plugin.xml 元素 | keyide EP / 贡献 DTO（目标） | 说明 |
| --- | --- | --- |
| `com.intellij.toolWindow` / `<toolWindow>` | `keyide.toolWindow` / `ToolWindowEP` | id/anchor/icon/factory/condition/secondary/canCloseContents/doNotActivateOnStart |
| `com.intellij.applicationConfigurable` / `projectConfigurable` / `<applicationConfigurable>`/`<projectConfigurable>` | `keyide.applicationConfigurable` / `keyide.projectConfigurable` / `ConfigurableEP` | 全部属性见 §3.4；运行时插件 Schema 页走同一投影 |
| `com.intellij.settingsGroup`（若有，按 ConfigurableGroup 实现） | `keyide.settingsGroup` / `ConfigurableGroupDescriptor` | 分组数据/顺序/父组/图标/关键词 |
| `com.intellij.statusBarWidgetFactory` | `keyide.statusBarWidgetFactory` / `StatusBarWidgetFactoryDescriptor` | id/displayName/availability/order/side |
| `com.intellij.notificationGroup` | `keyide.notificationGroup` / `NotificationGroupDescriptor` | id/displayType/bundle/key/actions |
| `com.intellij.welcomeScreen` | `keyide.welcomeScreen` / `WelcomeScreenProviderDescriptor` | 产品欢迎屏/onboarding |
| `com.intellij.fileEditorProvider` | `keyide.fileEditorProvider` / `FileEditorProviderDescriptor` | 文件条件/kind/priority/factory key |
| `com.intellij.editorNotificationProvider` | `keyide.editorNotificationProvider` / `EditorNotificationProviderDescriptor` | 条件/通知内容/动作 |
| `com.intellij.uiDataRule` | `keyide.uiDataRule` / `UiDataRule` | 上下文快照规则 |
| `com.intellij.search.optionContributor` | `keyide.search.optionContributor` / `SearchableOptionContributor` | 设置搜索贡献 |
| `com.intellij.toolWindowLayoutProfileProvider` | `keyide.toolWindowLayoutProfileProvider` / `LayoutProfileDescriptor` | profile/layout/applyMode/migrationVersion |
| `<actions>/<action>/<group>/<add-to-group>` | `ActionContribution`/`ActionGroupContribution` DTO + `keyide.action`/`keyide.actionGroup` sink | 动作/组声明式注册、排序、挂载点 |
| `themeMetadata` / 主题包 / `iconTheme` | 现有 `THEME_PACKAGE_EP`/`ICON_THEME_PACKAGE_EP` 扩展 metadata/icon 描述 | 产品主题/图标包贡献；主题 key 元数据 |
| `keymap` 方案/绑定 | 现有 `KEYMAP_EP` 扩展 `KeymapScheme`/绑定 | 动作 id 与键位解耦，载体共用 |

> 实现要求：静态插件（编译期 Rust）通过 `PluginContext`/typed builder/`ContributionBatch` 填同一套 DTO；运行时插件通过 manifest v2/v3 JSON 填同一套 DTO，经 `ContributionPipeline` sink 校验/应用/回执/撤回；owner/禁用/卸载清理一致。

### 3.8 线程 / 生命周期 / 数据流映射

| IntelliJ | keyide 映射 |
| --- | --- |
| EDT（UI 线程） | gpui-kit 主线程；所有 UI 状态/`Entity`/`Window` 只在主线程读写 |
| BGT / 后台更新 | `Runtime`/`TaskService` 后台任务；`ActionUpdateThread::Background` 更新会话在后台读取不可变 `UiContext` 快照，结果按 generation/version 回主线程应用 |
| ReadAction / WriteAction | 不复制锁；模型用不可变快照（`DocumentSnapshot`/`PsiFile`/`IndexSnapshot`）+ 版本/代际；后台读快照，UI 提交经平台服务/`DocumentService` 串行化 |
| `ModalityState` / `TransactionGuard` | `Workbench`/`DialogWrapper` 模态栈与输入拦截；文档/UI 事务校验（按需） |
| `Disposer` 父子释放 | 平台 `Disposer`/`PluginScope`/窗口/工程作用域；UI 组件/订阅/任务/进程挂 scope，关闭/卸载级联释放 |
| `MessageBus`/监听器/协程 `StateFlow` | 平台 `MessageBus`/`Topic` + gpui-kit `Entity`/`observe`/`Task` + `futures` 通道；UI 事件按 owner 清理 |
| `DumbService`/`IndexNotReadyException` | 平台 `Readiness`；动作 `Presentation`/页面/工具窗按 Readiness 禁用/排队/降级；`DumbAware` 等价能力标记 |

---

## 4. 切片路线（重做版）

| 顺序 | 切片 | 主题 | 主要产物 | 依赖 | 里程碑 |
| --- | --- | --- | --- | --- | --- |
| 1 | **UIF-0** | 基线与照搬清单 | 本文档对照表/parity checklist、UI 现状→目标归属表、keyide-ui 边界测试、IDEA/minimal 视觉基线、命名/API/impl 规则 | — | M1 |
| 2 | **UIF-1** | Core UI API + DataContext + Action/Presentation/载体 | `keyide-platform::ui::{data,action}`；`keyide-ui::data/actions`；`ActionManagerImpl`/`ActionToolbarImpl`/`ActionPopupMenuImpl`/`ActionPromoter`/更新会话；菜单栏/主工具栏/右键/命令面板/工具窗菜单载体；`plugin.xml` 风格动作/组 DTO/sink；IDEA 菜单目录/动作处理器迁为贡献；旧 `src/action` 兼容适配 | UIF-0 | M1 |
| 3 | **UIF-2** | 设计系统 + 组件/UI DSL + Dialog/Popup 基础 | `keyide-platform::ui::theme` metadata/icon 描述；`keyide-ui::design`（UITheme/LafManager/UiColor/UiMetrics/CurrentTheme/IconLoader/IconPathPatcher/AllIcons）；`components`（Ui* 组件/FormBuilder/UiDsl/ComponentValidator）；`dialogs`（DialogWrapper/DialogPanel/DialogValidation/Messages）；`popups`（JBPopupFactory/ListPopup/PopupChooserBuilder/Balloon）；IDEA 主题值/图标适配产品包；真实消费者：设置插件页/对话框 | UIF-0/1 | M1 |
| 4 | **UIF-3** | Workbench + ToolWindow 框架 | `keyide-platform::ui::toolwindow`（ToolWindowEP/LayoutProfileDescriptor/状态 DTO）；`keyide-ui::workbench`（WindowManager/IdeFrame/ProjectFrameHelper/IdeRootPane/ContentLayout/IdeGlassPane/WorkbenchConfig）；`tool_windows`（ToolWindowManager/ToolWindow/ContentManager/Content/ToolWindowFactory/Stripe/Pane/Header/ButtonManager/DnD/LayoutProfile/DefaultLayout/Persistence/Listeners）；IDEA 壳/停靠迁入；`minimal` 第二消费者 | UIF-1/2 | M2 |
| 5 | **UIF-4** | Editor 区框架 | `keyide-platform::ui::editor`（FileEditorProvider/EditorNotificationProvider/状态 DTO）；`keyide-ui::editor`（FileEditorManager/FileEditorComposite/FileEditor/TextEditor/EditorWindow/EditorsSplitters/EditorTabbedContainer/FileEditorManagerListener/导航历史/分屏；Editor/EditorEx/EditorFactory + Caret/Selection/Folding/Markup/Inlay/SoftWrap/Scrolling/Indents/EditorColorsScheme/EditorColorsManager/EditorHighlighter/EditorEventMulticaster/EditorActionHandler/TypedAction 适配 gpui-kit 编辑器）；`editor_session.rs`/`dock/editor.rs` 拆分适配 | UIF-3 | M2 |
| 6 | **UIF-5** | Settings 框架全 EP 化 | `keyide-platform::ui::settings`（ConfigurableEP 全属性/ConfigurableGroup/SearchableConfigurable/SettingsEditor 描述符/search.optionContributor EP）；`keyide-ui::settings`（SettingsDialog/SettingsNonModalDialog/SettingsDialogFactory/ConfigurableEditor/ConfigurableController/SettingsTreeView/SettingsSearch/ConfigurableWrapper/ShowSettingsUtil/OptionsEditorContext/OptionsEditorColleague/SettingsEditor/表单/Custom 页宿主）；IDEA 213 节点目录变产品数据、内置页全部 EP 化；删 `NodeKind` | UIF-2/3 | M2 |
| 7 | **UIF-6** | Notification / StatusBar / Welcome + 通用面板 | 平台 `notificationGroup`/`statusBarWidgetFactory`/`welcomeScreen` 描述符/EP；`keyide-ui::notifications`（balloon/中心）、`status_bar`（宿主/widget 管理）、`welcome`（WelcomeScreen/Provider/onboarding）；通用面板（Run/Debug/Terminal/Problems/Structure/Notifications/Project Tree/Search）迁入 keyide-ui；产品专属面板留产品包 | UIF-3/5 | M3 |
| 8 | **UIF-7** | IDEA 产品包 + 根包收口 + minimal | 新建 `crates/keyide-product-idea`（品牌/主题值/图标包/默认布局 profile/菜单与设置目录数据/产品专属页面与面板/onboarding/产品约定/WorkbenchConfig）；根 `src/` 只留 `main.rs` + app bootstrap + 产品选择；`keyide-product-minimal`（或根内 minimal 包）复用同一框架 | UIF-3..6 | M3 |
| 9 | **UIF-8**（后续） | AI/插件 UI 扩展与生态 | 编辑器 inline edit/overlay 槽位、AI 聊天/agent 工具窗、上下文提供者、运行时插件声明式/RPC UI 内容与权限、无障碍/性能/UI 插件 SDK/示例 | UIF-7 | 后续 |

里程碑：
- **M1 = UIF-0..UIF-2**：UI API/DataContext/Action 框架 + 设计系统/组件/对话框基础落地；IDEA 外观不变；keyide-ui 边界/契约测试建立。
- **M2 = UIF-3..UIF-5**：Workbench/工具窗、编辑区、设置全部跑在 keyide-ui 上；`minimal` 产品用同一框架；根 `src/` 大幅收薄。
- **M3 = UIF-6..UIF-7**：通知/状态栏/欢迎屏/通用面板完成；IDEA 产品包独立、根 `src/` 只做组合根、minimal 验证。
- **UIF-8** 在 M3 后按 AI/插件需求推进。

---

## 5. 各切片细则

### UIF-0：基线与照搬清单

**目标**：把“照搬对象/目标归属/验收基线”固化，防止迁移漂移和 AI 自创简化框架。

**改动面**
- 本文档对照表补全为施工 parity checklist（每个 IntelliJ 类型/EP 对应 keyide 类型/模块/状态：未开始/迁移中/完成/兼容层）。
- `crates/keyide-ui` 边界测试：
  - 生产源码不得出现 `crate::`（根包）、`keyide_product`、IDEA/JetBrains/产品/生态名称、产品资产 `include_bytes!`、`std::fs`（按 CONVENTIONS 白名单例外）；
  - Cargo 依赖：`keyide-ui` 仅 `keyide-platform` + `gpui-kit`（及批准的通用库）；`keyide-platform` 正式依赖无 `gpui-kit`/`gpui`；产品包不被框架反向依赖；`gpui` 直接依赖只允许 `keyide-ui` 且仅限 `gpui_ext/` 例外并登记，根包/产品包/平台不得直接依赖 `gpui`；
  - gpui-kit 优先规则：扫描 `use gpui::`/`gpui::` 路径只允许 `gpui_ext/` 白名单文件；扫描所有 UI 代码不得绕过 gpui-kit 直接引入 gpui；`gpui_ext` 每个文件/例外必须在“gpui 例外登记表”登记（§10.2），未登记即红；
  - 注入违规源串自测，证明扫描器有效。
- 建立视觉/几何基线：IDEA 主窗/标题栏/竖条/停靠/设置窗/面板头/状态栏现有测试与截图；`minimal` 基线；记录当前测试计数。
- 定义命名/API/impl 规则：IntelliJ 原名→keyide 名映射（`JB*`→`Ui*`）；`keyide-platform::ui` 无 gpui-kit/gpui 类型；gpui-kit 面向 trait/实现放 `keyide-ui`（gpui 仅 `gpui_ext/` 受限兜底）；运行时插件仅 DTO/Schema/RPC。
- 在 `keyide-platform/src/ui/` 与 `keyide-ui/src/` 写好目标模块骨架文档（空模块或仅文档，不引入死代码）。

**真实消费者**：现有全量测试/截图基线（无行为改动）。

**验收**：边界测试通过且注入违规会红；现有全量测试全绿；IDEA 默认外观/资产无变化；parity checklist/映射表落盘。

**不做**：不迁移 UI 代码；不改主题/设置/动作。

---

### UIF-1：Core UI API + DataContext + Action/Presentation/载体

**目标**：照搬 IntelliJ 的 `DataContext/UiDataProvider/DataKey/UiDataRule` 与 `AnAction/ActionGroup/Presentation/ActionManager/ActionToolbar/ActionPopupMenu/ActionPlaces/ActionPromoter/ActionUpdateThread`，统一平台命令与产品动作；菜单栏/主工具栏/右键/命令面板/工具窗菜单/快捷键共用同一模型。

**改动面**
- `keyide-platform/src/ui/data.rs`：
  - `DataKey<T>`、`DataSink`、`DataSnapshot`、`DataProvider`、`UiDataProvider`、`UiDataRule` EP（`keyide.uiDataRule`）、`DataContext` trait；常用 key（`PROJECT`/`WINDOW`/`ACTIVE_EDITOR`/`SELECTION`/`SELECTED_PATH`/`TOOL_WINDOW`/`READINESS` 等）typed 常量；旧 `commands::DATA_*` 常量保留兼容；
- `keyide-platform/src/ui/action.rs`：
  - `AnAction`/`ActionGroup`/`Presentation`/`AnActionEvent`/`ActionUpdateThread`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionPlaces`/`ActionPromoter`/`ActionUpdateThreadAware`/`AnActionWrapper`/`ShortcutSet`/`ActionRef` 等 trait/DTO（语义对齐 IntelliJ：模板 Presentation、每 place 副本、update、actionPerformed、组树、action id、add-to-group/相对排序、可搜索、toggle/checked/visible/enabled/icon/text/description）；
  - 扩展 `commands.rs` 的 `CommandContribution`/`CommandAvailability`/`CommandPlace` 为同一套动作贡献（旧 API 保留兼容/转换）；新增动作/组声明 DTO（`ActionContribution`/`ActionGroupContribution`/`ActionPlacement`/`AddToGroup`）；
  - `ActionUpdateThread` 语义：`Background`（默认/优先）与 `Ui`；后台更新会话持 `UiContext` 不可变快照；不照搬 EDT，映射 gpui-kit 主线程 + `Runtime`。
- `keyide-ui/src/context/` + `data/`：
  - `UiContext` 快照组装：焦点链（focused view → panel/toolwindow → editor → window → project → app）逐层 `UiDataProvider.ui_data(sink)`；`UiDataRule` EP 应用；revision/失效；`SimpleDataContext`/`CustomizedDataContext`/`DataManager` 实现；`DataSink` 类型擦除存储（`TypeId`/`DataKey`）。
  - `ActionManagerImpl`/`ActionToolbarImpl`/`ActionPopupMenuImpl`/`ActionPromoterImpl`；Presentation 计算/缓存（按 context/revision/place；render 中不做重活）；`ActionUpdateThread::Background` 更新会话经 `Runtime` 后台执行、代际丢弃旧结果；`Ui` 在主线程；`Readiness` 禁用/可见性参与。
  - 载体（`keyide-ui::actions::carriers`）：菜单栏（替代 `action/carrier.rs`）、汉堡/展开菜单（替代 `expanded_menu.rs`）、主工具栏、右键菜单、命令面板（替代 `palette.rs` 的 gpui-kit 载体，保留搜索/打分内核）、工具窗 `⋮` 菜单、状态栏动作；统一用 `keyide-ui::components` 菜单/弹出原语（UIF-2 未完成前可先用现有 gpui-kit 组件，UIF-2 再换主题化组件）；
  - Keymap 桥：`KeymapService`/`KEYMAP_EP` 的 `KeymapBinding` 绑定 action id；快捷键、菜单、命令面板、工具栏共用 id/状态；`ActionPromoter` 排序/提升。
- 产品侧：
  - `src/action/catalog.rs` 的 IDEA 菜单/占位动作目录改为产品包数据/EP 贡献（`ActionGroupContribution`/`ActionContribution`/`AddToGroup`）；`views.rs` 的视图组生成逻辑迁入 keyide-ui 动作模型（由工具窗注册/描述生成动作组）；`src/action/mod.rs`/`tree.rs`/`carrier.rs` 等过渡期保留 re-export/适配；
  - `Workspace::on_*` 的 30+ 动作处理器迁为产品命令/动作处理器（按领域拆到产品包/产品模块），`Workspace` 只做 Workbench 组合；`ActionState::bump` 由 `UiContext`/状态 revision 自动驱动（选择、工程、活动 tab、工具窗、Readiness、插件贡献变化）；
  - 静态插件（`PlatformPlugin` 等）与运行时插件（`extension_host`）的 `COMMAND_EP` 贡献统一到动作模型（menu/toolbar/palette/context menu 可见可执行）。
- 真实消费者：IDEA 主菜单/汉堡/命令面板/右键/工具窗菜单/快捷键；插件命令；`minimal` 命令面板。

**验收**
- 同一 action id 在不同载体的 enabled/visible/checked/文本/图标一致（无头/契约测试）；`AnAction::update` 后台会话/代际丢弃/取消测试；
- IDEA 菜单结构/动作表/占位灰显/快捷键/命令面板既有测试保持；
- `keyide-ui` 无 IDEA 目录/名称/产品处理器；`Workspace` 不再承载 30+ 动作处理器；
- `plugin.xml` 风格动作/组 DTO 经 `ContributionPipeline` 应用/回滚/按 owner 撤回；旧 `COMMAND_EP` 兼容。

**不做**：不复制 EDT/ActionUpdateThread Java 实现；不一次性删除旧 `src/action` 兼容层；不做全部 `CustomComponentAction` 变体（按需扩展）。

---

### UIF-2：设计系统 + 组件/UI DSL + Dialog/Popup 基础

**目标**：照搬 IntelliJ 的主题/令牌/图标体系与组件/表单/Dialog 基础；建立 `keyide-ui::design`、`components`、`dialogs`、`popups`；产品主题值/图标资产留产品包。

**改动面**
- `keyide-platform/src/ui/theme.rs`：
  - `ThemeTokenMetadata`（key/kind/description/source/since/deprecated/scope）、`IconDescriptor`/`IconSource`、主题包 metadata/版本/父主题/继承；扩展 `appearance.rs` 的 `THEME_PACKAGE_EP`/`ICON_THEME_PACKAGE_EP`（兼容现有字段）。
- `keyide-ui::design`：
  - `UITheme`/`UIThemeBean`/`UIThemeLookAndFeelInfo`/`LafManager`/`UIThemeProviderListManager`/`UiThemeProvider`：主题 JSON 加载、应用、切换、失败清单/可见降级、监听器；`UIThemeMetadata` 注册/校验（key 必须存在、废弃 key 检测、coverage 测试）；
  - `UiColor`/`NamedColor`/`ColorUtil`/`UiUtil`（命名色随主题解析）；`UiMetrics`/`UiScale`/`UiValue`/`UiInsets`/`UiBorders`/`CurrentTheme`（DPI 缩放/typed 访问器）；
  - `IconLoader`/`IconRegistry`/`IconDescriptor`/`IconPathPatcher`/`SvgColorPatcher`/`AllIcons`（逻辑图标名→资源；产品 icon pack 覆盖；按 token 尺寸/主题颜色渲染）。
  - 编辑器配色独立：`EditorColorsScheme`/`EditorColorsManager`/`TextAttributesKey`（与 UI 主题分开；UIF-4 接入）。
- `keyide-ui::components`（薄封装 gpui-kit，遵守 CONVENTIONS：不 fork/不重造底层控件）：
  - 对应 `JB*` 组件：`UiTextField`/`SearchTextField`/`UiCheckBox`/`UiRadio`/`UiComboBox`/`UiButton`/`UiIconButton`/`UiSplitButton`/`UiTabs`/`UiTable`/`UiList`/`UiTree`/`UiScrollPane`/`UiPanel`/`UiTooltip`/`UiBanner`/`UiEmptyState`/`UiProgress`/`UiBadge`/`UiToast`/`UiSplitter`；
  - 统一 token/焦点/键盘/无障碍/i18n/DPI；缺的通用控件先评估补 gpui-kit 或薄组合；若 gpui-kit 确实无法实现目标效果/交互，才在 `keyide-ui::gpui_ext` 写最小 gpui 适配并登记 §10.2 例外（上游优先）。
- `keyide-ui::components::forms`：
  - `FormBuilder`/`UiDsl`（`panel`/`row`/`cell`/`titledSeparator`/`collapsibleRow`/`grid`/`validation` 的 Rust builder/macro 等价）、`FormRow`/`FormSection`/`ComponentValidator`/`ValidationInfo`/`DialogValidation`；字段 label/description/error/onInput/onApply/dirty/reset 语义对齐。
- `keyide-ui::dialogs`：
  - `DialogWrapper`/`DialogWrapperPeer`（gpui-kit 窗口/模态栈实现（必要时 gpui_ext 兜底）：center/south panel、`createActions`、`init`、`doValidate`、`doOKAction`/`doCancelAction`、错误文本、preferred focus、help、modality、`show`/`showAndGet`、`Disposable`）；平台 `DialogService`/`DialogRequest` 兼容；
  - `DialogPanel`（`registerValidators`/`validationsOnInput`/`validationsOnApply`/`apply`/`reset`/`isModified`/集成子面板/`preferredFocusedComponent`）；`Messages` 标准消息框。
- `keyide-ui::popups`：`JBPopupFactory`（popup/balloon/list popup 工厂）、`ListPopup`、`PopupChooserBuilder`、`Balloon`/`BalloonBuilder`；gpui-kit 实现（复用 gpui-kit popup/overlay 能力；缺能力先上游/再 gpui_ext 兜底）。
- 产品侧：
  - IDEA `src/theme` 的 `IdeTheme`/`resolve`/`loader` 作为产品主题包实现保留（后续迁 `keyide-product-idea`），通过 `ThemeProvider` 适配到通用 `UITheme`/token；IDEA token metadata 补齐；`theme::*` 兼容函数转发；图标 `include_bytes!` 逐步改走 `IconRegistry`/产品 icon pack；
  - 真实消费者：设置插件页 `plugin_page.rs` 迁到通用 `FormBuilder`/组件 + 一个现有对话框迁到 `DialogWrapper`/`DialogPanel`；`SettingsEntryMenu`/菜单载体用通用 popup/组件。

**真实消费者**：插件设置页（静态/运行时）、设置窗口搜索框/按钮/表单、一个通用对话框/确认框、IDEA 主题切换/加载失败测试。

**验收**
- 组件/表单/DialogWrapper/DialogPanel/Popup headless 测试（禁用/焦点/键盘/校验/Apply/Reset/Modified/错误显示/模态栈）；
- 主题 metadata 覆盖/废弃检测/浅色深色切换/加载失败可见；IDEA 截图/几何基线不变；
- `keyide-ui` 无 IDEA token 结构/资产/名称；不新增不允许依赖/不 fork 库；gpui-kit 封装层薄且可测。

**不做**：不重写 gpui-kit 底层控件/文本渲染；不做主题市场/在线下载；不一次性替换所有 `theme::*` 调用点。

---

### UIF-3：Workbench + ToolWindow 框架

**目标**：照搬 IntelliJ 的 `WindowManager`/`IdeFrame`/`ProjectFrameHelper`/`IdeRootPane`/`ContentLayout`/`IdeGlassPane` 与 `ToolWindowEP`/`ToolWindowFactory`/`ToolWindowManager`/`ToolWindow`/`ContentManager`/`Content`/`ToolWindowPane`/Stripe/Header/DnD/布局 profile/持久化；产品只提供 `WorkbenchConfig`、布局 profile、工厂、专属面板。

**改动面**
- `keyide-platform/src/ui/toolwindow.rs`：
  - `ToolWindowEP`（id/anchor/icon/factory key/condition/availability/secondary/canCloseContents/doNotActivateOnStart…）+ EP `keyide.toolWindow`（兼容旧 `TOOL_WINDOW_EP`/`ToolWindowDescriptor`）；
  - `LayoutProfileDescriptor`（id/layout/apply_mode/migration_version/new-ui 维度）+ EP `keyide.toolWindowLayoutProfileProvider`；`ToolWindowState`/`DesktopLayout`/`ContentState` 可序列化 DTO/版本；`ToolWindowManager` 服务契约（不出现 gpui-kit/gpui 类型）。
- `keyide-ui::workbench`：
  - `WindowManager`/`WindowManagerImpl`/`IdeFrame`/`IdeFrameEx`/`ProjectFrameHelper`/`IdeRootPane`/`ContentLayout`/`IdeGlassPane`；`Workbench`/`WorkbenchConfig`（product id/title/logo/theme provider/icon provider/layout profiles/menu model/panel factories/welcome/status bar 配置）；窗口标题/图标/状态/会话绑定/多窗口；启动 gate/焦点恢复/overlay/glass pane/模态层；
  - 标题栏槽/主工具栏槽/工具窗区/中心编辑区槽/状态栏槽/overlay 组合；产品可提供自定义标题栏组件/三态/品牌（IDEA 外观由产品配置/组件/令牌保持）。
- `keyide-ui::tool_windows`：
  - `ToolWindowManager`（按窗口/工程绑定，替代 `WorkspaceHandle.tool_layout`/Global）：注册/查询/激活/显示/隐藏/切换/锚点/split/auto-hide/type/floating/maximized/事件监听；
  - `ToolWindowFactory`（gpui-kit 面向，可信编译期插件/产品包实现；必要时 gpui_ext 兜底；`create_tool_window_content` 懒创建；`is_applicable`/`should_be_available`/anchor/icon）；`ToolWindow`/`ContentManager`/`Content`/`ContentFactory`（多标签页/内容选择/关闭/焦点/Disposer）；
  - `ToolWindowPane`/`ToolWindowHeader`/`Stripe`/`StripeButton`/`ToolWindowStripeManager`/`ToolWindowPaneNewButtonManager`/`ToolWindowDragHelper`/`ToolWindowDropArea`/`ContentLayout`/`ToolWindowDefaultLayoutManager`/`ProjectFrameToolWindowLayout`；基于 gpui-kit dock/拖拽能力实现 IntelliJ 语义；
  - `ToolWindowLayoutProfileService`（按 profileId/newUI 选择 provider、`SEED_ONLY`/`FORCE_ONCE`、migration version）；默认布局 seed/持久化/恢复/迁移；持久化经平台 `SettingsStore`/`WindowSessionService`；
  - 事件/监听器（注册/显示/隐藏/选择/布局变化）；owner 清理；`minimal` 产品配置验证。
- 产品侧：
  - `src/workspace.rs` 缩为 Workbench + 产品配置；`src/dock/{layout,tool_windows,locator,dnd,persistence,skin}` 通用逻辑迁入 keyide-ui；IDEA 皮肤数值/渐变/字体/图标/标题栏三态通过 token/配置/产品组件保持；
  - `src/dock/panels.rs::factory_for` 按名匹配改为产品 `PanelFactoryTable` 注册；`src/plugin/mod.rs` 不再构造带产品工厂的 `Registry`，keyide-ui 直接消费 `keyide.toolWindow` EP + 工厂注册；未知/占位面板走通用占位；
  - `WorkspaceHandle.tool_layout` 移除；`workspace_runtime` 只保留工程/会话实体；多窗口各自 `Workbench`/`ToolWindowManager` 状态隔离；
  - `minimal` 产品提供自己的 `WorkbenchConfig`/布局 profile/面板集合。

**真实消费者**：IDEA 主窗（标题栏/竖条/停靠/工具窗/状态栏槽）、`minimal` 主窗、插件工具窗 EP 贡献。

**验收**
- IDEA 默认布局/尺寸/竖条/面板头/拖拽/布局持久化/多窗口恢复测试与截图基线不变；
- 工具窗懒创建/可用性/多内容 tabs/状态持久化/EP 贡献/owner 撤回；布局 profile seed/force-once/migration version 测试；
- `keyide-ui` 无产品面板名/工厂/资产；根包 `workspace.rs` 不再持有停靠/工具窗通用实现；`minimal` 用同一 Workbench 启动/打开真实文件夹/面板。

**不做**：不做浮窗/窗口化全部形态（先保留能力标记按需实现）；不复制 Swing 停靠实现。

---

### UIF-4：Editor 区框架

**目标**：照搬 IntelliJ `FileEditorManager`/`FileEditor`/`TextEditor`/`Editor`/`EditorFactory`/`EditorWindow`/`EditorsSplitters`/`EditorTabbedContainer`/`FileEditorProvider`/`EditorNotificationProvider`；文本引擎继续用 gpui-kit，外层模型/事件/扩展点/标签分屏按 IntelliJ 设计。

**改动面**
- `keyide-platform/src/ui/editor.rs`：
  - `FileEditorProviderDescriptor` + EP `keyide.fileEditorProvider`；`EditorNotificationProviderDescriptor` + EP `keyide.editorNotificationProvider`；`EditorAreaState`/`EditorTabState`/`FileEditorState`/`OpenFileDescriptor` DTO；`EditorColorsScheme`/`TextAttributesKey` 元数据；与 `WindowSessionService`/项目状态持久化。
- `keyide-ui::editor`：
  - `FileEditorManager`/`FileEditorManagerEx`（按窗口/工程；打开/关闭/激活；`FileEditorComposite` 一文件多编辑器；异步打开/取消/代际；`FileEditorManagerListener`；导航历史；分屏窗口；状态恢复）；
  - `FileEditor`/`TextEditor` traits（视图/名称/state/is_modified/is_valid/select_notify/deselect_notify/actions/dispose）；`FileEditorProvider` 工厂注册/选择/释放；`EditorNotification`（Banner）与 `EditorNotificationProvider` 消费；
  - `EditorWindow`/`EditorsSplitters`/`EditorTabbedContainer`/`EditorTabs`（标签条：标题/图标/modified/文件状态色/pin/preview/关闭/溢出滚动/拖拽重排/拆分/空态）；
  - `Editor`/`EditorEx`/`EditorFactory`：包装 gpui-kit 编辑器实体，暴露 IntelliJ 语义的模型/组件/坐标/事件（`Document`/`Project`/`VirtualFile`/`EditorKind`、`Settings`/`viewer`/`insert`/`column`/`oneLine`、`CaretModel`/`SelectionModel`/`FoldingModel`/`MarkupModel`/`InlayModel`/`SoftWrapModel`/`ScrollingModel`/`IndentsModel`、`EditorColorsScheme`/`EditorColorsManager`/`EditorHighlighter`、`EditorEventMulticaster`/`EditorFactoryListener`/`EditorActionHandler`/`TypedAction`）；缺的底层能力补 gpui-kit 或薄适配（不 fork）；
  - 编辑区动作/右键/快捷键走 UIF-1 动作模型；编辑区颜色/字体走 UIF-2 设计系统（编辑器配色独立于 UI 主题）。
- 产品侧：
  - `src/editor_session.rs` 拆分：会话/文档/LSP/PSI/高亮/诊断/断点/语言运行时等业务逻辑保留产品 `EditorSession`（实现 keyide-ui 的 host trait / 提供视图模型/服务）；标签/分屏/空态/标签呈现/导航历史迁入 keyide-ui；`src/dock/editor.rs` 只保留产品适配/工厂；
  - `dock/editor_popups.rs`/编辑器右键动作走 UIF-1；自定义编辑器 provider 示例/契约测试（只读/占位或 Diff host）；产品专属编辑器（Diff/LocalHistory 预览等）按需接 `FileEditorProvider`。

**真实消费者**：IDEA 多标签编辑区、分屏、空态、断点 gutter/诊断/高亮/LSP 会话、`minimal` 编辑区。

**验收**
- 现有编辑器/LSP/PSI/断点/标签/多窗口测试不回退；截图/几何基线不变；
- EditorArea 契约测试：打开/关闭/激活/分屏/状态恢复/导航历史/自定义 `FileEditorProvider`/通知 provider/空态/异步取消/代际；
- `keyide-ui` 不依赖产品 `EditorSession`；`editor_session.rs` 视图框架代码移出、职责/体量明显下降。

**不做**：不重写 gpui-kit 文本引擎；不一次性实现完整 `FileEditorComposite` 所有形态（按 provider 模型逐步支持）。

---

### UIF-5：Settings 框架全 EP 化

**目标**：照搬 IntelliJ `Configurable`/`ConfigurableEP`/`ConfigurableGroup`/`SearchableConfigurable`/`SettingsDialog`/`SettingsNonModalDialog`/`SettingsDialogFactory`/`ConfigurableEditor`/`SettingsTreeView`/`SettingsSearch`/`OptionsEditorContext`/`OptionsEditorColleague`/`SettingsEditor`/`ShowSettingsUtil`；所有页面（含内置页）EP/产品数据化，删除 `NodeKind` 硬编码和 `SettingsView` 业务字段。

**改动面**
- `keyide-platform/src/ui/settings.rs`：
  - `ConfigurableEP` 全属性（id/groupId/parentId/groupWeight/displayName/key/bundle/instance/provider/nonDefaultProject/dynamic/childrenEPName/children/treeRenderer/searchableInActions）；EP `keyide.applicationConfigurable`/`keyide.projectConfigurable`（兼容 `SETTINGS_PAGE_EP`）；
  - `ConfigurableGroupDescriptor` + EP `keyide.settingsGroup`；`SearchableConfigurable` 元数据；`SearchableOptionContributor` + EP `keyide.search.optionContributor`；`SettingsEditor` 描述符；`SettingsPageDescriptor`（Schema/Custom，兼容 `Configurable` 字段）；运行时插件 Schema 页投影到同一描述符（`SettingsSink`/`ContributionPipeline` owner/回滚）。
- `keyide-ui::settings`：
  - `SettingsDialog`/`SettingsNonModalDialog`/`SettingsDialogFactory`（open service，产品包可覆盖）/`SettingsNonModalDialogFactory`/`ShowSettingsUtil`；模态/非模态单实例复用；窗口标题栏/尺寸/布局；
  - `ConfigurableEditor`/`ConfigurableController`/`SettingsTreeView`/`SettingsSearch`/`SettingsFilter`/`ConfigurablesListPanel`/`SettingsFrameMembers`/`SettingsFrameProjects`/`SettingsProjectTabs`；分类树（分组/页面/占位/图标/展开折叠）、侧栏搜索（标题/关键词/描述/路径 + 搜索贡献者）、历史后退前进、pin、侧栏开关、页脚 `确定/取消/应用`、脏检查、校验错误定位、Apply 事务（全部脏页，失败切页/保留）、Cancel 丢弃、重置/恢复默认、lazy 页创建/关闭释放；
  - `OptionsEditorContext`/`OptionsEditorColleague`（当前页、modified 集合、errors、父子映射；选中/变脏/错误变化事件；异步任务可取消）；`ConfigurableWrapper`；`SettingsEditor` + 注册表（自定义页编辑器，如 Keymap）；
  - `Configurable` trait（gpui-kit 视图创建/生命周期：`create_component`/`is_modified`/`apply`/`reset`/`dispose_ui_resources`/`get_display_name`/`get_preferred_focused_component`/`validate`）；Schema 页通用表单渲染（字段类型：Text/Boolean/Integer/Choice/Path/Multiline/List/KeyValue/File/Number/Slider 按需扩展）；Custom 页工厂注册（`SettingsPageViewFactory`，产品/编译期插件）；搜索/校验/Apply 复用 UIF-2 组件/表单。
- 产品/IDEA：
  - `catalog*.rs` 的 213 节点改为产品数据（分组/页面/占位/顺序/标题/描述/关键词/图标；产品包 `settings_catalog` 数据或 EP 贡献）；占位页走通用占位渲染；
  - 内置页全部迁为 EP/产品数据贡献（按归属拆，`SettingsView` 不再持业务草稿字段）：
    - Run / Debug / Test → 产品包/对应产品插件贡献（Schema 或 Custom 页，草稿/校验/Apply 走通用会话，保存仍调现有 runtime/设置服务）；
    - Language Servers → 语言包/产品包贡献（读写 `language.servers`）；
    - Appearance → 外观/主题插件贡献 Custom 页（主题/图标/语言切换）；
    - Keymap → 键位模块贡献 Custom 页（`SettingsEditor`，复用 `KeymapService`）；
    - Plugins → 平台/产品服务贡献 Custom 页（消费 `ExtensionHostService`/运行时状态）；
    - Operations/高级设置 → 产品包/运维服务贡献 Custom 页（凭据/遥测/更新/崩溃/远程摘要）；
    - 插件设置页：静态/运行时统一走 `ConfigurableEP`（Schema/Custom，运行时仅 Schema/声明式）；
  - `src/settings/` 缩减为产品页面实现/数据 + keyide-ui 适配；删除 `tree.rs::NodeKind` 硬编码分发、`SettingsView` 的 run/debug/test/language_servers/keymap/plugin_pages 字段；`plugin_page.rs` 通用表单迁入 keyide-ui。
  - `minimal` 产品验证：同一设置框架贡献自己的设置页/目录。

**真实消费者**：IDEA 设置窗口（树/搜索/全部内置页/插件页/Apply/Cancel/Esc/单实例）、`minimal` 设置页、静态+运行时插件设置页。

**验收**
- 现有设置测试（`src/settings/tests*.rs`、`p2_2*` 插件设置页测试）迁移/保持通过；IDEA 目录/搜索/布局/截图基线不变；
- 新增契约测试：分组/页面 EP 贡献/撤回、Schema/Custom 页、搜索贡献者、Apply 校验失败保留/回滚、运行时插件 Schema 页、owner 卸载清理、`SettingsDialogFactory` 产品覆盖；
- `keyide-ui::settings` 无 `NodeKind`/IDEA 目录/产品页面名；`SettingsView` 不再含业务草稿字段；新增内置页只改产品数据/EP。

**不做**：不实现 IDEA 全部 176 个占位页；不实现完整设置导入导出/同步；不把运行时插件自定义 gpui-kit 页引入（仅 Schema 页 + 后续声明式/RPC 内容）。

---

### UIF-6：Notification / StatusBar / Welcome + 通用面板

**目标**：补齐 IntelliJ 的通知/状态栏/欢迎屏宿主与通用面板；产品专属面板留产品包。

**改动面**
- 平台：
  - `StatusBarWidgetFactoryDescriptor` + EP `keyide.statusBarWidgetFactory`（id/displayName/isAvailable/order/side/canBeEnabledOn 语义）；扩展 `status_bar.rs` 现有 `STATUS_BAR_WIDGET_EP` 兼容；
  - `NotificationGroupDescriptor`/`NotificationGroupManager`/`NotificationService` 扩展（组/动作/监听/balloon/中心）；`WelcomeScreenProviderDescriptor` + EP `keyide.welcomeScreen`；扩展既有 `notifications.rs`/`welcome` 描述符。
- `keyide-ui`：
  - `notifications`：balloon/通知中心/通知组/动作/静音/历史（复用平台 `NotificationService` 事件流；gpui-kit 实现，必要时 gpui_ext 兜底）；
  - `status_bar`：`StatusBar`/`StatusBarWidgetsManager`/widget 宿主/显隐/用户开关/持久化/编辑器相关 widget 支持；
  - `welcome`：`WelcomeScreen`/`WelcomeScreenProvider` 消费/非模态欢迎屏/onboarding 宿主；产品提供内容/组件；
  - 通用面板（迁入 keyide-ui，按平台服务/视图模型适配）：`Run`、`Debug`、`Terminal`、`Problems`、`Structure`、`Notifications`、`Project Tree`、`Search` 等；产品专属面板（`Targets`、`Commit`、`Diff`、`LocalHistory`、`Database`/`Python`/`Rust` 占位等）留产品包。
- 产品侧：
  - IDEA 状态栏项/通知组/欢迎屏/onboarding 内容产品包贡献；IDEA 通知中心/通用面板用 keyide-ui 通用视图 + 产品配置/令牌；产品专属面板迁产品包（UIF-7 一并收口）。
- 真实消费者：IDEA 通知 balloon/中心、状态栏（分支/编码/行列/任务区/通知等）、欢迎屏、Run/Debug/Terminal/Problems/Structure/Notifications/项目树面板；`minimal` 通知/面板。

**验收**
- 通知发送/动作/静音/中心/历史、状态栏 widget 注册/可用性/显隐/持久化/EP 贡献、欢迎屏 provider/产品内容测试；
- 通用面板与产品面板分离；IDEA 现有面板/通知/状态栏测试与截图基线不变；`minimal` 面板/通知正常；
- `keyide-ui` 不出现产品面板名/资产。

**不做**：不实现完整 Remote Dev 前端 UI；不实现全部 IDEA 占位面板；不做通知中心云同步。

---

### UIF-7：IDEA 产品包 + 根包收口 + minimal

**目标**：完成物理分层：IDEA 产品资产/目录/专属页/面板进 `crates/keyide-product-idea`；通用面板/宿主已在 keyide-ui；根 `src/` 只做启动/组合根；`minimal` 证明复用。

**改动面**
- 新建 `crates/keyide-product-idea`（只保留产品专属内容，通用内容优先归 `keyide-ui`/`keyide-platform`）：
  - 品牌/产品信息（名称、logo、home title、欢迎屏/onboarding 内容、通知分组数据）；
  - 自定义主题/视觉资产：IDEA Islands Dark/Light 主题 JSON 值、主题 schema/解析/加载适配、渐变主题算法（`src/theme/gradient.rs`）、expui 图标主题/图标表/图标资产；
  - 语言包：内置 i18n 消息包（`src/i18n.rs`）+ 内置语言支持包（`src/language_pack.rs`）；
  - 尚未插件化的产品专属窗口/占位（Database/Python/Rust 占位、LocalHistory 窗口 UI 等；Commit/Diff 归 Git 插件，Targets 归 CMake 插件）；
  - 产品插件清单（只决定加载哪些插件，不写死插件内部实现）。
- 产品插件（独立 crate，均只依赖 `keyide-ui` + `keyide-platform`，不直接依赖 `gpui-kit`/`gpui`；视图/接口由 `keyide-ui` 暴露）：
  - `keyide-plugin-git`：Git VCS 实现/差异内容来源/`diff` 描述符（后续 Commit/Diff 面板 UI 与 Git 动作迁入）；
  - `keyide-plugin-cmake`：CMake 外部系统导入/`targets` 描述符（后续 Targets 面板 UI 迁入）；
  - `keyide-plugin-terminal`：`terminal` 描述符（终端面板 UI 属通用面板，插件提供运行能力）；
  - `keyide-plugin-vcs-github`：`pull-requests` 占位描述符（后续占位/PR UI 由插件贡献）。
- 通用内容（先归 `keyide-ui`/`keyide-platform`，不迁产品包）：
  - 通用面板：`editor`、`project`、`structure`、`run`、`debug`、`problems`、`notifications`、`terminal`、`build`、`search`；
  - 设置全套：设置目录、专属设置页、设置 schema、设置入口菜单、设置窗口/树/搜索/会话（`keyide-ui::settings`）；
  - 菜单/动作/快捷键/默认布局：动作目录、键位表、动作处理器、默认工具窗布局、通用面板工厂（`keyide-ui::actions`/`workbench`/`tool_windows`）；
  - 通用主题系统/外观切换机制（`keyide-ui::design`）、通用约定/默认设置、非 UI 领域运行时与服务（语言基础设施等）。
- `keyide-product-minimal`（或根内 minimal 包）：独立 `WorkbenchConfig`/主题/面板/设置页，复用 keyide-ui；不依赖 IDEA 包与 IDEA 插件。
- 根 `src/`：
  - 保留 `main.rs`、`app.rs`（bootstrap/组合根：创建 `Application` + `GpuiRuntime`、安装平台服务、声明 EP、加载静态插件/运行时插件、选择产品包、构造 `WorkbenchConfig`、打开启动窗口）、`product.rs`（产品选择/描述符）；
  - 移除/退役 `workspace.rs` 通用 UI、`dock/`、`chrome/`、`action/`、`settings/`、`theme/` 的通用实现（过渡期兼容 re-export/适配器，最终删除）；产品专属模块归产品包/插件；
  - `ProductProfile` 扩展或由产品包提供 `WorkbenchConfig`；`minimal` 不依赖 IDEA 包。
- 边界测试扩展：根包不得含通用 UI 实现（或按过渡白名单收敛）；`keyide-product-idea`/`keyide-product-minimal` 正式依赖只允许 `keyide-ui` + `keyide-platform`（禁止直接 `gpui-kit`/`gpui` 依赖与 `use gpui_kit::`，产品包所需视图/接口由 `keyide-ui` 暴露）；`keyide-product-idea` 不被 `keyide-ui`/`keyide-platform` 依赖；`keyide-ui` 无产品资产/名称；`keyide-platform` 无 gpui-kit/gpui 类型；`gpui` 直接依赖/导入只允许 `keyide-ui::gpui_ext` 且已登记例外。

**真实消费者**：IDEA 全量功能/外观/测试；`minimal` 产品（真实文件夹、编辑、命令面板、设置、通知、面板）；插件工具窗/设置/状态栏贡献。

**验收**
- 根 `src/` 只剩启动/组合根（UI 框架代码行数显著下降，目标无 `dock/`/`chrome/`/`settings/`/`theme/` 通用实现）；
- `keyide-product-idea` 独立编译/测试；`minimal` 不依赖 IDEA 包仍可启动/编辑/设置/命令面板/通知；
- IDEA 外观/资产/测试/截图基线不回退；边界测试全绿；全量门禁全绿；无产品名/资产泄漏到 keyide-ui/platform。

**不做**：不把 `minimal` 拆成独立二进制（可后续）；不做产品安装包/品牌替换（发布前另排期）；不实现全部 AI 功能。

---

### UIF-8（后续）：AI/插件 UI 扩展与生态

**目标**：在稳定的 IntelliJ 式 UI 框架上开放 AI/插件 UI 扩展面。

**改动面（待 UIF-7 后细化）**
- UI 扩展槽位/EP：编辑器 inline edit/overlay/装饰层 provider、AI 聊天/agent 工具窗（`toolWindow` EP + 运行时声明式/RPC 内容）、上下文提供者（`UiDataProvider`/`DataKey` 扩展）、命令/动作调用入口、流式/进行中/来源（AI/LSP/PSI）呈现状态；
- 运行时插件 UI 内容：声明式/RPC 渲染（宿主组件目录、schema 表单、列表/文本/按钮/进度）与权限校验；自定义 gpui-kit 页仍只对可信编译期插件开放；
- 无障碍/性能/遥测/文档：焦点/键盘/aria、启动/渲染预算基准、UI 插件 SDK 文档/示例；
- 不在前 8 片范围内，避免过早抽象。

---

## 6. 关键接口草案（Rust 示意，最终以切片设计为准）

### 6.1 DataContext / UiDataProvider / DataKey（平台，无 gpui-kit/gpui 类型）

```rust
// keyide-platform::ui::data
pub struct DataKey<T: 'static> { id: &'static str, _marker: std::marker::PhantomData<T> }
impl<T: 'static> DataKey<T> {
    pub const fn new(id: &'static str) -> Self { Self { id, _marker: std::marker::PhantomData } }
    pub const fn id(&self) -> &'static str { self.id }
}

pub trait DataProvider { fn get_data(&self, key: &str) -> Option<&(dyn std::any::Any + 'static)>; }
pub trait UiDataProvider { fn ui_data(&self, sink: &mut DataSink); }
pub trait DataSink {
    fn put<T: 'static>(&mut self, key: DataKey<T>, value: T);
    fn get<T: 'static>(&self, key: DataKey<T>) -> Option<&T>;
}
pub trait DataSnapshot { fn get<T: 'static>(&self, key: DataKey<T>) -> Option<&T>; }
pub trait UiDataRule: Send + Sync { fn ui_data_snapshot(&self, sink: &mut DataSink, snapshot: &dyn DataSnapshot); }
pub trait DataContext { fn get_data<T: 'static>(&self, key: DataKey<T>) -> Option<&T>; }
```

### 6.2 Action / Presentation（平台 API + keyide-ui 实现）

```rust
// keyide-platform::ui::action
pub enum ActionUpdateThread { Background, Ui }
pub struct Presentation { /* text, text_with_mnemonic, description, icon, disabled_icon, visible, enabled, popup_group, perform_group, hide_group_if_empty, searchable, toggle, checked ... */ }
pub trait AnAction: Send + Sync {
    fn template_presentation(&self) -> &Presentation;
    fn update(&self, event: &mut AnActionEvent);
    fn action_performed(&self, event: &AnActionEvent);
    fn action_update_thread(&self) -> ActionUpdateThread { ActionUpdateThread::Background }
    fn is_dumb_aware(&self) -> bool { false }
}
pub trait ActionGroup: AnAction { fn get_children(&self, event: Option<&AnActionEvent>) -> Vec<ActionRef>; }
pub trait ActionManager {
    fn register_action(&self, id: &str, action: Arc<dyn AnAction>);
    fn unregister_action(&self, id: &str);
    fn get_action(&self, id: &str) -> Option<Arc<dyn AnAction>>;
    fn create_action_toolbar(&self, place: &str, group: Arc<dyn ActionGroup>, horizontal: bool) -> Arc<dyn ActionToolbar>;
    fn create_action_popup_menu(&self, place: &str, group: Arc<dyn ActionGroup>) -> Arc<dyn ActionPopupMenu>;
}
```

### 6.3 ToolWindow / LayoutProfile

```rust
// keyide-platform::ui::toolwindow（无 gpui-kit/gpui 类型）
pub struct ToolWindowEP { pub id: String, pub anchor: ToolWindowAnchor, pub icon: Option<IconDescriptor>, pub factory: String, pub secondary: bool, pub can_close_contents: bool, pub do_not_activate_on_start: bool, pub condition: Option<String> }
pub struct LayoutProfileDescriptor { pub id: String, pub layout: DesktopLayout, pub apply_mode: LayoutApplyMode, pub migration_version: u32 }
pub enum LayoutApplyMode { SeedOnly, ForceOnce }

// keyide-ui::tool_windows（gpui-kit 面向；必要时 gpui_ext 兜底）
pub trait ToolWindowFactory: Send + Sync {
    fn is_applicable(&self, project: &Project) -> bool { true }
    fn should_be_available(&self, project: &Project) -> bool { true }
    fn create_tool_window_content(&self, project: &Project, tool_window: ToolWindowHandle);
}
pub trait ToolWindowManager { /* register/get/activate/show/hide/... */ }
pub trait ToolWindow { /* id/is_active/show/hide/anchor/split/auto_hide/type/icon/title/content_manager/set_available... */ }
pub trait ContentManager { /* contents/add/remove/selected/... */ }
```

### 6.4 Editor / FileEditor

```rust
// keyide-platform::ui::editor
pub struct FileEditorProviderDescriptor { pub id: String, pub file_types: Vec<FileTypeId>, pub editor_kind: String, pub priority: i32, pub factory: String }
pub struct EditorAreaState { pub tabs: Vec<EditorTabState>, pub active: Option<usize>, pub splits: Vec<SplitState> }

// keyide-ui::editor
pub trait FileEditor: Disposable {
    fn component(&self) -> AnyView;
    fn name(&self) -> String;
    fn state(&self) -> FileEditorState;
    fn set_state(&self, state: FileEditorState);
    fn is_modified(&self) -> bool;
    fn is_valid(&self) -> bool;
    fn select_notify(&self) {}
    fn deselect_notify(&self) {}
}
pub trait FileEditorManager { /* open/close/request_open/get_composite/editors/add_listener/... */ }
pub trait FileEditorProvider: Send + Sync {
    fn accept(&self, project: &Project, file: &VirtualFile) -> bool;
    fn create_editor(&self, project: &Project, file: &VirtualFile) -> Arc<dyn FileEditor>;
}
```

### 6.5 Settings

```rust
// keyide-platform::ui::settings（无 gpui-kit/gpui 类型）
pub struct ConfigurableEP {
    pub id: String, pub group_id: Option<String>, pub parent_id: Option<String>,
    pub group_weight: i32, pub display_name: Option<String>, pub key: Option<String>, pub bundle: Option<String>,
    pub instance: Option<String>, pub provider: Option<String>, pub non_default_project: bool,
    pub dynamic: bool, pub children_ep_name: Option<String>, pub tree_renderer: Option<String>,
    pub searchable_in_actions: bool,
    pub page: SettingsPageKind,
}
pub enum SettingsPageKind { Schema { fields: Vec<SettingsField> }, Custom { page_kind: String } }
pub trait ConfigurableGroup { /* id/title/description/parent/order/icon/keywords */ }
pub trait SearchableOptionContributor { fn process_options(&self, collector: &mut OptionCollector); }

// keyide-ui::settings（gpui-kit 面向；必要时 gpui_ext 兜底）
pub trait Configurable: Disposable {
    fn create_component(&self) -> AnyView;
    fn is_modified(&self) -> bool;
    fn apply(&self) -> Result<(), ConfigurationError>;
    fn reset(&self);
    fn dispose_ui_resources(&self);
    fn display_name(&self) -> String;
    fn preferred_focused_component(&self) -> Option<FocusHandle>;
    fn validate(&self) -> Result<(), ConfigurationError> { Ok(()) }
}
pub trait SettingsDialogFactory { fn create(&self, project: Option<&Project>, groups: Vec<Arc<dyn ConfigurableGroup>>, configurable: Option<Arc<dyn Configurable>>, filter: Option<&str>) -> DialogWrapper; }
```

### 6.6 DialogWrapper / DialogPanel

```rust
// keyide-ui::dialogs
pub trait DialogWrapper: Disposable {
    fn create_center_panel(&self) -> AnyView;
    fn create_south_panel(&self) -> Option<AnyView>;
    fn init(&self) {}
    fn do_validate(&self) -> Result<(), ValidationInfo> { Ok(()) }
    fn do_ok_action(&self) -> Result<(), ValidationInfo> { Ok(()) }
    fn do_cancel_action(&self) {}
    fn preferred_focused_component(&self) -> Option<FocusHandle>;
    fn show(&self) -> DialogResult;
}
pub struct DialogPanel { /* validations_on_input/apply, apply/reset/is_modified callbacks, integrated panels, preferred_focused_component */ }
```

### 6.7 Theme / Icons / WorkbenchConfig

```rust
// keyide-platform::ui::theme
pub struct ThemeTokenMetadata { pub key: String, pub kind: TokenKind, pub description: String, pub source: Option<String>, pub since: Option<String>, pub deprecated: bool, pub scope: TokenScope }
pub struct IconDescriptor { pub id: String, pub source: IconSource, pub scale: f32 }
// keyide-ui::design
pub trait ThemeProvider: Send + Sync { fn theme_bean(&self, id: &str) -> Option<UIThemeBean>; fn default_id(&self) -> String; }
pub struct UITheme { /* palette, ui colors, background, icon patcher, metadata */ }
pub struct UiColor; pub struct UiMetrics; pub struct IconLoader;

// keyide-ui::workbench
pub struct WorkbenchConfig {
    pub product_id: String, pub home_title: String, pub logo: IconDescriptor,
    pub theme: Arc<dyn ThemeProvider>, pub icons: Arc<dyn IconProvider>,
    pub layout_profiles: Vec<LayoutProfileDescriptor>,
    pub menu_model: MenuModel, pub settings_catalog: SettingsCatalog,
    pub panel_factories: PanelFactoryTable, pub welcome: Option<Arc<dyn WelcomeScreenProvider>>,
}
```

---

## 7. 迁移与兼容策略

1. **先搬后改**：每片先把通用代码从 `src/` 搬到 `keyide-ui`（或产品包），用兼容 re-export/适配器保持现有调用点，跑通全量测试/截图基线后再改行为/删旧代码。
2. **兼容层**：
   - 平台现有 `CommandContribution`/`ToolWindowDescriptor`/`Configurable`/`THEME_PACKAGE_EP`/`KEYMAP_EP` 等字段不破坏；新增字段用默认值/新类型/`#[deprecated]` 迁移；
   - 旧 `src/action`、`src/theme`、`src/plugin` 过渡期保留兼容入口并标注迁移路径；每片完成后删除该片已迁走的实现，不留双份逻辑；
   - 旧 `SETTINGS_PAGE_EP` 插件页继续工作并映射到 `ConfigurableEP` 新描述符；运行时 Extension Host 现有 v1/v2 清单兼容，新 UI 贡献 DTO 通过 manifest 版本扩展。
3. **外观冻结**：IDEA 默认主题/资产/布局/几何/文案不变；每片跑现有几何/像素测试 + 截图基线；发现差异先修再合。
4. **真实消费者驱动**：每片必须有产品/插件真实使用点；不提前实现无消费者的空抽象；不一次性引入所有字段类型/布局模式/IntelliJ EP（按对照表分批实现并逐项打勾）。
5. **提交拆分**：代码与文档分开提交；每片更新 `PLAN.md`/`CONVENTIONS.md`/本文施工记录与 parity checklist。
6. **多窗口/多产品**：`Workbench`/`ToolWindowManager`/`FileEditorManager`/`SettingsDialog` 按窗口/工程作用域隔离；`minimal` 产品作为第二消费者贯穿 UIF-3/5/6/7；产品包不得反向依赖根包。
7. **运行时插件边界**：可信编译期插件/产品包可实现 gpui-kit 面向工厂（`ToolWindowFactory`/`FileEditorProvider`/`Configurable` 等）；运行时 Extension Host 插件只能贡献中性描述符/Schema 页/RPC 内容（后续声明式 UI），不能直接实现 gpui-kit trait；owner/权限/回滚沿用 `ContributionPipeline`/`HostSandboxPolicy`。

---

## 8. 测试与门禁

### 8.1 每片完成定义（DoD）

- 有真实消费者（产品面板/设置窗口/编辑区/插件页/第二产品）。
- 平台/框架契约测试 + 产品集成测试；至少一个注入违规的边界测试；无头 UI 测试/截图基线按需更新。
- **工具链**：遵守 §0.3 gpui-kit 优先；新增代码默认只用 gpui-kit；直接 gpui 仅允许 `keyide-ui::gpui_ext` 已登记例外（无例外时零新增 gpui 依赖/导入）；每个例外有上游评估、最小 API 面、测试与上游化/移除条件。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets`、`cargo test --workspace` 全绿。
- IDEA 默认外观/资产/功能测试不回退；`minimal` 产品不回退。
- 更新 `PLAN.md`、`CONVENTIONS.md`、本文施工记录、parity checklist、gpui 例外登记表（如有新增）。

### 8.2 必测项

- **边界测试**：`keyide-ui` 无根包/产品/IDEA/JetBrains/生态名/资产/`std::fs`；Cargo 依赖方向；注入违规自测；`keyide-platform` 生产源码无 gpui-kit/gpui 类型；`gpui` 直接依赖/`use gpui::` 只允许 `keyide-ui::gpui_ext` 白名单且已登记例外（`gpui_kit` 使用不受此限）；产品包/根包不得直接依赖 `gpui`。
- **契约测试**：EP 贡献/撤回/owner/回滚（工具窗、设置分组/页、动作/菜单组、状态栏 widget、欢迎屏、文件编辑器 provider、编辑器通知、UiDataRule、search.optionContributor、布局 profile）；UiContext 提供者/规则；Presentation enabled/visible/checked/readiness；动作后台更新会话/代际/取消；设置 Apply/Reset/校验失败/自定义页/SettingsEditor；自定义 FileEditorProvider；主题 token metadata/覆盖/废弃/加载失败；DialogWrapper/DialogPanel 校验/Apply/Reset/Modified。
- **无头 UI 测试**：组件/表单/DialogPanel 键盘焦点；设置窗口树/搜索/历史/页脚/单实例；工具窗懒创建/显示隐藏/拖拽/多内容 tabs；编辑区标签/分屏/状态恢复/空态；`#[gpui_kit::test]`。
- **视觉/几何基线**：IDEA 主窗/标题栏/竖条/停靠/设置窗/面板头/状态栏现有测试与截图；`minimal` 启动/面板。
- **插件/运行时**：静态插件动作/工具窗/设置页/状态栏/通知/欢迎屏贡献；运行时插件 Schema 设置页/命令/声明式贡献 + 权限/回滚；v1/v2 兼容。
- **性能**：启动/插件装载、工作台首帧、工具窗/设置页懒创建、大列表/树、主题切换、动作更新会话；沿用/扩展现有基准（`#[ignore]` 手动跑）。
- **文档/示例**：插件 UI SDK 示例（UIF-8）、`minimal` 产品示例。

---

## 9. 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| “照搬”变成过度设计/比 IntelliJ 还重 | 开发变慢、AI 更难理解 | 按对照表逐项实现；每片有真实消费者；不复制 Swing/EDT/读写锁；接口/数据薄而明确 |
| 大重构导致 IDEA 外观/行为回退 | 违反外观冻结与既有验收 | 先搬后改、兼容 re-export、每片跑几何/截图/全量测试；差异先修再合 |
| `keyide-ui` 变成新 monolith / 反向依赖产品 | 失去复用性 | 边界测试/Cargo 依赖检查；产品专属进产品包；通用面板/产品面板分开 |
| 平台契约破坏现有插件/运行时宿主 | 插件兼容/测试红 | 增量字段/默认实现/兼容层；manifest 版本化；`CONVENTIONS` 记录 |
| 主题 token 迁移视觉漂移 | IDEA 截图/像素测试失败 | `ThemeProvider` 适配 + 兼容转发；先覆盖被 UI 使用的 token；截图基线 |
| 多窗口/运行时耦合（`WorkspaceHandle`/Global） | 迁移后多窗口状态串/泄漏 | 新 `Workbench`/`ToolWindowManager`/`FileEditorManager`/`SettingsSession` 按窗口/工程作用域持有；过渡期只读兼容镜像；多窗口测试 |
| 设置页迁移丢功能（run/debug/test/keymap 草稿/校验） | 设置行为回退 | 逐页迁移，保留旧测试；先框架 + 页面测试，再删旧 `NodeKind` |
| 编辑器框架范围膨胀（完整 Editor 模型/高亮/Inlay） | 拖长 M2 | 先 FileEditorManager/FileEditor/EditorArea/Editor 外壳 + 核心模型适配；Inlay/Markup/折叠/高亮按现有消费者逐步补；底层文本引擎不重写 |
| 时间/范围膨胀 | 切片拖长 | M1/M2/M3 里程碑；UIF-8 后置；每片可独立交付/回滚 |
| gpui-kit 能力不足或 API 演进 | 目标功能/效果受限，或未来升级阻塞 | 优先上游补 gpui-kit（本机 path 依赖）；确需 gpui 时只在 `gpui_ext` 写最小适配并登记例外/测试，保持可替换；版本跟随 gpui-kit 锁定 |
| 直接使用 gpui 蔓延，绕开 gpui-kit | 破坏工具链铁律、增加不稳定 API 暴露面、未来迁移成本高 | 边界测试扫描 `gpui` 依赖/`use gpui::` 仅允许 `gpui_ext` 白名单；每个例外登记/评审；code review 检查“是否先查 gpui-kit/上游”；DoD 纳入工具链检查 |
| gpui-kit 封装过厚/自造控件 | 违反 CONVENTIONS、增加维护面 | 组件只做薄组合/主题/行为封装；缺通用控件先上游 gpui-kit；不在 `keyide-ui` 重写渲染/布局引擎 |

---

## 10. 施工记录与 gpui 例外登记

### 10.1 施工记录

#### 2026-12-19 UIF-0：基线与照搬清单（完成）

- 基线提交 `0e9faf6`；**未改生产行为/主题/资产/布局**，只新增边界测试、模块骨架文档与基线/清单文档。
- 新增 `crates/keyide-ui/src/boundary_tests.rs`（6 tests）：产品/生态硬编码与根包引用扫描、gpui-kit 优先/直接 `gpui` 仅限已登记 `gpui_ext/` 白名单、`include_bytes!`/`include_str!`/`std::fs`/`std::process` 禁止、Cargo 依赖方向（`keyide-ui` 仅 `keyide-platform` + `gpui-kit`；平台无 `gpui`/`gpui-kit`；根包无 `gpui`）、注入违规自测、根包生产源码无直接 `gpui`。`REGISTERED_GPUI_EXT_FILES` 当前为空（无例外）。
- 新增模块骨架文档：`crates/keyide-platform/src/ui/mod.rs`（`lib.rs` 导出 `pub mod ui;`，仅文档、无 gpui/gpui-kit 类型）；`crates/keyide-ui/src/lib.rs` 模块骨架文档；`crates/keyide-ui/src/gpui_ext/mod.rs` 隔离层骨架（仅文档）。
- 落盘文档：`docs/2026-12-19-ui-framework-parity-checklist.md`（命名/API/impl 规则、UI 现状→目标归属表、全部 parity 行与状态、维护规则）与 `docs/2026-12-19-ui-framework-uif0-baseline.md`（测试计数、边界门禁、IDEA/minimal 视觉几何基线锚点、截图证据、冻结规则）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 436 + 平台 385（5 ignored）+ 进程集成 3 + keyide-ui 6 = 830 passed（5 ignored，0 failed）**。IDEA 默认外观/资产/测试未回退。
- 偏差：`keyide-platform/src/ui/` 当前只有 `mod.rs` 文档骨架，未声明未实现子模块（避免死代码）；后续 UIF-1 起按切片落文件。
- 下一步：UIF-1（Core UI API + DataContext + Action/Presentation/多载体）。

#### 2026-12-19 UIF-1：Core UI API + DataContext + Action/Presentation/载体（完成，提交 `5ed9564`）

- 平台新增 `ui::data`：`DataKey<T>`/`DataSink`/`DataSnapshot`/`DataProvider`/`DataContext`/`DataContextExt`/`UiDataProvider`/`DataSnapshotProvider`/`UiDataRule`/`UI_DATA_RULE_EP`、常用 typed keys（`APPLICATION`/`PROJECT`/`WINDOW`/`ACTIVE_EDITOR`/`SELECTION`/`SELECTED_PATH`/`TOOL_WINDOW`/`READINESS`/`ACTION_PLACE`）、显式空值/懒值/规则只合入缺失 key；新增 `ui::action`：`ActionId`/`AnAction`/`ActionGroup`/`DefaultActionGroup`/`ActionRef`/`AnActionEvent`/`Presentation`/`ShortcutSet`/`ActionUpdateThread`/`ActionUpdateThreadAware`/`AnActionWrapper`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionPlaces`/`ActionPromoter`/`ActionContribution`/`ActionGroupContribution`/`ActionMember`/`ActionPlacement`(`AddToGroup`)/`ACTION_EP`/`ACTION_GROUP_EP`/`ACTION_PROMOTER_EP`/`ActionSink`；`ContributionKind::Action` + `ContributionBatch.{actions,action_groups}` + 流水线 sink。
- `keyide-ui` 新增 `data`（`SimpleDataContext`/`CustomizedDataContext`/`DataManager`：provider 后写覆盖、规则非递归且不覆盖已有数据）、`context`（`UiContext`/`UiContextAssembler`）、`actions`（`ActionManagerImpl` 呈现/组树/内联/空槽/分隔线/未挂组动作/`add-to-group` 锚点；`ActionToolbarImpl`/`ActionPopupMenuImpl`/`ActionPromoterImpl`；`ActionUpdateSession` + `SendDataContext` 后台更新/代际丢弃/取消；`LegacyCommandAction`/`DeclarativeAction`；`carriers::{menu_bar,popup}` gpui-kit 投影）。
- 产品侧：根 `ActionRegistry` 持 `ActionManagerImpl` 并同步 `register`/`contribute`；`present` 经 `UiContext` + manager 计算（`EntryAction` 读 `App` 宿主上旧 availability/enabled 闭包）；IDEA 目录新增 `action_contributions()`/`group_contributions()` DTO 并在 `app` 声明阶段注册到 `ACTION_EP`/`ACTION_GROUP_EP`；根载体菜单/弹出项投影改走 `keyide-ui::actions::carriers`；`Workspace` 的 30+ 动作处理器拆到 `src/workspace_action_handlers.rs`（`workspace.rs` 缩 600+ 行，产品适配层 `impl Workspace`）；旧 `COMMAND_EP` 仍经 `LegacyCommandAction` 兼容。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 437 + 平台 397（5 ignored）+ 进程集成 3 + keyide-ui 22 = 859 passed（5 ignored，0 failed）**；IDEA 默认外观/资产/动作表/菜单/键位/命令面板既有测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：焦点链 provider 目前由产品 `product_ui_context` 组装基础键（Application/Project/Readiness/SelectedPath/Selection），各面板/组件逐层 `UiDataProvider` 随 UIF-3/5 接入；Presentation 按需计算未加跨 revision 缓存（根载体由 `ActionState` 驱动重算）；`views.rs` 视图组生成仍由根产品适配器按面板注册表现算，待 UIF-3 工具窗描述符落地后迁入 `keyide-ui`；Workspace 处理器已拆出主文件但仍是产品适配层 `impl Workspace`，完全动作处理器注册化随 UIF-3 收口。
- 下一步：UIF-2（设计系统 + 组件/UI DSL + Dialog/Popup 基础）。

#### 2026-12-19 UIF-2：设计系统 + 组件/UI DSL + Dialog/Popup 基础（完成，提交 `1bc3482`）

- 平台新增 `ui::theme`（`ThemeTokenMetadata`/`TokenKind`/`TokenScope`/`IconDescriptor`/`IconSource` + `THEME_TOKEN_METADATA_EP`/`ICON_DESCRIPTOR_EP`）与 `ui::dialog`（`ValidationInfo`/`Modality`）；`appearance.rs` 的 `ThemePackage`/`IconThemePackage` 增 parent/version/metadata/descriptors（兼容旧构造）。
- `keyide-ui` 新增 `design`：`UITheme`/`UIThemeBean`/`UIThemeLookAndFeelInfo`/`LafManager`（父主题继承/监听/失败清单）/`UIThemeProviderListManager`/`ThemeMetadataRegistry`、`UiColor`/`NamedColor`/`ColorUtil`/`UiUtil`、`UiMetrics`/`UiScale`/`UiValue`/`UiInsets`/`UiBorders`/`CurrentTheme`、`IconRegistry`/`IconLoader`/`IconPathPatcher`/`SvgColorPatcher`/`CurrentColorPatcher`/`AllIcons`、`EditorColorsScheme`/`EditorColorsManager`/`TextAttributesKey`（独立于 UI 主题）；`components`（`UiComponentStyle` + 21 个 `Ui*` 薄封装组件：TextField/SearchTextField/CheckBox/Radio/ComboBox/Button/IconButton/SplitButton/Tabs/Table/List/Tree/ScrollPane/Panel/Tooltip/Banner/EmptyState/Progress/Badge/Toast/Splitter）；`components::forms`（`FormBuilder`/`UiDsl`/`ComponentValidator`/`DialogValidation`/`ValidationInfo`）；`dialogs`（`DialogWrapper`/`DialogWrapperPeer`/`DialogPanel`/`DialogResult`/`Messages`/`AlertSpec`）；`popups`（`JBPopupFactory`/`PopupFactory`/`ListPopup`/`PopupChooserBuilder`/`Balloon`/`BalloonBuilder`）。
- 产品侧：`theme::ui_theme`/`ui_theme_metadata`/`ui_component_style`/`ui_icon_registry` 适配当前 IDEA 主题/图标表（不改变渲染与资产），产品元数据注册到 `THEME_TOKEN_METADATA_EP` 并在 `finish_install` 做元数据覆盖/图标健康检查；设置插件页迁到 `FormBuilder` + `UiTextField`/`UiCheckBox`/`UiComboBox`/`UiButton`；`DialogRuntime` 呈现迁到 `Messages::present_alert`（旧平台 `DialogService` 队列/响应兼容）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 440 + 平台 399（5 ignored）+ 进程集成 3 + keyide-ui 42 = 884 passed（5 ignored，0 failed）**；IDEA 默认外观/资产/既有主题/设置/对话框/动作测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：`DialogWrapperPeer` 自定义内容使用 gpui-kit AlertDialog 呈现、校验失败保留对话框并刷新窗口（完整模态栈/GlassPane 随 UIF-3）；`SettingsEntryMenu` 像素级自定义菜单仍为产品适配器（通用 `ListPopup`/组件已提供，迁移随 UIF-3 载体收口）；组件焦点/键盘/DPI 细节在 UIF-3/4 真实消费者中继续补齐；`src/theme` 仍保留产品主题 JSON 解析/令牌结构，通用层通过适配器消费。
- 下一步：UIF-3（Workbench + ToolWindow 框架）。

#### 2026-12-19 UIF-3：Workbench + ToolWindow 框架基础（完成，提交 `22f827e`）

- 平台新增 `ui::toolwindow`：`ToolWindowEP`（id/title/hint/anchor/icon/factory_key/condition/secondary/can_close_contents/do_not_activate_on_start/order/split/extensions + 校验）、`LayoutProfileDescriptor`/`LayoutApplyMode::{SeedOnly,ForceOnce}`、`ContentState`/`ToolWindowState`/`DesktopLayout`（serde 往返）、`ToolWindowManager` 服务契约、`keyide.toolWindow.framework`/`keyide.toolWindowLayoutProfileProvider` EP；旧 `keyide.toolWindow`/`ToolWindowDescriptor` 兼容保留，旧 anchor/mode/extensions 增 serde 派生。
- `keyide-ui::tool_windows`：`ToolWindowManagerImpl`（注册/owner 清理/显示/隐藏/激活/toggle/锚点/split/maximized/事件订阅退订/快照/apply/懒创建/多内容 tabs/选择/添加/关闭/释放）、`ToolWindowFactory`/`ToolWindowContent`、`ToolWindowLayoutProfileService`（profile 注册/选择/newUI/SeedOnly/ForceOnce/migrationVersion/失败清单）、`ToolWindowDefaultLayoutManager`、`ProjectFrameToolWindowLayout` + `LayoutStorage` 抽象（无 fs）、`Stripe`/`StripeButton`/`ToolWindowStripeManager`/`ToolWindowPaneNewButtonManager`/`ToolWindowHeader`/`ToolWindowPane`/`ContentLayout`/`ToolWindowDragHelper`/`ToolWindowDropArea` 语义模型与命中测试。
- `keyide-ui::workbench`：`WorkbenchConfig`（product id/title/home/logo/theme/icon theme/layout profiles/panel factory keys/welcome/status bar + 校验）、`WindowManager`/`WindowManagerImpl`、`IdeFrame`/`IdeFrameEx`/`IdeFrameImpl`、`ProjectFrameHelper`（每 frame 独立 ToolWindowManager/root pane/glass pane/布局 profile）、`IdeRootPane`、`IdeGlassPane`（模态栈/overlay）、`Workbench`（多 frame 创建/激活/关闭/布局 profile 服务）。
- 产品侧：`ProductProfile::workbench_config()` 为 IDEA/minimal 生成共享框架配置（minimal 只保留 editor/project/notifications 工厂 key）；`dock/panels.rs` 新增 `PanelFactoryTable` 注册式工厂表（`factory_for` 兼容委托）；`app::declare_core_extensions` 声明工具窗口框架 EP，`finish_install` 校验产品 WorkbenchConfig 并以 `LayoutProfileDescriptor` DTO 注册产品默认布局 profile（由当前面板注册表 default_states 生成）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 441 + 平台 401（5 ignored）+ 进程集成 3 + keyide-ui 51 = 896 passed（5 ignored，0 failed）**；IDEA 默认布局/尺寸/竖条/面板头/拖拽/持久化/多窗口恢复既有测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：IDEA 主窗停靠/竖条/面板头/拖拽/持久化仍由根 `src/workspace.rs`/`dock/*`/`chrome/*` 的 gpui-kit 适配器渲染（已通过 `WorkbenchConfig`/`PanelFactoryTable`/布局 profile DTO/`present` 等接入通用模型，但尚未物理迁入 keyide-ui）；`ToolWindowPane`/`Stripe`/`Header`/`DnD` 目前是语义模型与测试，像素渲染保持现状；`WorkspaceHandle.tool_layout` 尚未移除（UIF-7 产品包/根包收口时完成）；完整浮窗/窗口化未实现（仅保留能力标记）；根产品布局 profile 采用 `keyide.toolWindow.framework` EP（旧 `keyide.toolWindow` 兼容并存）。
- 下一步：UIF-4（Editor 区框架）。

#### 2026-12-19 UIF-4：Editor 区框架基础（完成，提交 `3d0314a`）

- 平台新增 `ui::editor`：`FileEditorProviderDescriptor`（patterns/kind/priority/factory_key + accepts/validate）+ `keyide.fileEditorProvider` EP；`EditorNotificationProviderDescriptor` + `keyide.editorNotificationProvider` EP；`EditorKind`/`EditorTabState`/`EditorWindowState`/`FileEditorState`/`EditorAreaState`/`OpenFileDescriptor` 可序列化 DTO；`TextAttributesKeyMetadata`/`EditorColorsSchemeDescriptor`。
- `keyide-ui::editor`：`FileEditorManagerImpl`（provider 注册/按 pattern+priority/显式 provider 选择/懒创建/打开-关闭-激活/pin-preview/分屏窗口/关闭窗口/状态快照与恢复/导航历史后退前进/打开请求取消与代际丢弃/事件订阅退订/通知 provider 收集/编辑器状态读写）、`FileEditor`/`TextEditor`/`FileEditorProvider`/`EditorNotificationProvider` trait、`SimpleTextEditor`/`SimpleTextEditorProvider`；`EditorTabbedContainer`/`EditorTabs`/`EditorWindow`/`EditorsSplitters`（选择/关闭/pin/preview/重排/溢出可见范围/拖拽落点/分屏/状态往返）；`Editor`/`EditorEx`/`EditorFactory`/`DefaultEditorFactory` + `CaretModel`/`SelectionModel`/`FoldingModel`/`MarkupModel`/`InlayModel`/`SoftWrapModel`/`ScrollingModel`/`IndentsModel` + `EditorEventMulticaster`/`EditorFactoryListener`/`EditorActionHandler`/`TypedAction`/`EditorHighlighter`/`SimpleHighlighter` + 配色方案校验。
- 产品侧：`EditorSession` 新增 `editor_area_state()`/`tabbed_container()` 投影（标签/活动项/最近导航）；`dock/editor.rs` 标签模型改由通用 `EditorTabbedContainer` 驱动（保持现有像素/几何/行为）；`app::declare_core_extensions` 声明编辑区 EP 并注册产品 text/diff `FileEditorProviderDescriptor`。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 442 + 平台 403（5 ignored）+ 进程集成 3 + keyide-ui 61 = 909 passed（5 ignored，0 failed）**；现有编辑器/LSP/PSI/断点/标签/多窗口/外观几何测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：`editor_session.rs` 的 LSP/PSI/高亮/诊断/断点/文档业务仍留在产品 `EditorSession`，通用 `FileEditorManagerImpl` 目前与产品 `EditorSession` 通过 DTO/标签模型适配而非物理替换（产品 gpui-kit `EditorState` 渲染/输入仍由 `EditorSession`+`dock/editor` 承担）；`Editor`/各 Model 为语义适配层，未逐一包装 gpui-kit 实体内部 API；完整 `FileEditorComposite`（一文件多编辑器）与产品 Diff/LocalHistory 编辑器 provider 接入按后续需求推进；`Workspace`/窗口会话持久化仍使用既有 `SessionTabs` 兼容格式（已提供通用 `EditorAreaState` DTO 可迁移）。
- 下一步：UIF-5（Settings 框架全 EP 化）。

#### 2026-12-19 UIF-5：Settings 框架契约与目录会话基础（完成，提交 `50a32ed`）

- 平台新增 `ui::settings`：`ConfigurableEP` 全属性（id/group_id/parent_id/group_weight/display_name/key/bundle/instance/provider/non_default_project/dynamic/children_ep_name/children/tree_renderer/searchable_in_actions/description/keywords/scope/lazy/kind/fields/validate/reset）+ `ConfigurablePageKind`；`ConfigurableGroupDescriptor`、`SearchableOptionContribution`、`SettingsEditorDescriptor`；EP：`keyide.applicationConfigurable`/`keyide.projectConfigurable`/`keyide.settingsGroup`/`keyide.search.optionContributor`/`keyide.settingsEditor`；旧 `settings_pages::Configurable` 兼容保留。
- `keyide-ui::settings`：`SettingsCatalog`（EP/旧页/分组/父子树/路径/搜索/搜索选项/编辑器描述符合并）、`SettingsTreeNode`/`SettingsPageDescriptor`/`SettingsSearchHit`；`Configurable` trait + `SchemaConfigurable`（字段值/整数校验/apply/reset/modified）；`ConfigurableWrapper`；`OptionsEditorContext`/`OptionsEditorColleague`（当前页/修改集合/错误集合/父子映射/事件）；`SettingsSession`（apply_all 事务失败切页并保留脏状态/取消重置/单页重置）；`SettingsDialog`（导航历史/搜索/侧栏/固定/应用/取消）；`SettingsNonModalDialog`/`SettingsDialogFactory`/`SettingsNonModalDialogFactory`/`ShowSettingsUtil`（单实例复用/工厂覆盖）；`SettingsEditor` + `SettingsEditorRegistry`。
- 产品侧：`settings::generic_catalog` 把 IDEA 目录树 + 插件页 + 新 EP 页投影为通用 `SettingsCatalog`（`SettingsView::new` 消费，旧渲染/搜索/草稿保持兼容）；`app::declare_core_extensions` 声明设置框架 5 个 EP。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 443 + 平台 404（5 ignored）+ 进程集成 3 + keyide-ui 65 = 915 passed（5 ignored，0 failed）**；现有设置窗口/搜索/Apply/Reset/插件页/运行时插件设置测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：产品 `SettingsView` 仍保留 `run`/`debug`/`test`/`language_servers`/`keymap`/`plugin_pages` 草稿与 `NodeKind` 分发（已投影到通用目录但尚未物理迁为 EP/Custom 页实现）；`SettingsDialog`/树/搜索/会话为通用模型，产品设置窗口仍由旧 `SettingsView` 渲染（含像素/几何基线），尚未替换为 keyide-ui 渲染器；内置 213 节点目录仍由产品 `catalog*.rs` 生成后投影（尚未改为 EP 贡献数据）；`ConfigurableProvider` 延迟实例注册、自定义页 `SettingsEditor` 真实接入（Keymap 等）、运行时 `SettingsSink` 直接写新 EP 页随后续真实页面迁移收口。
- 下一步：UIF-6（Notification / StatusBar / Welcome + 通用面板）。

#### 2026-12-19 UIF-6：Notification / StatusBar / Welcome + 通用面板（完成，提交 `592a101`）

- 平台新增 `ui::status_bar`：`StatusBarWidgetFactoryDescriptor`（id/displayName/available/order/side/can_be_enabled_on/editor_based/visible_by_default/text/tooltip/icon/command/factory_key）+ `keyide.statusBarWidgetFactory` EP；`ui::notifications`：`NotificationGroupDescriptor`（id/displayName/displayType/bundle/key/actions/weight/muted_by_default）+ `NotificationGroupManager`（内置描述符/新旧 EP 合并/写入服务）+ `keyide.notificationGroup` EP；`ui::welcome`：`WelcomeScreenProviderDescriptor`/`WelcomeActionDescriptor`/`OnboardingStepDescriptor` + `keyide.welcomeScreen` EP；平台 `NotificationService` 扩展描述符存储/显示类型/默认静音/`apply_contributions` 合并新描述符 EP，旧 `STATUS_BAR_WIDGET_EP`/`NOTIFICATION_GROUP_EP` 兼容保留。
- `keyide-ui::notifications`：`NotificationGroupRegistry`/`apply_application_groups`、`NotificationCenter`（活动/历史/分组描述符/静音/动作/搜索过滤/分组段/balloon 策略/事件消费）、`BalloonNotification`（严重级别→tone、gpui-kit `Balloon` 投影与渲染）；`keyide-ui::status_bar`：`StatusBar`/`StatusBarWidgetsManager`/`StatusBarWidgetFactory`/`StatusBarWidgetInstance`/`StatusBarWidgetModel`/`StatusBarContext`/`DescriptorStatusBarWidgetFactory`/`LegacyStatusBarWidgetFactory`/`StatusBarWidgetPersistence`（工厂注册注销、上下文刷新、编辑器类与工程类型可用性、用户显隐/快照/持久化、实例创建/释放、旧 widget 适配）；`keyide-ui::welcome`：`WelcomeScreen`/`WelcomeScreenProvider`/`DescriptorWelcomeScreenProvider`/`WelcomeScreenManager`/`WelcomeContext`（provider 优先级选择、非模态/模态覆盖、动作、onboarding 步骤完成/进度/重置、最近项目限制）；`keyide-ui::panels`：`GeneralPanelDescriptor`/`GeneralPanelRegistry`/`GeneralPanelModel`/`PanelKind`/`PanelState`/`PanelListItem`/`PanelToolbarAction`（通用面板描述符/注册表/空态加载内容错误/过滤/选择/工具栏动作/折叠）。
- 产品侧：`app::declare_core_extensions` 声明 3 个新 EP 并注册 `ProductProfile::notification_groups()` 与 `ProductProfile::welcome_provider()`（IDEA/minimal 各自动作/onboarding 步骤/最近项目上限/工厂 key）；`finish_install` 做欢迎屏 provider 健康检查；`notifications::push_request` 按通知组显示类型决定是否弹气泡；`dock/notifications` 面板消费 `NotificationCenter`；`chrome/status_bar` 改由通用 `StatusBar` 宿主模型统一渲染新工厂 EP + 旧 widget；`dock/panels` `PanelFactoryTable` 改为按 `keyide_ui::panels::builtin_general_panels()` 派生通用面板 key 并保留专属工厂。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 445 + 平台 407（5 ignored）+ 进程集成 3 + keyide-ui 76 = 931 passed（5 ignored，0 failed）**；现有通知/状态栏/面板/欢迎屏/最小产品/外观几何测试保持，`keyide-ui` 边界测试保持全绿。
- 偏差：产品通知中心面板仍由产品 `src/dock/notifications.rs` 渲染（数据已走 `NotificationCenter`，通用通知中心视图/状态栏入口未物理替换）；状态栏仍由 `src/chrome/status_bar.rs` 以 gpui-kit `StatusBar` 渲染（通用 `StatusBar` 宿主输出快照，用户显隐持久化 trait 已提供但产品设置页开关尚未接线）；欢迎屏当前以数据/provider/onboarding 状态模型与 EP 注册落地，产品尚未有独立欢迎窗口/首次运行 UI 载体；通用面板（Run/Debug/Terminal/Problems/Structure/Notifications/Project Tree/Search）目前落地框架描述符/注册表/状态模型并由产品工厂表挂接，面板实现物理迁入 `keyide-ui` 与产品专属面板迁 `keyide-product-idea` 随 UIF-7 收口；`NotificationDisplayType::StickyBalloon` 在 gpui-kit toast 侧仍为普通通知（sticky 标记由模型保留）。
- 下一步：UIF-7（IDEA 产品包 + 根包收口 + minimal）。

#### 2026-12-19 UIF-7 阶段 1：品牌统一 + IDEA/minimal 产品包骨架（进行中）

- 品牌统一（提交 `5d3a033`）：全仓产品字样/文案/主题名/资产由旧参考产品名统一为 IDEA/idea（产品 id `idea`、显示名 `IDEA`、主题 `IDEA Islands Dark/Light`、主题 JSON 重命名为 `idea-islands-*.json`、产品 logo 资产迁至产品包并移除旧 logo）；`git grep -i` 无旧字样。
- 产品包骨架（提交 `4fbb3b8`、`caa9b26`）：
  - 新建 `crates/keyide-product-idea`：`ID`/`DISPLAY_NAME`/`HOME_TITLE`/`LOGO_SVG`/`THEME_DARK_JSON`/`THEME_LIGHT_JSON`/`THEME_*_PATH`、`workbench_config()`（通用面板描述符 key + 产品专属面板 key）、`welcome_provider()`、`notification_groups()`；正式依赖仅 `keyide-ui` + `keyide-platform`。
  - 新建 `crates/keyide-product-minimal`：独立品牌/logo/`workbench_config()`（editor/project/notifications）/`welcome_provider()`/`notification_groups()`，不依赖 IDEA 产品包；正式依赖仅 `keyide-ui` + `keyide-platform`。
  - `keyide-ui` 暴露 `pub use gpui_kit as kit` 作为产品包唯一 gpui-kit 公开 API 出口（视图/窗口/实体/组件类型），产品包不得直接依赖 `gpui-kit`/`gpui` 或 `use gpui_kit::`。
  - 根包 `src/product.rs` 委托产品包提供品牌/logo/工作台配置/欢迎屏/通知分组；`src/theme/loader.rs` 消费产品包主题常量；产品 logo 与内置主题 JSON 迁入产品包 `assets/`。
  - 边界测试新增产品包依赖与源码边界检查（`keyide-ui` 边界测试 7 项）：产品包正式/开发依赖只允许 `keyide-ui`+`keyide-platform`、生产源码禁止 `gpui_kit`/`gpui`/`keyide::`；`keyide-ui`/`keyide-platform` 不得依赖产品包。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 445 + 平台 407（5 ignored）+ 进程集成 3 + keyide-product-idea 3 + keyide-product-minimal 1 + keyide-ui 77 = 936 passed（5 ignored，0 failed）**；产品包独立测试、边界测试、现有主题/产品/最小产品/EP 集成测试保持。
- 仍待推进（UIF-7 后续阶段）：按确认后的分类继续迁移——设置目录/专属设置页/schema、菜单动作/快捷键/设置入口/默认布局迁 `keyide-ui`；Commit/Diff 面板与 Git 动作迁 `keyide-plugin-git`、Targets 面板迁 `keyide-plugin-cmake`、PR 占位 UI 迁 `keyide-plugin-vcs-github`、终端面板 UI 迁 `keyide-ui`（通用面板）；自定义主题/渐变/图标资产、语言包、剩余产品专属窗口迁 `keyide-product-idea`；通用面板与 `workspace`/`chrome`/`dock`/`settings`/`theme` 通用宿主/渲染迁 `keyide-ui`（产品包/插件通过 `keyide_ui::kit`/暴露接口实现视图，不直接依赖 gpui-kit）；根 `src/` 收敛为启动/组合根并补根包源码边界白名单；`minimal` 独立验证不依赖 IDEA 包。

#### 2026-12-19 UIF-7 阶段 2：插件化拆分（Git / CMake / Terminal / GitHub）

- 分类决策（用户确认）：
  - **通用内容**：设置目录/专属设置页/设置 schema、菜单动作、快捷键、设置入口菜单、默认布局、通用设置与约定、通用面板（含 `build` 与 `search`）；通用主题系统与外观切换机制；语言基础设施（`src/language/*` 的 LSP/PSI/高亮等）；非 UI 领域运行时与服务。
  - **产品专属内容**：品牌/logo/Home 标题/欢迎屏/onboarding/通知分组；自定义主题（IDEA Islands JSON、主题 schema/解析/加载、渐变主题、图标主题/图标资产）；语言包（`src/i18n.rs` 内置文案包 + `src/language_pack.rs` 内置语言支持包）；剩余产品专属窗口/占位；产品插件清单。
  - **插件形式**：Git、CMake、Terminal、GitHub 都拆成独立插件 crate；插件只依赖 `keyide-ui` + `keyide-platform`，不直接依赖 `gpui-kit`/`gpui`；产品包只决定加载哪些插件，不写死插件内部实现。
- 代码（提交 `f3f3715`）：
  - 新建 `crates/keyide-plugin-git`（从 `src/plugins/git.rs` 迁入：Git VCS 实现/差异内容来源/`diff` 工具窗描述符）；
  - 新建 `crates/keyide-plugin-cmake`（从 `src/plugins/cmake.rs` + `cmake/parser.rs` + `cmake/parser/lexer.rs` + `cmake/tests.rs` 迁入；CMake 同步服务的 gpui 集成测试留在根包 `src/plugins/cmake_sync_tests.rs`）；
  - 新建 `crates/keyide-plugin-terminal`（从 `src/plugins/terminal.rs` 迁入）；
  - 新建 `crates/keyide-plugin-vcs-github`（从 `src/plugins/vcs_github.rs` 迁入）；
  - 根包 `src/plugins/{git,cmake,terminal,vcs_github}.rs` 改为薄 re-export 兼容入口；workspace members/default-members 与根 Cargo 依赖加入 4 个插件 crate；
  - `keyide-ui` 边界测试扩为扫描产品包 + 4 个插件 crate：正式/开发依赖只允许 `keyide-ui`/`keyide-platform`（不直接依赖 `gpui-kit`/`gpui`）、生产源码禁止 `gpui_kit`/`gpui`/`keyide::`；当前插件 crate 暂只依赖 `keyide-platform`（迁入 UI 面板时再加 `keyide-ui`，走 `keyide_ui::kit`/暴露接口）。
  - 临时偏差：插件图标 `include_bytes!` 暂指向根包 `src/assets/icons/`（待图标包整体迁入产品包后改为插件/产品资产）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 438 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 3 + keyide-product-minimal 1 + keyide-ui 77 = 936 passed（5 ignored，0 failed）**（CMake 7 项测试从根包迁到插件 crate，总数不变；Git 相关测试仍在根包 `src/vcs/tests.rs` 通过 re-export 消费插件实现）。
- 下一步（UIF-7 阶段 3）：Commit/Diff 面板与 Git 动作迁 `keyide-plugin-git`、Targets 面板迁 `keyide-plugin-cmake`、PR 占位 UI 迁 `keyide-plugin-vcs-github`、终端面板 UI 迁 `keyide-ui`；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；自定义主题/渐变/图标资产与语言包迁 `keyide-product-idea`；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3a：Build 通用面板、minimal 插件/i18n/图标资产迁产品包

- 代码（提交 `9a68c77`）：
  - `keyide-ui::panels` 新增 `PanelKind::Build` 与 `build` 通用面板描述符（`builtin_general_panels()` 9 项：Run/Debug/Terminal/Problems/Structure/Notifications/ProjectTree/Build/Search）；产品工厂表 `general_panel_factory(Build)` 映射 `build_factory`；`keyide-product-idea::PRODUCT_PANEL_KEYS` 去除重复的 `build`（改为 `editor/commit/targets/diff`）。
  - `MinimalPlugin`（项目树 + 通知两个工具窗）迁入 `crates/keyide-product-minimal`，新增插件贡献测试；根 `src/plugins/minimal.rs` 改为薄 re-export。
  - 内置 i18n 语言包（zh-CN/en-US 文案）迁入 `keyide-product-idea::i18n_bundles()`，根 `src/i18n.rs` 只保留装配/查表适配；产品包测试覆盖语言包内容。
  - 122 个图标资产（`src/assets/icons/` 含 `light/`）迁入 `crates/keyide-product-idea/assets/icons/`；CMake/Terminal/GitHub 三个插件图标复制到各自 `crates/keyide-plugin-*/assets/icons/` 并改为本地 include；根 `src/theme/icon_table.rs`、`src/dock/tree.rs`、`src/plugins/platform.rs` 改为引用产品包图标路径；`tools/extract-platform-icons.py`/`extract-light-icons.py` 输出目录与 include 路径同步更新。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 438 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 3 + keyide-product-minimal 2 + keyide-ui 77 = 937 passed（5 ignored，0 failed）**。
- 仍待推进（阶段 3b）：Commit/Diff 面板与 Git 动作迁 `keyide-plugin-git`、Targets 面板迁 `keyide-plugin-cmake`、PR 占位 UI 迁 `keyide-plugin-vcs-github`、终端面板 UI 迁 `keyide-ui`；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；`src/theme/*` 解析/schema/渐变与 `language_pack.rs` 迁 `keyide-product-idea`；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3b：platform 插件独立 + 产品插件 ID 清单 + 渐变主题迁移

- 代码（提交 `48bf6ed`、`fbdfab2`）：
  - 新建 `crates/keyide-plugin-platform`：从 `src/plugins/platform.rs` + `platform/command_runner.rs` 迁入 `PlatformPlugin`（11 个内置工具窗描述符、GDB 默认调试适配器、命令测试 runner 提供者）；9 个平台插件图标复制到插件本地 `assets/icons/`；根 `src/plugins/platform.rs` 保留薄 re-export；边界测试扫描覆盖 `keyide-plugin-platform`。
  - 产品插件清单 ID 数据化：`keyide-product-idea::PLUGIN_IDS = ["platform","vcs-github","terminal","cmake","git"]`，`keyide-product-minimal::PLUGIN_IDS = ["minimal"]`；根 `src/plugins/mod.rs` 测试对齐产品包清单。
  - 自定义主题渐变算法：`src/theme/gradient.rs` 迁入 `crates/keyide-product-idea/src/gradient.rs`（`pub mod gradient`，用 `keyide_ui::kit` 类型，不直接依赖 gpui-kit），根 `src/theme/gradient.rs` 保留薄 re-export；4 项像素/PNG 测试随迁产品包。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 434 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 7 + keyide-product-minimal 2 + keyide-ui 77 = 937 passed（5 ignored，0 failed）**（渐变 4 项测试从根包迁到产品包，总数不变）。
- 仍待推进（阶段 3c）：Commit/Diff 面板与 Git 动作迁 `keyide-plugin-git`、Targets 面板迁 `keyide-plugin-cmake`、PR 占位 UI 迁 `keyide-plugin-vcs-github`、终端面板 UI 迁 `keyide-ui`；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；`src/theme/*` 解析/schema/loader/icons 与 `language_pack.rs` 迁 `keyide-product-idea`；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3c：语言包数据层迁入 IDEA 产品包

- 代码（提交 `a99fc2a`）：
  - 新增 `crates/keyide-product-idea/src/language_pack.rs`：`file_type_descriptors()`（12 个默认文件类型）与 `language_descriptors()`（8 个默认语言/语法/LSP 配置）从根包 `src/language_pack.rs` 迁入产品包；产品包测试覆盖核心语言/文件类型/LSP 配置。
  - 根 `src/language_pack.rs` 保留 `LANGUAGE_PACK_PLUGIN`/贡献批次/安装与回滚装配逻辑，数据函数委托 `keyide_product_idea::language_pack`；Tree-sitter 语法/PSI 贡献仍在产品核心语言模块（通用基础设施）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 434 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 8 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**。
- 仍待推进（阶段 3d）：插件 UI 面板迁移（Commit/Diff→Git 插件、Targets→CMake 插件、PR 占位→GitHub 插件、终端面板→keyide-ui）；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；`src/theme/*` 解析/schema/loader/icons 迁产品包；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3d：图标主题/图标表实现迁入 IDEA 产品包

- 代码（提交 `955db3a`）：
  - `src/theme/icons.rs` 迁入 `crates/keyide-product-idea/src/icons.rs`（`IconTheme`/`install`/`set_selection`/`sync_to_theme_mode`/`active_id`/`available`/`icon`），使用 `keyide_ui::kit::{App, Global}` 与 `keyide_ui::kit::component::ActiveTheme/ThemeMode`，不直接依赖 gpui-kit；
  - `src/theme/icon_table.rs` 迁入 `crates/keyide-product-idea/src/icon_table.rs`（公开 `IconAsset`/`ICON_TABLE`，图标路径相对产品包 `../assets/icons/`）；
  - 根 `src/theme/icons.rs` 保留薄 re-export + 2 项 gpui 图标主题测试适配；根 `src/theme/mod.rs` 的 `ui_icon_registry` 改用产品包 `icon_table::ICON_TABLE`；
  - `tools/extract-light-icons.py` 输出路径更新为产品包 `src/icon_table.rs` 与 `../assets/icons/...`。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 434 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 8 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**。
- 仍待推进（阶段 3e）：插件 UI 面板迁移（Commit/Diff→Git 插件、Targets→CMake 插件、PR 占位→GitHub 插件、终端面板→keyide-ui）；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；`src/theme/*` 解析/schema/loader/icons 迁产品包；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3e：主题 schema/解析/loader 迁入 IDEA 产品包

- 代码（提交 `f4d6fa9`）：
  - 新增 `crates/keyide-product-idea/src/theme/{mod,schema,resolve,loader}.rs`：主题 JSON schema（`ThemeSet`/`Theme`/`IdeSection`）、令牌解析（`IdeTheme`/`Chrome`/`Editor`/`Tree`/`Settings`/`Vcs`/`Syntax` 等全部令牌结构、`resolve`/`build`/`unread_*`/`close_to`）与内置/目录主题加载（`builtin`/`builtin_default`/`discover`/`parse_source`）迁入产品包；
  - 使用 `keyide_ui::kit` 类型与 `keyide_platform::{serde, serde_json}` 重导出（`#[serde(crate = "keyide_platform::serde", default)]`），产品包仍只依赖 `keyide-ui` + `keyide-platform`，不直接依赖 gpui-kit/serde crate；
  - 根 `src/theme/mod.rs` 保留主题当前态/切换/外观适配与测试，引用 `keyide_product_idea::theme::{loader, resolve}`；`src/theme/{schema,resolve,loader}.rs` 删除（已迁）；
  - 主题 schema/解析/loader 的 32 项测试随迁产品包（`keyide-product-idea` 40 tests）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 402 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 40 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**（主题解析测试从根包迁到产品包，总数不变）。
- 仍待推进（阶段 3f）：插件 UI 面板迁移（Commit/Diff→Git 插件、Targets→CMake 插件、PR 占位→GitHub 插件、终端面板→keyide-ui）；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；`src/theme/*` 解析/schema/loader/icons 迁产品包；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3f：主题当前态/切换/外观适配迁入 IDEA 产品包

- 代码（提交 `48676cf`）：
  - 根 `src/theme/mod.rs` 生产实现（当前主题状态 `CurrentTheme`、`install`/`install_with_application`、`theme`/`available`/`activate_theme`/`set_syntax_theme`、`syntax`/`stripe`/`chrome`/`title_bar`/`header`/`tree`/`settings`/`editor`/`drag`/`vcs` 访问器、`blend_colors_in_rgb`、`apply_editor_surface`、`ui_theme`/`ui_theme_metadata`/`ui_component_style`/`ui_icon_registry` 通用主题适配）迁入 `keyide-product-idea::theme`；
  - 使用 `keyide_ui::kit` 类型与 `keyide_platform::serde_json`，不直接依赖 gpui-kit；19 项主题令牌/适配测试随迁产品包；3 项依赖根包 `app::init` 的 `ui_adapter_tests` 留在根包 `src/theme/mod.rs` 薄出口；
  - 根 `src/theme/mod.rs` 仅保留 `gradient`/`icons` 薄 re-export 与 `ui_adapter_tests`。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 383 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**（19 项主题测试从根包迁到产品包，总数不变）。
- 仍待推进（阶段 3g）：插件 UI 面板迁移（Commit/Diff→Git 插件、Targets→CMake 插件、PR 占位→GitHub 插件、终端面板→keyide-ui）；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3g：VCS 运行时迁入 Git 插件 crate

- 代码（提交 `3f813aa`）：
  - `src/vcs.rs`（`VcsRuntime`/`VcsStatus`/`VcsOperation`/`relative_display`/`diff_request_for` 及状态刷新、差异读取、暂存/取消暂存/提交/回滚/推送逻辑）迁入 `crates/keyide-plugin-git/src/vcs.rs`，通过 `keyide_ui::kit::Context` 与 `keyide_ui::runtime::TaskServiceGpuiExt` 使用 UI 框架能力；
  - `keyide-plugin-git` 新增 `keyide-ui` 依赖（正式依赖仍只有 `keyide-ui` + `keyide-platform`）；`lib.rs` 暴露 `vcs` 模块与运行时类型；
  - 根 `src/vcs.rs` 改为薄 re-export + 根包 VCS 集成测试入口（`src/vcs/tests.rs` 保留）；`relative_display`/`diff_request_for` 改公开供根包与测试消费。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；`cargo test --workspace` 全绿：**根包 383 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**（VCS 集成测试保留根包，测试总数不变）。
- 仍待推进（阶段 3h）：Commit/Diff 面板与 Git 动作迁 `keyide-plugin-git`；Targets 面板迁 `keyide-plugin-cmake`；PR 占位 UI 迁 `keyide-plugin-vcs-github`；终端面板 UI 迁 `keyide-ui`；通用设置/菜单/动作/快捷键/默认布局迁 `keyide-ui`；根 `src/` 收口与 minimal 独立验证。

#### 2026-12-19 UIF-7 阶段 3h：通用面板框架/令牌/主题与图标快照基础设施（完成，提交 `729b7a3`、`6993c7f`）

- `PanelName`/`PanelFacts`/`PanelFactory` 迁入 `keyide-ui::panels`；令牌结构（Stripe/Chrome/TitleBar/Insets/Header/Tree/Editor/Settings/DragPreview/Vcs/Syntax/Parts/IdeTheme）迁入 `keyide-ui::design::tokens`，产品主题 `resolve.rs` 复用；`keyide_ui::design` 新增当前主题令牌/字体/图标快照全局（`install_current_ide_theme/current_ide_theme`、`install_current_icons/current_icon`、`install_current_fonts/current_mono_font/current_ui_font`），产品 `theme`/`icons` 切换时镜像更新；
- `keyide-ui::panels` 新增面板可见性 provider、面板服务注册表（按类型与按面板名）、面板数据信号 `PanelDataSignal`；根 `app::finish_install` 安装可见性 provider，根 `workspace_session::install` 注册全部会话实体服务。
- 验证：全量门禁全绿；**根包 383 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 77 = 938 passed（5 ignored，0 failed）**。

#### 2026-12-19 UIF-7 阶段 3i：终端运行时与终端面板迁入 keyide-ui（完成，提交 `5962809`）

- `src/terminal_runtime/{mod,tests}.rs` 迁入 `crates/keyide-ui/src/terminal/{mod,tests}.rs`（5 项运行时测试随迁；`test_begin_command`/`test_process_event` 公开供根包集成测试）；根 `src/terminal_runtime/mod.rs` 改薄 re-export；
- `src/dock/terminal.rs` 迁入 `keyide-ui::panels::terminal::TerminalPanel`：构造器接收 `Option<Entity<TerminalRuntime>>`，主题改用 `current_ide_theme`/`current_mono_font`，可见性走 `is_panel_visible`，去掉产品字体硬编码；根 `src/dock/terminal.rs` 薄出口 + 集成测试，`terminal_factory` 传入会话终端服务。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3j：差异面板迁入 Git 插件 crate（完成，提交 `679a05f`）

- `src/dock/diff.rs` 迁入 `crates/keyide-plugin-git/src/diff.rs`（`DiffPanel`），改用 `keyide_ui::kit`、`keyide_ui::design::{current_ide_theme,current_icon,ColorUtil}`、`keyide_ui::panels::{PanelFacts,panel_service,is_panel_visible}` 与 `Entity<VcsRuntime>` 面板服务；根 `src/dock/diff.rs` 薄出口 + 集成测试保留；`keyide-plugin-git` 的 UI 依赖仍仅 `keyide-ui`+`keyide-platform`。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3k：提交面板迁入 Git 插件 + 面板宿主回调/文件图标 provider（完成，提交 `472067e`）

- `src/dock/commit.rs` 迁入 `crates/keyide-plugin-git/src/commit.rs`（`CommitPanel`），主题/图标改用通用快照，`ShowDiffAction` 走 `keyide_ui::actions`；`keyide-ui::panels` 新增 `PanelHostCallbacks`（打开文件/信息通知/确认对话框，产品注入）、`keyide_ui::design` 新增 `FileIconProvider`/`current_file_icon`（根 `app` 注入 `tree::file_icon_for_path`）；根 `src/dock/commit.rs` 薄出口 + 集成测试保留。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3l：目标面板迁入 CMake 插件（完成，提交 `9eb9602`）

- `src/dock/targets.rs` 迁入 `crates/keyide-plugin-cmake/src/targets.rs`（`TargetsPanel`），依赖 `keyide_ui::panels::TargetsPanelService` 中性 DTO/回调；`keyide-ui::panels` 新增 `PanelDataSignal`、`TargetRowView`、`TargetsPanelSnapshot`、`TargetsPanelService`；根新增 `src/targets_service.rs` 投影导入/构建运行时并注册服务；根 `src/dock/targets.rs` 薄出口 + 集成测试。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3m：拉取请求占位面板迁入 vcs-github 插件（完成，提交 `5442e88`）

- 新增 `crates/keyide-plugin-vcs-github/src/pull_requests.rs`（`PullRequestsPanel`），`keyide-plugin-vcs-github` 新增 `keyide-ui` 依赖；`keyide-ui::panels` 新增插件面板工厂注册表 `register_panel_factory/plugin_panel_factory`，`factory_for` 优先解析插件工厂；根 `src/plugins/mod.rs` 注册 `pull-requests` 工厂，`product.rs` 暴露 `register_plugin_ui` 由 `finish_install` 调用。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3n：设置入口菜单组件迁入 keyide-ui（完成，提交 `9decbe4`）

- 新增 `keyide_ui::settings::entry_menu`：中性菜单 DTO、`SettingsEntryMenuConfig`/`install_settings_entry_menu` 注入、通用弹窗渲染/键盘/外部点击/选择；根 `src/settings_entry_menu/mod.rs` 保留产品菜单数据与命令路由注入；`keyide_ui::design::UiFonts` 增加 UI 字体并新增 `current_ui_font`，产品主题安装 `mono`/`ui` 字体。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3o：默认停靠布局占比/尺寸计算迁入 keyide-ui（完成，提交 `586afa8`）

- `dock_weight`/`dock_size_for`/`DOCK_PLACEMENTS` 及对应单测迁入 `keyide_ui::tool_windows::layout`，根 `src/dock/layout.rs` 复用通用实现并保留停靠区装配/重建适配。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3p：构建/运行控制台面板迁入 keyide-ui（完成，提交 `c9d3f3f`）

- 新增 `keyide_ui::panels::console`（`ConsolePanelService`/`ConsolePanel` 通用控制台面板）；`keyide-ui::panels` 新增按面板名注册的 `register_named_panel_service/named_panel_service`；根新增 `src/console_services.rs` 投影 Run/Build 状态与输出并注册服务；根 `src/dock/{build,run}.rs` 薄出口。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3q：通知中心面板迁入 keyide-ui（完成，提交 `8a4bced`）

- `src/dock/notifications.rs` 迁入 `keyide_ui::panels::notifications::NotificationsPanel`，通过面板服务取 `Entity<NotificationRuntime>`，主题走 `current_ide_theme`；根 `src/dock/notifications.rs` 薄出口 + 集成测试（`src/dock/notifications/tests.rs`）。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3r：问题/结构面板迁入 keyide-ui（完成，提交 `4f6a28e`）

- 新增 `keyide_ui::panels::{problems,structure}`（`ProblemsPanelService`/`StructurePanelService` 中性 DTO/跳转回调）；根新增 `src/editor_panel_services.rs` 投影 EditorSession 诊断与大纲并注册服务；根 `src/dock/{problems,structure}.rs` 薄出口 + 集成测试保留。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3s：调试面板迁入 keyide-ui（完成，提交 `8ed1ab1`）

- 新增 `keyide_ui::panels::debug`（`DebugPanelService`/`DebugPanel` 快照与跳转/移除断点回调）；根新增 `src/debug_panel_service.rs` 投影 DebugRuntime 状态/断点/栈帧/变量/输出；根 `src/dock/debug.rs` 薄出口 + 集成测试保留。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3t：设置分类目录数据迁入 IDEA 产品包（完成，提交 `0c881d9`）

- `src/settings/{tree,catalog,catalog_ide,catalog_build,catalog_language,catalog_tools}.rs` 迁入 `keyide_product_idea::settings_catalog`（使用平台 `settings_pages` 与 `Application::i18n()`，不依赖根包）；根 `src/settings/{tree,catalog}.rs` 薄 re-export。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3u：通用占位面板迁入 keyide-ui（完成，提交 `174a164`）

- `PlaceholderPanel` 与 `placeholder_factory` 迁入 `keyide_ui::panels::placeholder`，可见性走 `is_panel_visible`；根 `src/dock/panels.rs` 薄调用通用工厂。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3v：设置 schema 实现迁入 keyide-ui（完成，提交 `5ae1bf0`）

- `src/settings_schema.rs` 生产实现迁入 `keyide_ui::settings::schema`（类型/键/校验/注册/读写入口，使用 `keyide_platform::serde` 重导出保持产品包/UI 边界）；默认调试适配器通过 `install_default_debug_adapter` 由宿主注入；根 `src/settings_schema.rs` 保留 `register` 薄适配与原有 4 项测试。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3w：产品约定数据迁入 IDEA 产品包（完成，提交 `943e4b4`）

- `src/product_conventions.rs` 迁入 `keyide_product_idea::product_conventions`（编译数据库产物 key、测试命令 key、默认 GDB DAP 配置）；根 `src/product_conventions.rs` 薄 re-export。
- 验证：全量门禁全绿；测试总数保持 938。

#### 2026-12-19 UIF-7 阶段 3x：根包收敛白名单与 minimal 独立性边界门禁（完成，提交 `17c84f9`）

- `crates/keyide-ui/src/boundary_tests.rs` 新增 2 项门禁：`root_crate_source_stays_within_transitional_whitelist`（根 `src/` 顶层过渡白名单 + 已迁模块必须保持薄出口、禁止 `impl Render`/`impl BasePanel`/`impl Panel for`/`gpui_kit::` 回流）与 `minimal_product_package_is_independent_of_idea_package_and_assets`（minimal 不得依赖/引用 IDEA 产品包、主题资产或 IDEA 插件）。
- 验证：全量门禁全绿；**根包 378 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 84 = 940 passed（5 ignored，0 failed）**。
- 偏差/仍待推进：`src/action/*`、`src/settings/*`（窗口/专属页）、`src/appearance.rs`、`src/dock/{editor,tree,layout,panels,tool_windows,dnd,persistence,locator,skin}.rs`、`src/chrome/*`、`src/workspace*.rs`、`src/local_history.rs`、语言基础设施/运行时仍留根包；根包过渡白名单已锁定现状，后续按同样小步迁移。

#### 2026-12-20 UIF-7 阶段 3y：外观切换运行时迁入 keyide-ui（完成，提交 `a3ba784`）

- 新增 `keyide_ui::design::appearance`（`AppearanceHost` 注入 + 通用外观装配/切换/持久化），使用通用 `keyide_ui::settings::schema` 与平台 i18n；根 `src/appearance.rs` 保留薄适配、产品主题/图标/i18n 提供者注入与原有集成测试。
- 验证：全量门禁全绿；**根包 378 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 84 = 940 passed（5 ignored，0 failed）**。

#### 2026-12-20 UIF-7 阶段 3z：动作状态版本源迁入 keyide-ui（完成，提交 `cdf990b`）

- `src/action/state.rs` 生产实现（`ActionState`/`install`/`bump`）迁入 `keyide_ui::actions::state`；根 `src/action/state.rs` 薄 re-export + 原有集成测试保留。
- 验证：全量门禁全绿；测试总数保持 940。

#### 2026-12-20 UIF-7 阶段 3aa：项目树面板迁入 keyide-ui（完成，提交 `6683e13`）

- 新增 `keyide_ui::panels::tree`（`ProjectTreePanelService`/`ProjectTreePanel`/行 DTO/图标视图/行落点几何）；根新增 `src/tree_panel_service.rs` 投影 FileTreeState 行/图标资产/点击与展开回调并注册服务；根 `src/dock/tree.rs` 薄出口 + 测试（`src/dock/tree/tests.rs`）；根边界白名单登记 `tree_panel_service.rs` 与 `dock/tree.rs` 薄出口门禁。
- 验证：全量门禁全绿；**根包 378 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 84 = 940 passed（5 ignored，0 failed）**。
- 偏差/仍待推进：动作内核/载体/键位/命令面板（`src/action/*`）、设置窗口与专属页（`src/settings/*`）、编辑器/停靠/壳层宿主（`src/dock/{editor,layout,panels,tool_windows,dnd,persistence,locator,skin}.rs`、`src/chrome/*`、`src/workspace*.rs`）、Local History 窗口与语言基础设施/运行时仍留根包；根包过渡白名单已锁定现状，后续按同样小步迁移。

#### 2026-12-20 UIF-7 阶段 3ab：本地历史窗口 UI 迁入 IDEA 产品包（完成，提交 `11471aa`）

- `src/local_history.rs` 的 Local History 窗口 UI（`LocalHistoryView`/`LocalHistoryScope`/窗口槽位/差异预览/标签/还原）迁入 `keyide_product_idea::local_history`，使用 `keyide_ui::kit`、当前主题/图标/字体快照与 `panel_host` 确认框回调；宿主通过 `LocalHistoryHost` 注入工程、VCS 刷新与 DialogService；根 `src/local_history.rs` 保留 `open` 组合根适配与原有集成测试。
- 验证：全量门禁全绿；**根包 378 + 平台 407（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 84 = 940 passed（5 ignored，0 failed）**。

#### 2026-12-20 UI 地基 F-2：工具窗注册表与面板工厂反转（完成）

- `keyide_ui::tool_windows::registry`：`Registry`/`ToolWindowContribution`/`PanelFactoryResolver` Global 迁入通用层；`Registry::from_extensions` 投影平台 `TOOL_WINDOW_EP`，工厂惰性解析优先级固定为 **插件工厂注册表 → 产品解析器 → `keyide_ui::panels` 通用默认工厂 → 占位工厂**；未安装解析器时通用面板走默认工厂、未知面板走占位工厂。
- `keyide_ui::panels::factories`：`PanelFactoryTable` 与通用面板默认工厂（console/debug/terminal/problems/structure/notifications/tree/search/placeholder）迁入通用层；`general_factory_table()`/`general_panel_factory()` 由 `builtin_general_panels()` 描述符驱动；新增 resolver 优先级/未安装 fallback/插件覆盖测试与通用工厂表测试。
- 插件工厂：`keyide_plugin_git::{commit_factory,diff_factory}`、`keyide_plugin_cmake::targets_factory`、`keyide_plugin_vcs_github::pull_requests_factory` 由 `src/plugins/mod.rs::register_panel_factories(cx, profile)` 按活动产品插件表注册（minimal 不注册未装载插件工厂）；`product::register_plugin_ui` 传入当前产品。
- 根包：`src/plugin/mod.rs` 变薄 re-export（纳入 `MIGRATED_THIN_ROOT_FILES` 门禁）；`src/dock/panels.rs` 只保留编辑区工厂（F-7 迁出）与 gpui-kit 注册桥接，`install_factory_resolver` 在 `finish_install` 安装；`product.rs` 测试改为校验通用工厂表 + 产品专属 key 集合；根包薄出口补过渡期 `#[allow(unused_imports)]`，终端会话读取入口保留测试/诊断标注。
- 验证：全量门禁全绿；**根包 374 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 97 = 951 passed（5 ignored，0 failed）**。

#### 2026-12-20 UI 地基 F-3：产品品牌/外观/标题栏渐变/工具栏与状态栏内容外置（完成）

- `keyide_ui::design` 新增 `content`（`TitleBarContent`/`TitleBarIcons`/`StatusBarContent`/`StatusBarProductItem` 快照 + `install_*/current_*`，未安装回退中性默认值）与 `gradient`（`TitleBarGradientParams`/`TitleBarGradientProvider`/`current_title_bar_gradient` + 纯色 PNG 降级 `SolidTitleBarGradientProvider`）；`tokens` 补 `current_title_bar/current_chrome/current_stripe/current_settings/current_syntax` 通用令牌访问器。
- `keyide-product-idea::chrome` 提供产品内容：标题栏图标 key（含 `rust@20x20`）/文案（`新建会话`）/默认工程占位（`keyide/main/dev/Run keyide`）、状态栏 `Cargo Check` 产品项与 `IdeaTitleBarGradientProvider`（委托 `gradient::image`）；`keyide-product-minimal::chrome` 提供最小产品中性内容（无 IDEA 产品项/图标 key）；`product::install` 按产品安装品牌 + 标题栏/状态栏内容 + 渐变提供者（minimal 安装纯色降级提供者）。
- 根 `chrome/title_bar.rs` + `widgets.rs` 改读 `current_ide_theme`/`current_icon`/`current_title_bar_content`/`ProductBrand`，移除产品图标 key/文案硬编码与 `crate::theme` 直接引用；`chrome/status_bar.rs` 改读 `current_status_bar_content`/`current_product_brand`/`current_icon`，产品项渲染保持原几何/像素；`workspace.rs` 与 `action/expanded_menu.rs` 渐变改走 `current_title_bar_gradient`，标题栏占位事实来自产品内容快照。
- 验证：全量门禁全绿；**根包 375 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 62 + keyide-product-minimal 3 + keyide-ui 100 = 959 passed（5 ignored，0 failed）**；标题栏三态/窗口按钮/Home 品牌/运行态、状态栏任务区/几何/`Cargo Check`、渐变像素测试保持；新增内容快照安装/覆盖、渐变提供者覆盖/降级、产品内容与 minimal 独立性测试。

#### 2026-12-20 UI 地基 F-4：动作框架迁移（ActionHost + 动作目录外置）（完成）

- `keyide_ui::host` 新增 `ActionHost` trait/Global（`application/project/context_data/ui_context/log_error/open_settings/open_file_at/search_everywhere/notify_warning/invoke_handler`），根 `src/host.rs` 新增 `RootActionHost` 适配 kernel/workspace_runtime/workspace_session/settings/search_everywhere；`host` 测试覆盖未安装降级与多窗口上下文隔离。
- `keyide_ui::actions` 新增：`builtin`（所有 `*_actions` 动作结构体、`Focus/Hide/OpenToolwindowMenu`/`ResetToolWindowLayoutAction`/`ToggleMainMenu`/`GotoAction`、`MENU_SEARCH/MENU_ONLY`）、`kernel`（`ActionId`/`Kind`/`Entry`/`Member`/`Group`/`Presentation`/`ActionRegistry`/`ActionContext`/`present`/`install`/`refresh_application_actions`/`ActionCatalogProvider` 与目录 DTO 贡献）、`rules`/`tree`/`search`/`views`/`keymap`/`carrier`/`palette`/`expanded_menu`；动作目录通过 `ActionCatalogProvider` 注入，`present`/`install` 经 `ActionHost` 取上下文与日志；未安装目录提供者显式降级并记录失败。
- `keyide_product_idea::action_catalog`：IDEA 动作目录/菜单标题/占位动作/贡献 DTO 迁入产品包并实现 `ActionCatalogProvider`；`keyide_product_minimal::action_catalog`：minimal 独立最小动作目录（File/Window 组 + 核心动作，不含 IDEA 目录）；`product::install` 安装当前产品目录提供者，`app::declare_core_extensions` 按产品目录注册 `ACTION_EP`/`ACTION_GROUP_EP`。
- 根包：`src/action/{mod,rules,tree,search,views,keymap,carrier,palette,expanded_menu,catalog}.rs` 与 `*_actions.rs` 变薄 re-export 并纳入 `MIGRATED_THIN_ROOT_FILES` 门禁；根集成测试保留在 `src/action/*_tests.rs`；`dock/mod.rs`/`chrome/title_bar.rs` 改从通用 builtin 重导出动作类型。
- 验证：全量门禁全绿；**根包 362 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 62 + keyide-product-minimal 4 + keyide-ui 115 = 962 passed（5 ignored，0 failed）**；动作表/菜单/占位/快捷键/命令面板/展开菜单/插件动作/动态刷新测试保持；新增 ActionHost 多窗口隔离、目录提供者缺失降级/安装覆盖/贡献 DTO、minimal 目录独立性测试。
- 偏差/仍待推进：`src/workspace_action_handlers.rs` 仍是 `Workspace` 的方法适配器（通用动作处理器需随 Workspace 在 F-6 迁入 `keyide_ui::workbench`；`ActionHost::invoke_handler` 钩子已预留）；`settings/keymap` 仍经根 `settings_schema` 薄出口读写（F-5 接 SettingsHost）。

#### 2026-12-20 UI 地基 F-5：设置窗口与专属页迁移（SettingsHost + 产品页面 provider）（完成）

- `keyide_ui::host::SettingsHost` 扩展：语言服务器模板/健康/重启、运行/调试/测试/语言热重载、插件宿主管理（managed/enabled/restart/stop）与语言/Extension Host 订阅；根 `src/host.rs` 新增 `RootSettingsHost` 适配 `kernel`/`workspace_runtime`/`workspace_session`/`extension_host_runtime`。
- `keyide_ui::settings::ui`：通用设置窗口壳迁入（`SettingsView` 单实例/初始请求/父窗口绑定、`render`/`sidebar`/`chrome`/`icons`/`content`/`actions`/`forms`/`drafts`/`tree`/`operations`）；`SettingsCatalogProvider`/`SettingsPagesProvider`/`SettingsPagesController`/`SettingsPageInit`/`SettingsApplyContext` 注入目录与产品页状态机；未安装 provider 显式降级为空树/空控制器/占位页；`SettingsView` 提供 `tree/message/error_page/search_input/selected_page` 等只读访问器。
- `keyide_product_idea::settings_pages`：IDEA 设置页（appearance/keymap/run-debug-test/language_servers/plugins/operations/plugin schema）与产品文案/草稿迁入，使用 `keyide_ui::kit`、通用表单/草稿与 `SettingsHost`；`settings_catalog::tree` 改为薄 re-export 通用树模型；`IdeaSettingsPagesProvider`/`IdeaSettingsCatalogProvider` 由产品包安装。`keyide_product_minimal::settings_catalog` 独立最小目录；minimal 使用 `EmptySettingsPagesProvider`。
- 根包：`src/settings/*` 仅保留 `mod.rs`（组合根入口、当前产品目录搜索/通用目录投影适配、集成测试）与 `catalog.rs`/`tree.rs` 薄出口，旧设置实现文件删除；`src/operations.rs` 变薄 re-export；`src/settings/{mod,catalog,tree}.rs` 与 `operations.rs` 纳入 `MIGRATED_THIN_ROOT_FILES` 门禁；`search_everywhere` 设置类别优先经 native App + 已安装目录 provider 搜索。
- 验证：全量门禁全绿；**根包 363 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 118 = 968 passed（5 ignored，0 failed）**；设置窗口/搜索/Apply/Reset/插件页/运行时插件设置/键位/外观/语言服务器测试保持；新增 provider 缺失降级/安装覆盖/控制器委托 Apply、IDEA 目录 provider、minimal 设置目录、父窗口工程绑定与重开重绑（多窗口设置隔离）测试。
- 偏差/仍待推进：目录/页面 provider 以 `keyide_ui::settings::ui` Global 注册（与 F-2/F-4 provider 模式一致），未按早期草案放进 `SettingsHost` 方法；`NodeKind` 保留为通用页面类别分发枚举，具体页面映射在产品包；旧 `SettingsDialog`/`SettingsSession` 框架与 `SettingsView` 新壳并存（插件 Configurable 页由产品 `plugin_page` 渲染）；根 `settings::generic_catalog` 仅保留测试/兼容入口。

#### 2026-12-20 UI 地基 F-6：Dock/ToolWindow/Chrome/Workspace 迁移（完成）

- `keyide_ui::tool_windows::dock` 承接工具窗口布局真源（`layout_state`/`persistence`，按 `HostWindowId` 隔离，删除 `WorkspaceHandle.tool_layout`）、拖拽（`dnd`）、定位（`locator`）、默认布局（`layout`）、面板工厂桥接（`panels`）与停靠皮肤（`skin`，单面板标题/多标签/更多/隐藏/底线条件）。
- `keyide_ui::chrome` 承接标题栏三态/控件、左右竖条与状态栏；`StatusBarHost` 按显式窗口注入工程/文件/分支数据与活动任务区（缺失宿主回退中性默认，产品项/渐变/图标走设计快照）。
- `keyide_ui::workbench::ide_frame` 承接 `Workspace` 与通用动作处理器（布局恢复/旧版确认、保存防抖、退出刷盘、`FrameHost` 注入会话/窗口绑定/产品领域动作/对话框宿主）；根 `src/workspace.rs` 变薄，`src/workspace_action_handlers.rs` 删除，产品处理器进 `src/host.rs::RootFrameHost`。
- 验证：全量门禁全绿；**根包 348 + 平台 409（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 141 = 976 passed**（5 ignored，0 failed）；提交 `d07e65a`、`c8223ed`、`7b7e0ad`、`52e465d`。
- 偏差/下片入口：`src/dock/panels.rs` 仍留编辑区工厂（F-7）；`src/dock/editor*.rs`、`src/editor_session.rs` 与领域运行时仍留根包，下一棒 F-7。

#### 2026-12-20 UI 地基 F-7：EditorSession / EditorPanel / editor_popups 迁移（完成）

- 语言纯算法（文本位置换算/语法预算/`apply_text_edits`/`LanguageFeatureRouter` 与诊断合并）迁 `keyide_platform::language::{text,edits,router}`；高亮器与诊断转换迁 `keyide_ui::editor::highlighter`。
- `EditorSession` 迁 `keyide_ui::editor::session`（`EditorHost` 注入工程/语言服务/provider 安装/通知/日志；`new_with_project` 显式绑定窗口工程）；属性浮层迁 `keyide_ui::editor::popups`；`EditorPanel` 与工厂迁 `keyide_ui::panels::editor`（`EditorPanelHost` 注入会话/断点/文件图标）；根 `editor_session.rs`、`dock/{editor,editor_popups,panels}.rs` 变薄并纳入薄出口门禁，根 `host.rs::RootEditorHost`/`RootEditorPanelHost` 为产品适配。
- 验证：全量门禁全绿；**根包 337 + 平台 419（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 145 = 979 passed**（5 ignored，0 failed）；提交 `48c9594`、`f1d71e0`、`38b27b3`、`0e633ff`。
- 偏差/下片入口：`src/language/{runtime,providers}.rs` 仍留根包（F-9），领域运行时与组合根适配仍待 F-8。

#### 2026-12-20 UI 地基 F-8.1：索引/任务状态/运行运行时迁移（完成，`3de077d`）

- `keyide_ui::runtime::{index,task_status,run}` 承接 `IndexRuntime`、`TaskStatusRuntime`、`RunRuntime`/`RunStatus`；根 `src/{index_runtime,task_status,run}.rs` 变薄并纳入薄出口门禁；`task_status` 改走 `host_application`，`run` 日志走 `host_services`。
- 验证：索引/任务状态/运行集成测试保持。

#### 2026-12-20 UI 地基 F-8.2：显式窗口运行时收敛与剩余领域运行时迁移（完成，`f254d3c`）

- `keyide_ui::host` 新增应用全局 `install_application`/`current_application` 与日志辅助；`keyide_ui::runtime::window` 提供 `WindowHandle` + 显式 `WindowRuntimeRegistry`（按 `AnyWindowHandle`/`HostWindowId` 严格查询、主/活动运行时、待开队列、关闭清理、`with_active_window`），根 `src/kernel.rs`/`src/window_sessions.rs` 删除，旧 `current_runtime`/`current_handle`/`install_compat`/`with_window_compat`/`WorkspaceHandle.tool_layout` 删除并加门禁 `root_crate_has_no_legacy_window_compat_mirror`。
- `keyide_ui::runtime::{window_sessions,build,debug,file_tree,project_import,test_runtime,extension_host,language,vcs,workspace}`：窗口会话、构建/调试/文件树/导入/测试/扩展宿主/语言服务/VCS 运行时与每窗口 `WorkspaceSession`/`WorkspaceRuntime`（含 `bind_project`）迁入通用层；产品约定经 `LanguageRuntimeOptions`/`WorkspaceRuntimeOptions`/`DebugRuntime::with_default_adapter` 注入（C/C++ 编译数据库参数策略留在根产品适配），`extension_host` 工作区扫描走平台 `LocalFileSystem`+`WorkspaceScanPolicy`。
- `keyide_platform::debug_log`、`keyide_platform::diff::WorkspaceContentSource`、`keyide_ui::search`、`keyide_ui::notifications::toast`、`keyide_ui::dialogs::pending`；`keyide_plugin_git::vcs` 变薄 re-export 通用 VCS 运行时；根 `src/{debug_log,dialogs,kernel,window_sessions}.rs` 删除，`build_runtime.rs`/`debug/mod.rs`/`diff.rs`/`extension_host_runtime.rs`/`file_tree.rs`/`language/runtime.rs`/`notifications.rs`/`project_import.rs`/`search_everywhere.rs` 纳入薄出口门禁；`workspace_session.rs`/`workspace_runtime.rs` 仅作组合根与面板数据服务装配。
- 验证：全量门禁全绿；**根包 331 + 平台 422（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = 981 passed**（5 ignored，0 failed）；新增窗口注册表 2、确认回调 2、删除门禁 1；`debug_log` 3 随迁平台；多窗口恢复/最小产品/运行时插件/E2E 测试保持。
- 下片入口：F-9 语言基础设施与语言包边界拆分；F-10 产品占位与最终根收口；阶段 B 总账 `docs/2026-12-20-idea-community-ui-parity-ledger.md`（`IDEA-THM-04` → `IDEA-SHELL-01`）。

#### 2026-12-20 UI 地基 F-9：语言基础设施分层与独立核心语言包（完成，`4ee58a7`）

- 新增独立 crate `crates/keyide-language-pack-core`：`syntax/`（Tree-sitter Rust/C/C++ grammar/query/折叠/大纲）、`psi.rs`（PSI arena/符号/语法诊断 + `SyntaxSnapshot` 兼容桥 + Stub/LightStubBuilder + locals 查询）、`markdown_psi.rs`（围栏注入/标题大纲/折叠）、`providers.rs`（gpui-kit LSP provider seam，经 `keyide_ui::kit` 使用 gpui-kit）；`contribution_batch`/`install_contributions`/`install_registries` 接收 `keyide-product-idea::language_pack` 注入的文件类型/语言描述，owner `core` 可回滚/重装。
- `keyide_ui::language` 承接语言/文件类型注册表查询、`descriptor_for_path`、`initial_snapshot` 与位置换算重导出；根 `src/language/{psi,markdown_psi,providers,edits}.rs`、`src/language/syntax/`、`src/language/psi/queries/` 删除，`src/language/{mod,highlighter,router,runtime}.rs` 与 `src/language_pack.rs` 纳入薄出口；根 Cargo 移除 tree-sitter/lsp-types/anyhow/futures。
- 验证：全量门禁全绿；**根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = 983 passed**（5 ignored，0 failed）；新增核心语言包回滚/装配 1 项与平台语言包核心边界门禁 1 项；既有 PSI/PSI-2/PSI-3/PSI-4/语法/provider/索引/重命名/诊断测试随迁移保留。
- 下片入口：F-10 产品占位（Database/Python/Rust）与最终根收口；阶段 B 总账 `IDEA-THM-04` → `IDEA-SHELL-01`。

#### 2026-12-20 UI 地基 F-10.1：产品占位/面板投影/设置入口菜单外置（进行中，`a3d1f24`）

- 产品占位外置：`keyide_product_idea::placeholders` 提供 `database`/`python-console`/`rust` 描述符（产品文案/图标资产）与占位面板工厂，组合根在插件装载后以 `idea.placeholders` 注册；`PlatformPlugin` 移除这三项并删除重复图标资产；`plugins::register_panel_factories` 按 IDEA 产品注册占位工厂；`full_registry` 夹具同步。
- 投影服务迁移：`keyide_ui::panels::{console_service,targets_service,editor_services,debug_service}` 承接通用面板数据投影；`keyide_product_idea::tree_panel` 承接项目树图标键/颜色/文件图标；`keyide_product_idea::settings_entry_menu` 承接设置入口菜单产品数据/路由；根 `console_services.rs`/`targets_service.rs`/`editor_panel_services.rs`/`debug_panel_service.rs`/`tree_panel_service.rs` 与 `settings_entry_menu/view.rs` 删除，`workspace_session.rs` 仅薄装配，`dock/tree.rs` 与 `host.rs` 直连产品包。
- 验证：全量门禁全绿；**根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 150 = 984 passed**（5 ignored，0 failed）；新增产品占位单测 1 项；面板归属/竖条顺序/树面板图标/设置入口菜单/最小产品等既有测试保持。
- 未完成：根 `src/` 最终白名单收口（剩余产品/组合适配及薄 re-export/集成测试入口）、最终边界断言升级；阶段 B 待 F-10 收口后启动。

#### 2026-12-20 UI 地基 F-10.2：根包最终收口与最终白名单门禁（完成，`6f7af1e`）

- 根 `src/` 顶层精确收口为 `main.rs`/`app.rs`/`product.rs`/`plugins/` 生产组合根 + 仅 `#[cfg(test)]` 引用的 `tests/` 测试目录；边界门禁升级为最终白名单精确断言、旧薄出口路径禁回流、`main.rs` 生产/测试模块声明扫描（含注入自测）与根生产源码禁止 UI/运行时实现/`std::fs`。
- 产品适配迁 `keyide-product-idea`：`appearance`/`i18n`/`language`/`runtime_options`/`settings_schema`/`workspace_policy`、`local_history::open`、`tree_panel::file_color_for_path`、`theme::health_check`；通用宿主实现与启动装配迁 `keyide-ui`：`host::{ProductHooks,root}`、`runtime::workspace` 运行时包装/面板服务钩子、`setup::{declare_core_extensions,finish_install}`、`design::FileIconColorProvider`、`editor::session` 语言 provider 钩子；核心语言包新增 `install_ui_provider_hooks`。
- `app.rs` 只做 bootstrap/launch/测试入口/诊断/窗口选项；`product.rs` 只做产品选择/描述符与钩子安装；`plugins/` 只做插件组合表/面板工厂注册/re-export；原根测试入口全部归位 `src/tests/` 并通过 `#[cfg(test)]` 模块声明。
- 验证：全量门禁全绿；**根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 152 = 986 passed**（5 ignored，0 failed）；阶段 A 收口完成，下一入口阶段 B 总账 `IDEA-THM-04` → `IDEA-SHELL-01`。

### 10.2 gpui 例外登记表（模板）

> 每个 `keyide-ui::gpui_ext` 兜底/直接 gpui 使用都必须有一行；未登记不允许合入。默认值：无例外（优先 gpui-kit/上游）。

| 编号 | 切片/位置（文件/函数） | 缺失能力或效果差异 | 为何 gpui-kit 无法实现（已核对版本/源码） | 上游 gpui-kit 方案/结论 | 使用的最小 gpui API 面 | 影响范围/封装出口 | 测试与验证 | 上游化/移除条件 | 状态 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| （示例，待填） | `keyide-ui/src/gpui_ext/...` | 例如：overlay/glass pane 的命中测试/绘制效果与目标不一致 | gpui-kit 当前无对应公开 API/配置 | 已评估：可向 gpui-kit 补 xxx / 上游排期不允许 | 仅 `gpui::...` 最小集合 | 仅 `Workbench`/`Dialog` 内部；对外暴露 `WorkbenchHandle`/`DialogResult` | headless/截图/交互测试 | gpui-kit 提供 xxx 后删除本适配 | 未开始/已登记/已上游化 |
