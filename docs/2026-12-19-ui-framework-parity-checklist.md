# keyide UI 框架施工 parity checklist（UIF-0 基线）

日期：2026-12-19
状态：UIF-0 落盘（施工中维护；后续切片完成一项就更新一行状态）
计划：`docs/2026-12-19-ui-framework-intellij-plan.md`
基线记录：`docs/2026-12-19-ui-framework-uif0-baseline.md`

本文件把计划 §3「照搬对照表」转成可勾选的施工清单，并固化 UIF-0 要求的命名/API/impl 规则与 UI 现状→目标归属表。**IntelliJ 机制/职责/生命周期 1:1 对齐，不因 keyide 当前规模简化**；状态变化必须由对应切片的代码 + 测试证明，不能只改本表。

## 0. 状态图例

| 状态 | 含义 |
| --- | --- |
| `未开始` | 目标接口/实现/EP/测试尚未落地；旧实现可暂时保留 |
| `迁移中` | 已有部分通用实现/适配或平台基础设施可复用，尚未达到 1:1 目标 |
| `兼容层` | 旧平台契约/旧入口保留并计划映射到新框架，尚未替换 |
| `完成` | 目标类型/职责/生命周期/EP/测试齐备，并由真实消费者验证 |

当前（UIF-0）只有边界测试、模块骨架文档与基线记录为 `完成`；其余均为 `未开始` / `迁移中` / `兼容层`。

## 1. 命名 / API / impl 规则（UIF-0 定稿）

1. **照搬名称**：IntelliJ 类型/接口/扩展点名称保留（Rust 命名习惯调整大小写：类型 `UpperCamelCase`、方法 `snake_case`、常量 `SCREAMING_SNAKE_CASE`）。通用层的 `JB*` 品牌前缀改为 `Ui*`：`JBColor` → `UiColor`、`JBUI` → `UiMetrics`、`JBPopupFactory` 在通用层保留对应名 `PopupFactory` 或对照表登记为 `JBPopupFactory`（表内保留 IntelliJ 原名，代码注释标注出处）。产品专属品牌只允许出现在 `keyide-product-*`。
2. **平台/实现分层**：
   - `keyide-platform::ui`（无 `gpui`/`gpui_kit` 类型）：只放中性类型、描述符、扩展点、数据 DTO、服务契约与不返回视图的 trait；
   - `keyide-ui`：gpui-kit 面向的 trait/实现/组件/视图宿主；返回视图/组件的 trait 与实现只能放这里；
   - `keyide-product-*`：品牌、主题值、图标包、默认布局 profile、动作/设置目录数据、专属页面/面板/工厂；
   - 根 `src/` 最终只留启动/组合根（`main.rs`、app bootstrap、产品选择）。
3. **工具链（计划 §0.3）**：
   - 默认只用 `gpui_kit` 公开 API；只有 gpui-kit 无法实现目标功能/效果/性能/可访问性且上游不可行/排期不允许时才允许用 `gpui`；
   - 直接 `gpui` 只允许 `crates/keyide-ui/src/gpui_ext/`（或评审登记的极少数适配文件），且必须先在计划 §10.2 例外登记表登记，并同步 `crates/keyide-ui/src/boundary_tests.rs` 的 `REGISTERED_GPUI_EXT_FILES`；
   - `keyide-platform`、`keyide-product-*`、根包 `src/`、插件/运行时宿主不得直接依赖/导入 `gpui`；
   - 缺通用能力先评估补 gpui-kit（本机 path 依赖，不 fork、不绕库）。
4. **线程/生命周期**：UI 线程 = gpui-kit 主线程；后台 = `Runtime`/`TaskService`；不引入 Swing/EDT/`ReadWriteLock`/旧新 UI 双路径；并发读走不可变快照 + 版本/代际，UI 提交经平台服务串行化；UI 订阅/任务/组件挂 `Disposer`/插件 scope。
5. **扩展点/插件**：EP id 使用 `keyide.<camelCase>`（如 `keyide.toolWindow`、`keyide.applicationConfigurable`）；静态插件（编译期 Rust，经 `PluginContext`/typed builder/`ContributionBatch`）与运行时插件（manifest v2/v3 JSON，经 `ContributionPipeline` sink）填同一套中性 DTO。运行时插件只能贡献中性 DTO/Schema 页/RPC 内容，不能直接实现 gpui-kit 工厂 trait；可信编译期插件/产品包可以。
6. **兼容**：既有平台契约（`commands.rs`、`tool_windows.rs`、`settings_pages.rs`、`dialogs.rs`、`status_bar.rs`、`notifications.rs`、`appearance.rs`、`keymap.rs`、`window_sessions.rs`）字段不破坏；新增字段用默认值/新类型/`#[deprecated]` 迁移，旧入口映射到新框架，不保留双份逻辑。既有动作 id/设置 key/主题 key 保持兼容。
7. **边界**：`keyide-ui` 生产源码不得出现产品/生态名称（IDEA/JetBrains/IntelliJ/CMake/GDB/Git/Rust/Cargo/C++/Java/Kotlin/Python/clangd/rust-analyzer/Xcode/Eclipse/VSCode 等）、根包/产品 crate 引用、`include_bytes!`/`include_str!`、`std::fs`/`std::process`；持久化走平台 `SettingsStore`/`WindowSessionService`，资产由主题/图标包/产品包提供。
8. **模块依赖方向**：`keyide-product-* → keyide-ui → keyide-platform`；`keyide-ui` 不依赖根包/产品包；产品包不被框架反向依赖；`keyide-platform` 正式依赖不含 `gpui-kit`/`gpui`；`keyide-product-*` 正式依赖只允许 `keyide-ui` + `keyide-platform`，不得直接依赖 `gpui-kit`/`gpui` 或 `use gpui_kit::`（产品包所需视图/窗口/实体/工厂接口由 `keyide-ui` 暴露）；`keyide-ui` 正式依赖仅 `keyide-platform` + `gpui-kit`（新增通用库需先评审并登记）。

## 2. UI 现状 → 目标归属表

> 现状基于提交 `0e9faf6`。归属为最终目标；切片施工按依赖逐步迁入，每片先搬后改并删除旧实现，不留双份逻辑。

| 当前源码/资产 | 现状职责 | 目标归属 | 目标模块 | 切片 |
| --- | --- | --- | --- | --- |
| `src/workspace.rs`（1138 行） | 根视图、30+ 动作处理器、布局保存、弹层/对话框宿主 | `keyide-ui::workbench` + `keyide-product-idea` 组合 | `ProjectFrameHelper`/`IdeRootPane`/`ContentLayout`/`WorkbenchConfig`；产品工厂在 `keyide-product-idea` | UIF-3 / UIF-7 |
| `src/workspace_session.rs`、`workspace_runtime.rs` | 每窗口会话实体/运行时映射/兼容镜像 | `keyide-ui::workbench` + 平台 `window_sessions` | `WindowManager`/`WindowSession`/窗口作用域服务 | UIF-3 |
| `src/workspace_policy.rs` | 产品扫描忽略目录策略 | `keyide-product-idea`（产品约定） | 产品约定模块（非 UI 框架） | UIF-7 |
| `src/workspace_actions.rs`、`workspace_policy.rs` | 工作区动作/策略 | `keyide-product-idea` 动作贡献 + `keyide-ui::actions` | 动作 DTO/处理器迁为贡献 | UIF-1 / UIF-7 |
| `src/dock/*`（约 7000+ 行） | 停靠区、工具窗布局/拖拽/持久化/皮肤、编辑器面板、各面板（Run/Debug/Terminal/Problems/Commit/Diff/Notifications/Targets/Structure/Build…） | `keyide-ui::tool_windows` / `editor` / 通用面板；产品专属面板留 `keyide-product-idea` | `ToolWindowManager`/`ToolWindow`/`ContentManager`/`Stripe`/`Pane`/`Header`/`ButtonManager`/`DnD`/`LayoutProfile`/`Persistence`；`EditorWindow`/`EditorTabbedContainer`；通用面板（Run/Debug/Terminal/Problems/Structure/Notifications/Project Tree/Search）；IDEA 专属面板（Targets/Commit/Diff/LocalHistory/Database/Python/Rust 占位等） | UIF-3 / UIF-4 / UIF-6 / UIF-7 |
| `src/chrome/*` | 标题栏、窗口按钮、边缘竖条、状态栏 | `keyide-ui::workbench` / `tool_windows` / `status_bar` | 标题栏/窗口控制、`Stripe`/`StripeButton`、`StatusBar`/`StatusBarWidgetsManager`；产品布局值/图标在产品包 | UIF-3 / UIF-6 |
| `src/action/*`（约 5000 行） | 动作注册/状态/载体/IDEA 菜单抄表/键位/命令面板 | `keyide-platform::ui::action` + `keyide-ui::actions` + `keyide-product-idea` | `AnAction`/`ActionGroup`/`Presentation`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionPromoter`/更新会话/载体；IDEA 菜单目录与占位动作处理器为产品贡献；旧 `src/action` 保留兼容适配后删除 | UIF-1 / UIF-7 |
| `src/settings/*`（约 6000 行） | 设置窗口、静态 213 节点目录、写死内置页、表单/草稿/Apply | `keyide-platform::ui::settings` + `keyide-ui::settings` + `keyide-product-idea` | `SettingsDialog`/`SettingsNonModalDialog`/`SettingsDialogFactory`/`ConfigurableEditor`/`ConfigurableController`/`SettingsTreeView`/`SettingsSearch`/`OptionsEditorContext`/`OptionsEditorColleague`/`ConfigurableWrapper`/`ShowSettingsUtil`/`SettingsEditor`；IDEA 目录数据/专属页/Keymap 等产品实现 | UIF-5 / UIF-7 |
| `src/settings_entry_menu/*` | 设置入口菜单 | `keyide-ui::settings` / `actions` | `ShowSettingsUtil` 入口 + 动作贡献 | UIF-1 / UIF-5 |
| `src/settings_pages.rs`、`settings_schema.rs`、`settings_actions.rs` | 产品设置页装配/ schema / 动作 | `keyide-platform` 设置契约 + `keyide-product-idea` 产品数据 | `ConfigurableEP` 投影 + 产品页贡献 | UIF-5 / UIF-7 |
| `src/theme/*`（约 3900 行） | IDEA 主题 JSON、令牌解析、图标表、渐变 | `keyide-ui::design` + `keyide-product-idea` | `UITheme`/`LafManager`/`UiColor`/`UiMetrics`/`CurrentTheme`/`IconLoader`/`IconPathPatcher`/`AllIcons`；主题值/图标包/资产在产品包 | UIF-2 / UIF-7 |
| `src/editor_session.rs`（3102 行） | 多标签编辑会话、文档/语法/PSI/LSP/诊断混合 | `keyide-ui::editor` + 平台 `document`/`psi`/`language` 服务 | `FileEditorManager`/`FileEditor`/`TextEditor`/`Editor`/`EditorFactory`/`EditorsSplitters`/`EditorWindow`/`EditorTabbedContainer`/通知/配色；`EditorSession` 退为 host/适配器 | UIF-4 |
| `src/editor_actions.rs`、`src/dock/editor.rs`、`src/dock/editor_popups.rs` | 编辑区视图/标签/右键/动作 | `keyide-ui::editor` + `keyide-ui::actions` | `EditorTabbedContainer`/`EditorTabs`/`EditorActionHandler`/上下文动作 | UIF-1 / UIF-4 |
| `src/dialogs.rs`、`src/local_history.rs`、`src/notifications.rs` | 产品确认框入口、Local History 对话框、通知入队/toast | 平台 `dialogs`/`notifications` + `keyide-ui::{dialogs, notifications, popups}` + 产品专属对话框 | `DialogWrapper`/`DialogPanel`/`Messages`/`Balloon`/通知中心；Local History 对话框作为产品专属页面/窗口走同一 Dialog 模型 | UIF-2 / UIF-6 / UIF-7 |
| `src/plugin/mod.rs`、`src/plugins/*` | 产品插件表/工具窗投影/静态插件贡献 | 平台 `plugin`/`contract`/`contribution` + 独立插件 crate（`keyide-plugin-{git,cmake,terminal,vcs-github}`）+ `keyide-product-idea` 插件清单 | UI EP 贡献 DTO/sink；静态插件经 `PluginContext`/流水线；Git/CMake/Terminal/GitHub 插件只依赖 `keyide-ui`/`keyide-platform`，产品包只决定加载哪些插件 | UIF-1..UIF-6 / UIF-7 |
| `src/product.rs`、`src/product_conventions.rs` | 产品描述符/品牌/插件表/产品约定 | `keyide-product-idea`（+ 未来 `keyide-product-minimal`） | 产品包配置/品牌/产品约定；根包只做产品选择/组合根 | UIF-7 |
| `src/app.rs`、`src/app/tests.rs`、`src/main.rs`、`src/kernel.rs` | 启动、全局装配、窗口选项、产品 Global | 根包组合根 + `keyide-ui::workbench` + 平台 `application` | `main.rs` + bootstrap + 产品选择；窗口/Workbench 框架在 `keyide-ui` | UIF-3 / UIF-7 |
| `src/chrome/*` 外的 `src/vcs*`、`src/diff.rs`、`src/run*`、`src/debug*`、`src/build*`、`src/terminal_runtime/*`、`src/test_runtime/*`、`src/language/*`、`src/index_runtime.rs`、`src/file_tree.rs`、`src/search_everywhere.rs` 等 | 领域运行时/面板/语言能力（非 UI 框架本体） | 服务留平台或产品核心；UI 面板按通用/产品归属 | 通用面板迁 `keyide-ui`（UIF-6）；产品专属留 `keyide-product-idea`（UIF-7）；非 UI 服务不在本 UI 计划内重写 | UIF-6 / UIF-7 |
| `src/assets/*`、主题 JSON/图标 | 产品资产/主题/图标 | `keyide-product-idea` | 主题值/图标包/资产（按现有许可边界） | UIF-2 / UIF-7 |
| `crates/keyide-ui/src/runtime.rs` | gpui-kit 执行器 → 平台 `Runtime` 适配 | `keyide-ui`（保留扩展） | `runtime` + `TaskServiceGpuiExt` | 既有 / 各片复用 |
| `crates/keyide-ui/src/dialogs.rs` | 平台 `DialogService` → AlertDialog 宿主 | `keyide-ui::dialogs`（扩展） | 升级为 `DialogWrapper`/`DialogWrapperPeer`/`DialogPanel` 宿主 | UIF-2 |
| `crates/keyide-ui/src/notifications.rs` | 平台通知事件流缓存 | `keyide-ui::notifications`（扩展） | `NotificationRuntime` + balloon/通知中心渲染 | UIF-6 |
| `crates/keyide-ui/src/gpui_ext/` | 直接 `gpui` 隔离适配层（UIF-0 建骨架，当前无例外） | `keyide-ui::gpui_ext` | 每个例外须登记 §10.2 并在边界测试白名单中 | 按需 |
| `crates/keyide-platform/src/ui/` | UI 公共 API 骨架（UIF-0 文档模块） | `keyide-platform::ui` | `data`/`action`/`toolwindow`/`settings`/`editor`/`dialog`/`status_bar`/`notification`/`welcome`/`theme` | UIF-1..UIF-6 |
| `crates/keyide-platform/src/{commands,tool_windows,settings_pages,dialogs,status_bar,notifications,appearance,keymap,window_sessions}.rs` | 既有 UI 相关平台契约 | `keyide-platform`（保留兼容并扩展） | 旧类型保留/re-export/映射到 `ui::*` 新描述符 | UIF-1..UIF-6 |

## 3. 照搬 parity checklist

> 目标归属列中，`platform::ui::x` 指 `crates/keyide-platform/src/ui/`（无 gpui-kit/gpui 类型），`ui::x` 指 `crates/keyide-ui/src/x`。状态在 UIF-0 统一初始化；后续切片完成时更新状态、验证与偏差备注。

### 3.1 DataContext / UiDataProvider / 动作系统

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-ACT-01 | `DataKey<T>` | 类型安全 key，静态注册/按名查找 | `platform::ui::data::DataKey<T>`；兼容旧字符串 key 常量 | 完成（UIF-1；旧 `CommandContext` 字符串 data 兼容保留） | UIF-1 | `keyide-platform::ui::data` 单测 + `keyide-ui::data` 上下文测试 |
| UI-ACT-02 | `DataContext` / `DataProvider` | 上下文链取数据；动作/组件只读 | `platform::ui::data::{DataContext, DataProvider}`；`ui::data::{SimpleDataContext, CustomizedDataContext}` | 完成（UIF-1；焦点链 provider 由产品/组件逐步实现） | UIF-1 | 链式查找/缺失/优先级/显式空值阻断 |
| UI-ACT-03 | `UiDataProvider` / `DataSink` / `DataSnapshot` / `UiDataRule` | 组件链提供 UI 快照；规则 EP 补充；后台规则；不覆盖已有数据 | `platform::ui::data` trait/EP `keyide.uiDataRule`；`ui::data` 组装焦点链快照/应用规则 | 完成（UIF-1） | UIF-1 | 规则只补缺失/非递归/EP 撤回/懒值求值 |
| UI-ACT-04 | `ActionUpdateThread` / `UpdateSession` | BGT 优先，EDT 仅 UI；后台更新有读访问保证 | `ActionUpdateThread::{Background, Ui}` + 更新会话；后台 `Runtime` 持不可变 `UiContext` 快照，结果按代际回 UI | 完成（UIF-1；`SendDataContext` 后台快照 + `ActionUpdateSession` 代际/取消；旧命令适配器走 Ui） | UIF-1 | 后台更新回主线程/旧代际丢弃/取消测试 |
| UI-ACT-05 | `AnAction` / `AnActionEvent` / `Presentation` | 模板 Presentation + 每 place 副本；`update`/`actionPerformed`/`getActionUpdateThread`/`isDumbAware`/图标/文本/描述/enabled/visible/checked/toggle/popup | `platform::ui::action::{AnAction, ActionGroup, AnActionEvent, Presentation, ActionUpdateThread, ActionPlaces, ActionPromoter, ActionUpdateThreadAware, AnActionWrapper}`；`ui::actions` 实现计算/缓存/更新会话 | 完成（UIF-1；根产品 `present`/`tree` 经 `ActionManagerImpl` 计算） | UIF-1 | Presentation 副本/动态 update/`EntryAction` 宿主桥/多载体一致性 |
| UI-ACT-06 | `ActionGroup` / `DefaultActionGroup` / `ActionRef` / `add-to-group` | 动作树/菜单组/占位/引用/相对排序/可搜索 | 平台动作/组贡献 DTO + `ui::actions::{MenuModel, ToolbarModel}`；产品/插件声明组树 | 完成（UIF-1） | UIF-1 | 内联/弹出组、空槽、分隔线整理、Before/After/First/Last 锚点 |
| UI-ACT-07 | `ActionManager` / `ActionToolbar` / `ActionPopupMenu` | 注册/替换/按 id 查找；由 group+place 创建工具栏/弹出菜单；`ActionPlaces` 区分载体 | `platform::ui::action::{ActionManager, ActionToolbar, ActionPopupMenu}` trait；`ui::actions::{ActionManagerImpl, ActionToolbarImpl, ActionPopupMenuImpl}` | 完成（UIF-1） | UIF-1 | 多载体共用/替换/清理/工具栏与弹出菜单共享组模型 |
| UI-ACT-08 | `ActionPromoter` / `ActionPlaces` / `ActionUpdateThreadAware` | 动作提升/排序/位置/更新线程 | 平台 trait + EP；`ui::actions` 实现 | 完成（UIF-1） | UIF-1 | 提升器排序/EP 并入/位置常量往返 |
| UI-ACT-09 | `AnAction` 图标/文本 i18n/快捷键 | `Presentation` 动态 supplier、`ShortcutSet`、keymap 绑定 | 平台 `IconSource`/i18n key；`KeymapService`/`KEYMAP_EP` 绑 action id；`ui::actions` 渲染 | 迁移中（UIF-1 已入 `ShortcutSet`/icon/text 模型；根 keymap/i18n 桥接保留，完整 i18n 统一随 UIF-2） | UIF-1 | action id 与键位解耦/快捷键显示/既有 keymap 测试 |
| UI-ACT-10 | `plugin.xml` `<actions>/<action>/<group>/<add-to-group>` | 动作/组声明式注册、排序、挂载点 | 平台 `ActionContribution`/`ActionGroupContribution` DTO + `ContributionPipeline` sink；静态插件 builder 与运行时 manifest 同 DTO | 完成（UIF-1；Action sink + `keyide.action`/`keyide.actionGroup`/`keyide.actionPromoter` EP；产品目录已注册 DTO） | UIF-1 | 流水线应用/重复拒绝/按 owner 撤回/产品 EP 注册测试 |

### 3.2 Workbench / Window / ToolWindow

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-TW-01 | `WindowManager` / `WindowManagerImpl` / `IdeFrame` / `IdeFrameEx` | 按工程/窗口管理 frame；窗口标题/状态/图标；多窗口 | 平台 `ui` 窗口/会话 DTO；`ui::workbench::{WindowManager, IdeFrame, WindowSession}` | 完成（UIF-3 基础：WindowManagerImpl/IdeFrameImpl/多窗口 frame 激活/关闭/会话几何保持兼容） | UIF-3 | 多窗口/工程隔离/会话恢复 |
| UI-TW-02 | `ProjectFrameHelper` / `IdeFrameImpl` / `IdeRootPane` / `ContentLayout` / `IdeGlassPane` | Frame 组合根：标题栏/项目标签/工具栏/工具窗区/编辑区/状态栏/glass pane；实现 `UiDataProvider` | `ui::workbench::{ProjectFrameHelper, IdeRootPane, ContentLayout, IdeGlassPane, Workbench, WorkbenchConfig}` | 完成（UIF-3 基础：ProjectFrameHelper/IdeRootPane/ContentLayout/IdeGlassPane 槽位/模态栈；IDEA 渲染组合仍根 Workspace 适配器） | UIF-3 | 布局/焦点/glass pane/启动 gate |
| UI-TW-03 | `ToolWindowEP`（EP `com.intellij.toolWindow`） | `id`/`anchor`/`icon`/`factoryClass`/`secondary`/`canCloseContents`/`doNotActivateOnStart`/`conditionClass` | `platform::ui::toolwindow::ToolWindowEP` + EP `keyide.toolWindow`（扩展旧 `TOOL_WINDOW_EP`；保留旧 `ToolWindowDescriptor` 兼容） | 完成（UIF-3：ToolWindowEP + `keyide.toolWindow.framework` EP，旧 `keyide.toolWindow`/ToolWindowDescriptor 兼容并存） | UIF-3 | EP 属性/懒加载/旧描述符兼容 |
| UI-TW-04 | `ToolWindowFactory` | 懒初始化 `createToolWindowContent(project, toolWindow)`；`isApplicableAsync`/`shouldBeAvailable`/`anchor`/`icon` | `ui::tool_windows::ToolWindowFactory`（gpui-kit 面向，可信编译期插件/产品包实现；必要时 gpui_ext 兜底）；可用性/条件描述符在中性层 | 完成（UIF-3：ToolWindowFactory 懒创建/可用性；产品工厂表按 key 注册） | UIF-3 | 懒创建/可用性/产品工厂 |
| UI-TW-05 | `ToolWindowManager`（Project 服务） | 注册/查询/激活/显示/隐藏/最大化/浮窗/类型/锚点/split/auto-hide/balloon/监听器 | `platform::ui::toolwindow` 服务契约；`ui::tool_windows::ToolWindowManager` 按窗口/工程实现（替代 `WorkspaceHandle.tool_layout`/Global） | 完成（UIF-3 基础：注册/查询/显示/隐藏/激活/toggle/锚点/split/maximized/事件/snapshot/apply/owner 清理；根窗口停靠仍适配器） | UIF-3 | 服务契约/按窗口隔离/事件 |
| UI-TW-06 | `ToolWindow` | `id`/`isActive`/`activate`/`isVisible`/`show`/`hide`/`anchor`/`split`/`autoHide`/`type`/`icon`/`title`/`isAvailable`/`setAvailable`/`getContentManager`/`getDecorator` | `ui::tool_windows::ToolWindow`；内部持状态/内容管理器/事件 | 完成（UIF-3：ToolWindow 模型/状态/内容管理/owner） | UIF-3 | 生命周期/可用性/激活 |
| UI-TW-07 | `ContentManager` / `Content` / `ContentFactory` | 工具窗内多标签页；显示名/图标/组件/焦点/释放/关闭；选择/历史 | `ui::tool_windows::{ContentManager, Content, ContentFactory}`；gpui-kit 视图句柄/实体 | 完成（UIF-3：ToolWindowContent/多内容 tabs/选择/添加/关闭/释放；ContentFactory 由 ToolWindowFactory 提供） | UIF-3 | 多内容/选择/历史/释放 |
| UI-TW-08 | `ToolWindowPane` / `Stripe` / `StripeButton` / `ToolWindowStripeManagerImpl` / `ToolWindowPaneNewButtonManager` / `ToolWindowHeader` / `ToolWindowDragHelper` / `ToolWindowDropArea` / `ContentLayout` | 工具窗 UI：竖条按钮/更多按钮/主副组/头部/标签/拖拽/停靠/按钮管理 | `ui::tool_windows` 对应组件/管理器；gpui-kit 提供底层 dock/拖拽，keyide-ui 实现 IntelliJ 语义 | 迁移中（UIF-3 已落 Pane/Stripe/StripeButton/StripeManager/NewButtonManager/Header/DragHelper/DropArea 语义模型；像素渲染与拖拽仍由根 `src/chrome`/`dock/dnd` 适配器承载） | UIF-3 | 竖条分组/拖拽/头部/像素不回退 |
| UI-TW-09 | `ToolWindowLayoutProfileProvider`（EP `com.intellij.toolWindowLayoutProfileProvider`） | 按 `profileId`/newUI 提供 `DesktopLayout`；`applyMode`（`SEED_ONLY`/`FORCE_ONCE`）+ `migrationVersion` | `platform::ui::toolwindow::{LayoutProfileDescriptor, LayoutApplyMode}` + EP `keyide.toolWindowLayoutProfileProvider`；`ui::tool_windows::ToolWindowLayoutProfileService`；IDEA profile 数据在产品包 | 完成（UIF-3：LayoutProfileDescriptor + `keyide.toolWindowLayoutProfileProvider` EP + profile 选择/SeedOnly/ForceOnce/migrationVersion/newUI） | UIF-3 | apply mode/migration/profile 隔离 |
| UI-TW-10 | `ToolWindowDefaultLayoutManager` / `ProjectFrameToolWindowLayout` / `ToolWindowStateProjectService` / `WindowState` | 默认布局/每工程布局持久化/恢复/迁移 | `ui::tool_windows::{layout, persistence}`；持久化经平台 `SettingsStore`/`WindowSessionService`（不直接 `std::fs`） | 完成（UIF-3 框架侧：ToolWindowDefaultLayoutManager/ProjectFrameToolWindowLayout/LayoutStorage 抽象；根 `dock/persistence` 保持 SettingsStore 兼容适配） | UIF-3 | 持久化 schema/版本/坏数据降级 |
| UI-TW-11 | `ToolWindowManagerListener` / 事件 | 工具窗注册/显示/隐藏/选择/布局变化 | 平台 `Topic`/`MessageBus` 或 keyide-ui 事件流；owner 释放 | 完成（UIF-3：ToolWindowEvent/订阅退订/owner 清理） | UIF-3 | 事件顺序/owner 清理 |

### 3.3 Editor 区

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-ED-01 | `FileEditorManager` / `FileEditorManagerEx`（Project 服务） | 打开/关闭文件；`FileEditorComposite`；异步 `requestOpenFile`；导航历史；分屏/窗口；`FileEditorManagerListener` | `platform::ui::editor` 服务契约/DTO；`ui::editor::FileEditorManager` 按窗口/工程实现；替代 `editor_session.rs` 通用标签/打开逻辑 | 完成（UIF-4 基础：FileEditorManagerImpl open/close/activate/split/state restore/导航历史/取消与代际/listener；产品 EditorSession 暴露 EditorAreaState/tabbed_container 供 dock/editor 消费；LSP/PSI/断点业务仍在产品 EditorSession） | UIF-4 | 打开/关闭/多窗口/导航历史 |
| UI-ED-02 | `FileEditor` / `TextEditor` | `getComponent`/`getName`/`getState`/`setState`/`isModified`/`isValid`/`selectNotify`/`deselectNotify`/`getActions`/`dispose` | `ui::editor::{FileEditor, TextEditor}` trait（gpui-kit 视图/实体） | 完成（UIF-4：FileEditor/TextEditor trait + SimpleTextEditor；底层 gpui-kit EditorState 仍产品适配） | UIF-4 | 生命周期/状态/动作 |
| UI-ED-03 | `FileEditorProvider`（EP `com.intellij.fileEditorProvider`） | 按文件选择/创建 `FileEditor`；`accept`/`createEditor`/`getPolicy`/`disposeEditor` | `platform::ui::editor::FileEditorProviderDescriptor` + EP `keyide.fileEditorProvider`；`ui::editor` 工厂注册/选择/释放；产品专属编辑器由产品包贡献 | 完成（UIF-4：FileEditorProviderDescriptor + `keyide.fileEditorProvider` EP；manager provider 注册/按 pattern+priority 选择/显式 provider；产品 text/diff descriptor 已注册 EP） | UIF-4 | 多 provider 选择/policy/释放 |
| UI-ED-04 | `EditorNotificationProvider`（EP `com.intellij.editorNotificationProvider`） | 文件顶部通知/Banner；条件/动作/收集 | 平台描述符 + EP `keyide.editorNotificationProvider`；`ui::editor::EditorNotification` 渲染 | 完成（UIF-4：EditorNotificationProviderDescriptor + `keyide.editorNotificationProvider` EP；manager 通知收集/排序；Banner 渲染随通用面板） | UIF-4 | 条件/动作/收集/撤回 |
| UI-ED-05 | `EditorWindow` / `EditorsSplitters` / `EditorTabbedContainer` / `EditorTabs` | 分屏/标签组/标签条/拖拽/激活/历史/空态 | `ui::editor::{EditorWindow, EditorsSplitters, EditorTabbedContainer, EditorTabs}` | 完成（UIF-4：EditorTabbedContainer/EditorTabs/EditorWindow/EditorsSplitters 选择/关闭/pin/preview/重排/溢出/落点/分屏/状态往返；根 dock/editor 已用 tabbed_container 驱动标签模型） | UIF-4 | 分屏/标签/历史/空态 |
| UI-ED-06 | `Editor` / `EditorEx` / `EditorFactory` | 数据源（Document/Project/VirtualFile/EditorKind）；状态；外观（ColorsScheme/Scrolling/SoftWrap/Folding/Highlighter/Markup/Indents/Inlay）；可视部分；鼠标/坐标/事件 | `ui::editor::{Editor, EditorEx, EditorFactory}` 作为 gpui-kit 编辑器的适配/宿主；底层文本渲染继续用 gpui-kit，不重写文本引擎 | 完成（UIF-4 基础：Editor/EditorEx/EditorFactory 语义模型 + DefaultEditorFactory；底层文本渲染仍 gpui-kit/产品 EditorState） | UIF-4 | 模型/组件/事件桥接 |
| UI-ED-07 | `CaretModel` / `SelectionModel` / `FoldingModel` / `MarkupModel` / `InlayModel` / `SoftWrapModel` / `ScrollingModel` / `IndentsModel` | 光标/选区/折叠/标记/Inlay/软换行/滚动/缩进模型 | `ui::editor` 对应 trait/实现（桥接 gpui-kit 选区/装饰/折叠/inlay/gutter；缺能力补 gpui-kit 或薄适配） | 完成（UIF-4：Caret/Selection/Folding/Markup/Inlay/SoftWrap/Scrolling/Indents 模型与测试） | UIF-4 | 各模型行为/桥接 |
| UI-ED-08 | `EditorColorsScheme` / `EditorColorsManager` / `EditorHighlighter` / `TextAttributesKey` | 编辑器配色方案独立于 UI 主题；高亮层；文本属性 key | `platform::ui::editor` 元数据/DTO；`ui::editor::colors`；语法配色由语言/产品提供 | 完成（UIF-4：EditorColorsScheme/Manager/TextAttributesKey 由 design 提供并在 editor 重导出；EditorHighlighter/SimpleHighlighter/descriptor 校验；编辑器渲染配色仍根 theme） | UIF-4 | 方案独立/切换/高亮 |
| UI-ED-09 | `EditorEventMulticaster` / `EditorFactoryListener` / `EditorActionHandler` / `TypedAction` | 编辑器事件广播；动作处理器；键入动作 | `ui::editor::{events, actions}`；与 UIF-1 动作/上下文打通 | 完成（UIF-4：EditorEventMulticaster/EditorFactoryListener/EditorActionHandler/TypedAction 契约与测试） | UIF-4 | 事件广播/动作派发 |
| UI-ED-10 | `FileEditorState` / `EditorAreaState` / `OpenFileDescriptor` | 编辑器状态保存/恢复；打开定位 | `platform::ui::editor` DTO；`ui::editor::state`；窗口会话/项目状态持久化 | 完成（UIF-4：EditorAreaState/EditorTabState/FileEditorState/OpenFileDescriptor DTO serde + restore；产品 session 持久化保持旧 SessionTabs 兼容） | UIF-4 | 状态往返/定位/会话恢复 |

### 3.4 Settings 框架

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-SET-01 | `Configurable` / `UnnamedConfigurable` | `createComponent`/`isModified`/`apply`/`reset`/`disposeUIResources`/`getDisplayName`/`getPreferredFocusedComponent`/`validate` | `ui::settings::Configurable` trait（gpui-kit 视图创建/生命周期）；中性元数据 `ConfigurableEP` 在平台 | 完成（UIF-5 基础：Configurable trait 生命周期/校验/apply/reset/dispose；SchemaConfigurable 实现字段值/整数校验；产品页面仍用旧 SettingsView 渲染） | UIF-5 | 生命周期/apply/reset/validate |
| UI-SET-02 | `ConfigurableEP` | `id`/`groupId`/`parentId`/`groupWeight`/`displayName`/`key`/`bundle`/`instance`/`provider`/`nonDefaultProject`/`dynamic`/`childrenEPName`/内嵌 `children`/`treeRenderer`/`searchableInActions` | `platform::ui::settings::ConfigurableEP` + EP `keyide.applicationConfigurable`/`keyide.projectConfigurable`；`ContributionPipeline` sink；运行时插件投影到同描述符（Schema 页） | 完成（UIF-5：ConfigurableEP 全属性 + `keyide.applicationConfigurable`/`keyide.projectConfigurable` EP；旧 `settings_pages::Configurable` 兼容并在目录合并投影） | UIF-5 | 全属性/静态+运行时/旧描述符映射 |
| UI-SET-03 | `ConfigurableProvider` | 延迟创建 `Configurable`（`createConfigurable`） | `ui::settings::ConfigurableProvider` trait；平台 provider 描述符 | 迁移中（ConfigurableEP provider 字段已声明；延迟创建实例的 provider 注册表随后续真实页面迁入） | UIF-5 | 懒创建/释放 |
| UI-SET-04 | `ConfigurableGroup` / `Configurable.Composite` | 设置树分组/复合页/子页 | `platform::ui::settings::ConfigurableGroup` 描述符/EP `keyide.settingsGroup`；`ui::settings` 构建树 | 完成（UIF-5：ConfigurableGroupDescriptor + `keyide.settingsGroup` EP；目录按 parent/group 挂树） | UIF-5 | 分组/父子/排序 |
| UI-SET-05 | `SearchableConfigurable` / `search.optionContributor` | 设置页 id/关键词/可搜索选项贡献 | `platform::ui::settings::SearchableConfigurable` 元数据 + `SearchableOptionContributor` EP `keyide.search.optionContributor`；`ui::settings::search` | 完成（UIF-5：SearchableOptionContribution + `keyide.search.optionContributor` EP；目录搜索合并关键词/选项） | UIF-5 | 关键词/选项贡献/空态 |
| UI-SET-06 | `SettingsDialog` / `SettingsNonModalDialog` / `SettingsDialogFactory` / `SettingsNonModalDialogFactory` / `ShowSettingsUtil` | 模态/非模态设置窗口、单实例复用、open service 可被产品覆盖、统一入口 | `ui::settings::{SettingsDialog, SettingsNonModalDialog, SettingsDialogFactory, SettingsNonModalDialogFactory, ShowSettingsUtil}`；产品包可覆盖 factory | 完成（UIF-5 基础：SettingsDialog/SettingsNonModalDialog/Factory/ShowSettingsUtil 单实例复用/产品 factory 覆盖；旧设置窗口仍由产品槽位承载） | UIF-5 | 单实例/产品 factory 覆盖/入口 |
| UI-SET-07 | `ConfigurableEditor` / `ConfigurableController` / `SettingsTreeView` / `SettingsSearch` / `SettingsFilter` / `ConfigurablesListPanel` / `SettingsFrameMembers` / `SettingsFrameProjects` / `SettingsProjectTabs` | 设置窗口布局/树/搜索/过滤/历史/导航/页脚/项目作用域/校验/Apply | `ui::settings` 对应模块；gpui-kit 实现（必要时 gpui_ext 兜底）；树/搜索/历史/页脚/校验/Apply 事务完整语义 | 迁移中（UIF-5 已落 SettingsCatalog 树/搜索/历史/侧栏/会话；ConfigurableEditor/ConfigurableController/完整渲染树仍随产品 SettingsView 适配器保留） | UIF-5 | 设置会话/历史/项目作用域/Apply 事务 |
| UI-SET-08 | `OptionsEditorContext` / `OptionsEditorColleague` | 当前页/修改集合/错误集合/父子映射；选中/变脏/错误变化通知（异步） | `ui::settings::{SettingsSession/OptionsEditorContext, OptionsEditorColleague}`；修改/错误/选中事件；异步任务可取消 | 完成（UIF-5：OptionsEditorContext/OptionsEditorColleague 当前页/修改集合/错误集合/父子映射/事件 + SettingsSession apply_all 失败保留/取消重置） | UIF-5 | 状态通知/取消/错误集合 |
| UI-SET-09 | `SettingsEditor` / `SettingsEditorProvider` | 某些页替换为自定义编辑器（如 Keymap） | `ui::settings::SettingsEditor` trait + 注册表；平台描述符；产品 Keymap 页实现 | 完成（UIF-5 基础：SettingsEditor trait + SettingsEditorRegistry + `keyide.settingsEditor` EP；产品 Keymap 页接入随后续） | UIF-5 | 自定义编辑器替换/产品实现 |
| UI-SET-10 | `ConfigurableWrapper` | 包装 EP 页面/动态子页 | `ui::settings::ConfigurableWrapper` | 完成（UIF-5：ConfigurableWrapper 委托校验/apply/reset/dispose） | UIF-5 | 动态子页/包装生命周期 |
| UI-SET-11 | 平台内置设置页（Appearance/Keymap/Plugins/Notifications/General/Date/Language…） | 全部通过 `applicationConfigurable`/`projectConfigurable` 注册 | 内置页全部改为 EP/产品数据贡献；IDEA 213 节点目录变产品数据；删除 `NodeKind` 硬编码 | 迁移中（UIF-5：IDEA 目录树已投影到通用 SettingsCatalog；SettingsView 仍保留 run/debug/test/language_servers/keymap/plugin_pages 草稿与 NodeKind 分发，内置页全 EP 化待后续收口） | UIF-5 | 内置页无硬编码/产品目录数据 |

### 3.5 Dialog / Popup / Notification / StatusBar / Welcome

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-DLG-01 | `DialogWrapper` / `DialogWrapperPeer` | 对话框生命周期：center/south panel、`createActions`、`init`、`doValidate`、`doOKAction`/`doCancelAction`、错误文本、preferred focus、帮助、modality、`show`/`showAndGet`、Disposer | `ui::dialogs::{DialogWrapper, DialogWrapperPeer}`（gpui-kit 窗口/模态栈；必要时 gpui_ext 兜底）；平台 `DialogService`/`DialogRequest` 兼容 | 完成（UIF-2 基础：模型/校验/OK/Cancel/错误文本/Disposer 标志 + gpui-kit AlertDialog peer；旧 `DialogRuntime` 已迁 `Messages::present_alert`；完整模态栈随 UIF-3） | UIF-2 | 生命周期/校验/错误文本/取消测试 + 既有 DialogService 集成 |
| UI-DLG-02 | `DialogPanel` | `registerValidators`、`validationsOnInput`/`validationsOnApply`、`apply`/`reset`/`isModified` 回调、集成子面板、`preferredFocusedComponent` | `ui::dialogs::DialogPanel` + `DialogValidation`/`ValidationInfo`/`ComponentValidator`；通用表单/设置页复用 | 完成（UIF-2） | UIF-2 | 校验/应用/重置/子面板/首选焦点测试 |
| UI-DLG-03 | `Messages` / `JBPopupFactory` / `ListPopup` / `PopupChooserBuilder` / `Balloon` / `BalloonBuilder` | 标准消息框、popup 工厂、列表弹层、选择器、气泡通知 | `ui::dialogs::Messages`；`ui::popups::{JBPopupFactory, ListPopup, PopupChooserBuilder, Balloon, BalloonBuilder}`（gpui-kit 实现；必要时 gpui_ext 兜底） | 完成（UIF-2 基础：消息框/列表弹层/选择器/balloon 模型与渲染；`DialogRuntime` 已用 `Messages`） | UIF-2 | 消息框/弹层选择/禁用项/气泡测试 |
| UI-NOT-01 | `NotificationGroup`（EP）/`NotificationGroupManager`/`Notification`/`Notifications`/`NotificationService` | 通知组声明、通知发送/动作/监听、balloon/中心/状态栏入口 | 平台现有 `NotificationGroup`/`NotificationService`/EP 扩展；`ui::notifications` 实现 balloon/通知中心；产品数据（IDEA 通知组）产品包贡献 | 完成（UIF-6 基础：平台 `ui::notifications` `NotificationGroupDescriptor`/`NotificationGroupManager`/`keyide.notificationGroup` EP + `NotificationService` 描述符/显示类型/默认静音；`keyide-ui` `NotificationGroupRegistry`/`NotificationCenter`（分组历史/静音/动作/过滤/balloon 策略）/`BalloonNotification`；产品 `push_request` 按显示类型弹气泡、通知面板消费 `NotificationCenter`、IDEA 产品组经 EP 注册） | UIF-6 | 通知组/动作/中心/静音/历史 |
| UI-SB-01 | `StatusBarWidgetFactory`（EP `com.intellij.statusBarWidgetFactory`）/`StatusBarWidget`/`StatusBar`/`StatusBarManager` | widget 工厂：`id`/`getDisplayName`/`isAvailable`/`createWidget`/`disposeWidget`/`canBeEnabledOn`；状态栏宿主/显隐/持久化 | 平台 `StatusBarWidgetFactory` 描述符 + EP `keyide.statusBarWidgetFactory`；`ui::status_bar::{StatusBar, StatusBarWidgetsManager}`；产品状态项由产品包贡献 | 完成（UIF-6 基础：平台 `ui::status_bar` 描述符 + `keyide.statusBarWidgetFactory` EP；`keyide-ui::status_bar` `StatusBar`/`StatusBarWidgetsManager`/工厂与实例 trait/EP 与旧 widget 适配/编辑器类与工程类型可用性/用户显隐/快照与持久化 trait/生命周期释放；产品状态栏改由通用宿主模型渲染新工厂 EP + 旧 widget） | UIF-6 | 工厂生命周期/显隐持久化/产品 widget |
| UI-WEL-01 | `WelcomeScreenProvider`（EP `com.intellij.welcomeScreen`）/`WelcomeScreen` | 欢迎屏提供者/实现；产品欢迎屏内容；非模态欢迎屏/onboarding | 平台描述符 + EP `keyide.welcomeScreen`；`ui::welcome::{WelcomeScreen, WelcomeScreenProvider}`；IDEA 欢迎屏/onboarding 产品包贡献 | 完成（UIF-6 基础：平台 `ui::welcome` `WelcomeScreenProviderDescriptor`/动作/onboarding DTO + `keyide.welcomeScreen` EP；`keyide-ui::welcome` `WelcomeScreen`/`WelcomeScreenProvider`/`WelcomeScreenManager` provider 优先级选择/非模态/模态覆盖/onboarding 进度与重置；产品 `ProductProfile::welcome_provider()` IDEA/minimal 数据经 EP 注册并被通用管理器消费） | UIF-6 | provider/产品内容/非模态/onboarding |
| UI-PAN-01 | 通用工具窗内容（Run/Debug/Terminal/Problems/Structure/Notifications/Project Tree/Build/Search） | 通用面板描述符/注册表/空态/加载/内容/错误/过滤/选择/工具栏动作/折叠 | `keyide-ui::panels::{GeneralPanelDescriptor, GeneralPanelRegistry, GeneralPanelModel, PanelKind, PanelState, PanelListItem, PanelToolbarAction}`；产品工厂表按描述符挂接，专属面板留产品包/插件 | 完成（UIF-6 基础；UIF-7 阶段 3a 已补 `PanelKind::Build` + `build` 描述符与 `build_factory` 映射；`search` 保持预留；实现物理迁移随 UIF-7 收口） | UIF-6 / UIF-7 | 描述符/注册表/状态过滤选择动作/产品工厂挂接 |

### 3.6 Theme / Icons / Components / UI DSL

| ID | IntelliJ 类型/机制 | 关键语义 | keyide 目标归属 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- | --- |
| UI-THM-01 | `UIThemeMetadata` / `UIKeyMetadata` | 主题 key 元数据：`key`/`description`/`source`/`since`/`deprecated` | `platform::ui::theme::{ThemeTokenMetadata, TokenKind}` + EP/主题包 metadata；`ui::design` 校验/查询/覆盖测试 | 完成（UIF-2；`keyide.themeTokenMetadata` EP + 产品元数据注册 + 覆盖/废弃检测） | UIF-2 | 元数据校验/查询/覆盖/EP 测试 |
| UI-THM-02 | `UITheme` / `UIThemeBean` / `UIThemeLookAndFeelInfo` / `LafManager` / `UIThemeProviderListManager` | theme JSON（palette/UI colors/background/icon patcher）加载/应用/切换/监听；Laf 管理 | `ui::design::{UITheme, UIThemeBean, LafManager, UIThemeLookAndFeelInfo, UiThemeProviderListManager}`；产品主题 JSON 值在产品包 | 完成（UIF-2；通用模型/Laf/父子继承/监听/失败清单；产品 JSON 解析保留在 `src/theme` 适配器） | UIF-2 | 主题加载/切换/继承/监听/失败测试 |
| UI-THM-03 | `JBColor` / `NamedColorUtil` / `UIUtil` / `ColorUtil` | 命名色随主题解析；颜色工具 | `ui::design::{UiColor, NamedColor, ColorUtil, UiUtil}`；组件只用 token/命名色 | 完成（UIF-2） | UIF-2 | 命名色解析/RGB 混合/透明度测试 |
| UI-THM-04 | `JBUI` / `JBUIScale` / `JBValue` / `JBInsets` / `JBUI.Borders` / `JBUI.CurrentTheme` | DPI 缩放/insets/border/当前主题 typed 访问器 | `ui::design::{UiMetrics, UiScale, UiValue, UiInsets, UiBorders, CurrentTheme}` | 完成（UIF-2） | UIF-2 | 缩放/insets/border/typed token 测试 |
| UI-THM-05 | `IconLoader` / `IconDescriptor` / `IconPathPatcher` / `SvgElementColorPatcherProvider` / `AllIcons` | 逻辑图标描述符/加载/主题颜色 patch/产品图标包/生成图标表 | `platform::ui::theme::{IconDescriptor, IconSource}`；`ui::design::{IconLoader, IconRegistry, IconPathPatcher, SvgColorPatcher, AllIcons}`；产品 icon pack 产品包贡献 | 完成（UIF-2；产品 `ui_icon_registry()` 适配 `ICON_TABLE`，`keyide.iconDescriptor` EP 已声明） | UIF-2 | 逻辑图标/patch/深色变体/产品图标包测试 |
| UI-CMP-01 | `JB*` 组件（`JBTextField`/`JBCheckBox`/`JBComboBox`/`JBTable`/`JBList`/`JBScrollPane`/`JBTabs`/`SearchTextField`/`JBPanel`…） | 统一主题/缩放/键盘/无障碍的组件 | `ui::components::{UiTextField, UiCheckBox, UiComboBox, UiTable, UiList, UiScrollPane, UiTabs, SearchTextField, …}`（薄封装 gpui-kit；不 fork） | 完成（UIF-2 基础：21 个组件薄封装 + `UiComponentStyle`；焦点/键盘细节随 UIF-3 载体深化） | UIF-2 | token/无障碍/测试 id/headless 构建测试 |
| UI-CMP-02 | `FormBuilder` / Kotlin UI DSL（`panel`/`row`/`cell`/`titledSeparator`/`collapsibleRow`/`grid`/validation） | 声明式表单布局/校验/状态 | `ui::components::forms::{FormBuilder, UiDsl}`（Rust builder/macro 等价）；`ComponentValidator` | 完成（UIF-2；插件设置页已迁 `FormBuilder`/组件） | UIF-2 | 表单/校验/DSL/插件设置页集成测试 |
| UI-I18N-01 | `@Nls` / `DynamicBundle` / `BundleBase` | 本地化/占位符/消息包 | 平台 `i18n.rs` 已有 `I18N_BUNDLE_EP`/`I18nService`；UI API 统一 `NlsString`/`DynamicBundle` 等价；产品文案产品包 | 迁移中（平台 i18n 已有） | UIF-2 | UI API 统一/产品文案 |
| UI-LIFE-01 | `Disposer` / `@RequiresEdt` / `ClientProperty` / `AccessibleContextAccessor` | 生命周期/线程标注/组件属性/无障碍 | 平台 `Disposer`/`Runtime` 已有；keyide-ui 组件集成 `Disposable` scope、线程断言、组件属性、无障碍角色/标签 | 迁移中（平台 `Disposer`/`Runtime` 已有） | UIF-1 / UIF-2 | scope 释放/线程断言/无障碍 |

### 3.7 扩展点 / 插件声明目录

| ID | IntelliJ EP / plugin.xml 元素 | keyide EP / 贡献 DTO（目标） | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- |
| UI-EP-01 | `com.intellij.toolWindow` / `<toolWindow>` | `keyide.toolWindow` / `ToolWindowEP`（id/anchor/icon/factory/condition/secondary/canCloseContents/doNotActivateOnStart） | 完成（UIF-3；新框架 EP `keyide.toolWindow.framework`，旧 `TOOL_WINDOW_EP` 兼容） | UIF-3 | 静态/运行时同 DTO |
| UI-EP-02 | `com.intellij.applicationConfigurable` / `projectConfigurable` | `keyide.applicationConfigurable` / `keyide.projectConfigurable` / `ConfigurableEP`（全属性见 §3.4；运行时插件 Schema 页走同一投影） | 完成（UIF-5 契约/EP；旧 `SETTINGS_PAGE_EP` 兼容并在目录合并投影） | UIF-5 | 全属性/运行时 Schema 投影 |
| UI-EP-03 | `com.intellij.settingsGroup`（按 `ConfigurableGroup` 实现） | `keyide.settingsGroup` / `ConfigurableGroupDescriptor`（分组数据/顺序/父组/图标/关键词） | 完成（UIF-5） | UIF-5 | 分组树 |
| UI-EP-04 | `com.intellij.statusBarWidgetFactory` | `keyide.statusBarWidgetFactory` / `StatusBarWidgetFactoryDescriptor`（id/displayName/availability/order/side） | 完成（UIF-6；旧 `STATUS_BAR_WIDGET_EP` 兼容） | UIF-6 | 工厂生命周期 |
| UI-EP-05 | `com.intellij.notificationGroup` | `keyide.notificationGroup` / `NotificationGroupDescriptor`（id/displayType/bundle/key/actions） | 完成（UIF-6；旧 `NOTIFICATION_GROUP_EP` 兼容，产品组数据经 EP 注册） | UIF-6 | 组属性/产品数据 |
| UI-EP-06 | `com.intellij.welcomeScreen` | `keyide.welcomeScreen` / `WelcomeScreenProviderDescriptor` | 完成（UIF-6；产品 IDEA/minimal provider 已注册） | UIF-6 | 产品欢迎屏 |
| UI-EP-07 | `com.intellij.fileEditorProvider` | `keyide.fileEditorProvider` / `FileEditorProviderDescriptor`（文件条件/kind/priority/factory key） | 完成（UIF-4；产品 text/diff descriptor 已注册） | UIF-4 | provider 选择/pattern/priority/显式 id |
| UI-EP-08 | `com.intellij.editorNotificationProvider` | `keyide.editorNotificationProvider` / `EditorNotificationProviderDescriptor`（条件/通知内容/动作） | 完成（UIF-4） | UIF-4 | 通知收集/排序/动作 |
| UI-EP-09 | `com.intellij.uiDataRule` | `keyide.uiDataRule` / `UiDataRule` | 完成（UIF-1） | UIF-1 | 规则 EP 声明/贡献/owner 撤回 |
| UI-EP-10 | `com.intellij.search.optionContributor` | `keyide.search.optionContributor` / `SearchableOptionContributor` | 完成（UIF-5） | UIF-5 | 设置搜索贡献 |
| UI-EP-11 | `com.intellij.toolWindowLayoutProfileProvider` | `keyide.toolWindowLayoutProfileProvider` / `LayoutProfileDescriptor`（profile/layout/applyMode/migrationVersion） | 完成（UIF-3） | UIF-3 | 布局 profile |
| UI-EP-12 | `<actions>/<action>/<group>/<add-to-group>` | `ActionContribution` / `ActionGroupContribution` DTO + `keyide.action` / `keyide.actionGroup` sink | 完成（UIF-1） | UIF-1 | 声明式注册/排序/挂载/Action sink 回滚 |
| UI-EP-13 | `themeMetadata` / 主题包 / `iconTheme` | 现有 `THEME_PACKAGE_EP` / `ICON_THEME_PACKAGE_EP` 扩展 metadata/icon 描述 | 完成（UIF-2：`ThemePackage`/`IconThemePackage` 增 parent/version/metadata/descriptors；新增 `keyide.themeTokenMetadata`/`keyide.iconDescriptor` EP；产品元数据已注册） | UIF-2 | 主题/图标元数据/EP 测试 |
| UI-EP-14 | `keymap` 方案/绑定 | 现有 `KEYMAP_EP` 扩展 `KeymapScheme`/绑定；动作 id 与键位解耦 | 迁移中（平台 `keymap.rs` 已有） | UIF-1 | 动作 id 解耦 |
| UI-EP-15 | 静态插件与运行时插件同语义 | 静态插件经 `PluginContext`/typed builder/`ContributionBatch`；运行时经 manifest v2/v3 JSON + `ContributionPipeline` sink 校验/应用/回执/撤回；owner/禁用/卸载清理一致 | 迁移中（UIF-1 已补 Action sink/`ACTION_EP`/`ACTION_GROUP_EP` 与旧 `COMMAND_EP` 兼容适配；UIF-6 新增 statusBarWidgetFactory/notificationGroup/welcomeScreen EP；其余 UI sink 随切片补齐） | UIF-1..UIF-6 | 同 DTO/回滚/owner 清理 |

### 3.8 线程 / 生命周期 / 数据流

| ID | IntelliJ | keyide 映射 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- |
| UI-RT-01 | EDT（UI 线程） | gpui-kit 主线程；所有 UI 状态/`Entity`/`Window` 只在主线程读写 | 迁移中（现有产品即 gpui-kit 主线程模型） | 全程 | 线程断言/无后台 UI 写入 |
| UI-RT-02 | BGT / 后台更新 | `Runtime`/`TaskService` 后台任务；`ActionUpdateThread::Background` 更新会话在后台读取不可变 `UiContext` 快照，结果按 generation/version 回主线程应用 | 完成（UIF-1：`ActionUpdateSession` 后台更新 + 代际丢弃 + 取消；`SendDataContext` 只含 `Send + Sync` 值） | UIF-1 | 后台更新/代际/取消测试 |
| UI-RT-03 | ReadAction / WriteAction | 不复制锁；模型用不可变快照（`DocumentSnapshot`/`PsiFile`/`IndexSnapshot`）+ 版本/代际；后台读快照，UI 提交经平台服务/`DocumentService` 串行化 | 迁移中（平台快照/文档服务已有） | 全程 | 快照一致性/无锁 |
| UI-RT-04 | `ModalityState` / `TransactionGuard` | `Workbench`/`DialogWrapper` 模态栈与输入拦截；文档/UI 事务校验（按需） | 未开始 | UIF-2/UIF-3 | 模态栈/输入拦截 |
| UI-RT-05 | `Disposer` 父子释放 | 平台 `Disposer`/`PluginScope`/窗口/工程作用域；UI 组件/订阅/任务/进程挂 scope，关闭/卸载级联释放 | 迁移中（平台 `Disposer`/`PluginScope` 已有） | 全程 | 级联释放/幂等 |
| UI-RT-06 | `MessageBus`/监听器/协程 `StateFlow` | 平台 `MessageBus`/`Topic` + gpui-kit `Entity`/`observe`/`Task` + `futures` 通道；UI 事件按 owner 清理 | 迁移中（平台 `MessageBus` 已有） | 全程 | 事件顺序/owner 清理 |
| UI-RT-07 | `DumbService`/`IndexNotReadyException` | 平台 `Readiness`；动作 `Presentation`/页面/工具窗按 Readiness 禁用/排队/降级；`DumbAware` 等价能力标记 | 完成（UIF-1 动作 readiness 门禁由 `ActionManagerImpl` 按 `READINESS`/`PROJECT` 快照应用；页面/工具窗随 UIF-3/5） | UIF-1..UIF-3 | 就绪门禁/降级/既有测试 |

### 3.9 产品分层 / 边界 / 第二产品

| ID | 目标 | 验收 | 状态 | 切片 | 验证/备注 |
| --- | --- | --- | --- | --- | --- |
| UI-PROD-01 | 新建 `crates/keyide-product-idea`：品牌/主题值/图标包/自定义主题与渐变/语言包/onboarding/剩余专属窗口/插件清单（设置目录/专属页/schema、菜单动作、快捷键、入口、默认布局、通用面板已按用户确认归通用内容） | 产品包正式依赖只允许 `keyide-ui`/`keyide-platform`（不直接依赖 `gpui-kit`/`gpui`，视图/接口由 `keyide-ui` 暴露）；框架无 IDEA 名称/资产；IDEA 默认外观不回退 | 迁移中（UIF-7 阶段 1-3w：产品包骨架/品牌/logo/主题 JSON/欢迎屏/通知分组/内置 i18n 语言包/122 个图标资产/渐变主题算法/插件 ID 清单/语言包默认描述/图标主题与图标表/主题 schema·解析·loader·当前态与外观适配/设置分类目录数据/产品约定已迁；剩余专属窗口待迁） | UIF-7 | 依赖边界/外观回归/产品集成测试 |
| UI-PROD-02 | `minimal` 第二产品复用同一 UI 框架（当前在根包 `src/product.rs` + `src/plugins/minimal.rs`） | 独立配置/面板/主题；核心框架不回退；IDEA 资产不泄漏 | 迁移中（UIF-7 阶段 1-3a：`keyide-product-minimal` 独立品牌/logo/工作台配置/欢迎屏/通知分组数据与 `MinimalPlugin` 已迁入，不依赖 IDEA 包；3x 新增 minimal 独立性边界门禁；minimal 面板 UI/主题代码仍待迁） | UIF-3..UIF-7 | minimal 集成测试/外观基线/边界门禁 |
| UI-PROD-03 | 根包 `src/` 最终只留 `main.rs` + app bootstrap + 产品选择/组合根 | 根包不含通用 UI 实现（按过渡白名单收敛） | 迁移中（3x 新增 `root_crate_source_stays_within_transitional_whitelist` 白名单 + 已迁模块薄出口门禁；3h-3v 已迁终端/Diff/Commit/Targets/PR/控制台/通知/问题/结构/调试/占位面板、设置入口/目录/schema、默认布局计算等） | UIF-7 | 根包源码边界测试 |
| UI-PLUGIN-01 | 产品插件 crate：`keyide-plugin-platform`（11 个内置工具窗描述符/GDB 适配器/命令测试 runner）、`keyide-plugin-git`（Git VCS/差异内容来源/diff 描述符/Commit·Diff 面板）、`keyide-plugin-cmake`（CMake 外部系统导入/targets 描述符/Targets 面板）、`keyide-plugin-terminal`（terminal 描述符，终端面板 UI 属通用）、`keyide-plugin-vcs-github`（pull-requests 占位描述符/占位面板） | 插件只依赖 `keyide-ui`/`keyide-platform`（不直接依赖 gpui-kit/gpui，视图/接口由 keyide-ui 暴露）；产品包只通过 `PLUGIN_IDS` 决定加载哪些插件；插件内部实现与 UI 面板随阶段 3 迁移 | 迁移中（UIF-7 阶段 2/3b/3i-3m：5 个插件 crate 逻辑/描述符/本地图标资产已迁；终端面板→keyide-ui；Diff/Commit→git；Targets→cmake；PR 占位→vcs-github；插件面板工厂注册表已接入） | UIF-7 | 插件独立测试/边界测试/根包插件注册与 VCS/CMake 集成测试保持 |
| UI-BND-01 | `keyide-ui` 边界测试（产品/生态名、根包引用、资产/`std::fs`、Cargo 依赖方向、gpui-kit 优先/例外登记、注入违规自测、根包生产源码无直接 gpui、产品包只依赖 keyide-ui/keyide-platform 且无直接 gpui-kit、根包过渡白名单与 minimal 独立性） | `cargo test -p keyide-ui` 全绿；注入违规会红；未登记 `gpui_ext` 报红 | 完成（UIF-0；UIF-7 阶段 1 扩为 7 tests；3x 扩为 9 tests） | UIF-0 / UIF-7 | `crates/keyide-ui/src/boundary_tests.rs`（9 tests） |
| UI-BND-02 | 命名/API/impl 规则、UI 现状→目标归属表、parity checklist 落盘 | 本文档与基线文档可追踪每个 IntelliJ 类型/EP | 完成（UIF-0） | UIF-0 | 本文件 + `uif0-baseline.md` |
| UI-BND-03 | 目标模块骨架文档（`keyide-platform/src/ui/`、`keyide-ui/src/`、`gpui_ext/`） | 仅文档/空模块，无死代码；边界测试通过 | 完成（UIF-0） | UIF-0 | `platform/src/ui/mod.rs`、`keyide-ui/src/lib.rs`、`gpui_ext/mod.rs` |
| UI-BND-04 | UIF-1 Core UI API + DataContext + Action/Presentation/载体落地 | 平台/实现契约与测试；产品目录 DTO 注册；IDEA 菜单/动作表/占位/快捷键/命令面板既有测试保持；Workspace 动作处理器拆出主文件；`keyide-ui` 无产品名/资产 | 完成（UIF-1） | UIF-1 | 根包 437 + 平台 397（5 ignored）+ 进程集成 3 + `keyide-ui` 22 = 859 passed；`ActionManagerImpl`/`ActionUpdateSession`/`ActionSink`/载体投影测试 |
| UI-BND-05 | UIF-2 设计系统 + 组件/表单 + Dialog/Popup 基础落地 | 平台主题元数据/图标描述符/对话框契约；`keyide-ui::{design,components,dialogs,popups}`；产品主题适配/元数据 EP/图标注册表；插件设置页迁 `FormBuilder`/组件；`DialogRuntime` 迁 `Messages`；IDEA 默认外观/测试保持 | 完成（UIF-2） | UIF-2 | 根包 440 + 平台 399（5 ignored）+ 进程集成 3 + `keyide-ui` 42 = 884 passed；主题/图标/组件/表单/校验/对话框/弹层测试 + 插件设置页/确认对话框集成 |
| UI-BND-06 | UIF-3 Workbench + ToolWindow 框架基础落地 | 平台 `ui::toolwindow` 契约/EP/DTO；`keyide-ui::{workbench,tool_windows}` 管理器/工厂/内容/布局 profile/持久化抽象/Stripe/Pane/Header/DnD 模型；产品 `WorkbenchConfig`（IDEA/minimal）、`PanelFactoryTable`、默认布局 profile EP 注册；IDEA 默认布局/持久化/多窗口测试保持 | 完成（UIF-3 基础） | UIF-3 | 根包 441 + 平台 401（5 ignored）+ 进程集成 3 + `keyide-ui` 51 = 896 passed；懒创建/可用性/多内容/EP 贡献/owner 清理/SeedOnly/ForceOnce/migration/多窗口隔离/glass pane 测试 |
| UI-BND-07 | UIF-4 编辑区框架基础落地 | 平台 `ui::editor` DTO/EP；`keyide-ui::editor` FileEditorManager/Provider/Notification/标签分屏/编辑器模型/事件/动作/高亮器；产品 `EditorSession::editor_area_state`/`tabbed_container` 与 `dock/editor` 接入通用标签模型；`FILE_EDITOR_PROVIDER_EP`/`EDITOR_NOTIFICATION_PROVIDER_EP` 声明与产品 text/diff descriptor 注册；现有 LSP/PSI/断点/标签/多窗口测试保持 | 完成（UIF-4 基础） | UIF-4 | 根包 442 + 平台 403（5 ignored）+ 进程集成 3 + `keyide-ui` 61 = 909 passed；provider 选择/懒创建/多标签/分屏/状态往返/导航/取消与代际/通知/模型/事件/动作/高亮测试 |
| UI-BND-08 | UIF-5 Settings 框架契约与目录会话基础落地 | 平台 `ui::settings` ConfigurableEP 全属性/Group/SearchableOption/SettingsEditor + 5 个 EP；`keyide-ui::settings` SettingsCatalog/Configurable trait/SchemaConfigurable/OptionsEditorContext/SettingsSession/SettingsDialog/NonModal/Factory/ShowSettingsUtil/SettingsEditorRegistry/ConfigurableWrapper；产品 `generic_catalog` 投影 IDEA 目录树 + 插件/EP 页并接入 `SettingsView` 装配；旧设置测试保持 | 完成（UIF-5 基础） | UIF-5 | 根包 443 + 平台 404（5 ignored）+ 进程集成 3 + `keyide-ui` 65 = 915 passed；EP 全属性/分组/搜索/会话 Apply 失败保留/取消重置/导航/侧栏/单实例/工厂覆盖/目录投影测试 |
| UI-BND-09 | UIF-6 Notification / StatusBar / Welcome + 通用面板框架基础落地 | 平台 `ui::{notifications,status_bar,welcome}` 描述符/EP + `NotificationService` 描述符扩展；`keyide-ui::{notifications,status_bar,welcome,panels}` 通知中心/气泡/分组注册表、状态栏宿主/widget 管理/持久化、欢迎屏 provider/onboarding、通用面板描述符/注册表/状态模型；产品新 EP 声明、产品通知组/欢迎屏数据、状态栏消费通用宿主、通知面板消费 `NotificationCenter`、面板工厂表由通用面板描述符派生；IDEA 通知/状态栏/面板/欢迎屏数据与测试保持 | 完成（UIF-6 基础） | UIF-6 | 根包 445 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-ui` 76 = 931 passed；通知组/显示类型/balloon/中心/静音/历史/过滤、状态栏工厂生命周期/可用性/编辑器类/显隐持久化、欢迎屏 provider 选择/非模态/onboarding/产品数据、通用面板描述符/注册表/过滤选择动作、产品 EP 集成测试 |
| UI-BND-10 | UIF-7 阶段 1 品牌统一 + 产品包骨架 | 全仓品牌统一 IDEA/idea（主题 JSON/logo 资产迁产品包）；新建 `keyide-product-idea`/`keyide-product-minimal`（正式依赖仅 `keyide-ui`+`keyide-platform`）；`keyide-ui::kit` 统一 gpui-kit 公开 API 出口；产品数据委托产品包、主题常量消费产品包；边界测试新增产品包依赖/无直接 gpui-kit 检查 | 完成（UIF-7 阶段 1） | UIF-7 | 根包 445 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-product-idea` 3 + `keyide-product-minimal` 1 + `keyide-ui` 77 = 936 passed；产品包独立测试/边界测试（7 项）/主题/产品/最小产品/EP 集成测试 |
| UI-BND-11 | UIF-7 阶段 2 插件化拆分（Git/CMake/Terminal/GitHub） | 新建 `keyide-plugin-{git,cmake,terminal,vcs-github}` 独立插件 crate（仅依赖 `keyide-platform`，后续迁 UI 时加 `keyide-ui`，不直接依赖 gpui-kit/gpui）；插件逻辑/描述符/解析/测试迁入，根 `src/plugins/*` 保留薄 re-export；边界测试覆盖 4 个插件 crate；确认设置/菜单/动作/快捷键/入口/默认布局/通用面板（含 build/search）归通用内容，自定义主题/渐变/图标资产与语言包归产品专属 | 完成（UIF-7 阶段 2） | UIF-7 | 根包 438 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 3 + `keyide-product-minimal` 1 + `keyide-ui` 77 = 936 passed；插件独立编译/测试 + 边界测试（7 项） |
| UI-BND-12 | UIF-7 阶段 3a Build 通用面板 + minimal 插件/i18n/图标资产迁移 | `keyide-ui::panels` 增 Build 描述符与工厂映射；`MinimalPlugin` 迁 minimal 产品包；i18n 内置语言包迁 `keyide-product-idea::i18n_bundles()`；122 个图标资产迁 `keyide-product-idea/assets/icons/`，插件专属图标落插件 assets；工具脚本路径同步 | 完成（UIF-7 阶段 3a） | UIF-7 | 根包 438 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 3 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 937 passed；Build 描述符/插件贡献/i18n/主题图标/产品集成测试 |
| UI-BND-13 | UIF-7 阶段 3b platform 插件独立 + 插件 ID 清单 + 渐变主题迁移 | `PlatformPlugin`/命令测试 runner 迁 `keyide-plugin-platform`（本地图标资产）；产品包 `PLUGIN_IDS` 清单数据化；`gradient.rs` 迁 `keyide-product-idea::gradient`（用 `keyide_ui::kit`，4 项像素测试随迁） | 完成（UIF-7 阶段 3b） | UIF-7 | 根包 434 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 7 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 937 passed；插件独立编译/测试/边界测试/渐变像素测试 |
| UI-BND-14 | UIF-7 阶段 3c 语言包数据层迁 IDEA 产品包 | 默认文件类型/语言/LSP 描述数据迁 `keyide-product-idea::language_pack`；根 `src/language_pack.rs` 保留贡献装配/回滚并委托产品包数据；语法/PSI 基础设施留产品核心/平台 | 完成（UIF-7 阶段 3c） | UIF-7 | 根包 434 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 8 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 938 passed；语言包数据/注册表回滚/PSI 集成测试保持 |
| UI-BND-15 | UIF-7 阶段 3d 图标主题/图标表迁 IDEA 产品包 | `icons.rs`/`icon_table.rs` 迁 `keyide-product-idea`（用 `keyide_ui::kit`，不直接依赖 gpui-kit）；根 `theme/icons.rs` 薄 re-export + 2 项测试适配；`ui_icon_registry` 消费产品包 `ICON_TABLE`；工具脚本路径同步 | 完成（UIF-7 阶段 3d） | UIF-7 | 根包 434 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 8 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 938 passed；图标主题切换/插件图标覆盖/主题适配/外观测试保持 |
| UI-BND-16 | UIF-7 阶段 3e 主题 schema/解析/loader 迁 IDEA 产品包 | `theme/{schema,resolve,loader}.rs` 迁 `keyide-product-idea::theme`；`keyide_platform` 重导出 serde/serde_json 供产品包使用（不新增产品依赖）；根 `theme/mod.rs` 引用产品包 loader/resolve；32 项主题解析测试随迁 | 完成（UIF-7 阶段 3e） | UIF-7 | 根包 402 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 40 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 938 passed；主题解析/令牌回退/加载/外观测试保持 |
| UI-BND-17 | UIF-7 阶段 3f 主题当前态/外观适配迁 IDEA 产品包 | 根 `theme/mod.rs` 生产实现迁 `keyide-product-idea::theme`（当前主题状态/切换/令牌访问器/通用主题适配）；根包保留薄出口 + 3 项 `ui_adapter_tests`；19 项主题测试随迁产品包 | 完成（UIF-7 阶段 3f） | UIF-7 | 根包 383 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 59 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 938 passed；主题切换/外观/皮肤几何测试保持 |
| UI-BND-18 | UIF-7 阶段 3g VCS 运行时迁 Git 插件 | `src/vcs.rs`（VcsRuntime 状态/差异/暂存/提交/回滚/推送）迁 `keyide-plugin-git::vcs`；插件加 `keyide-ui` 依赖（仍仅 keyide-ui+keyide-platform）；根 `src/vcs.rs` 薄 re-export + 根包 VCS 集成测试保留 | 完成（UIF-7 阶段 3g） | UIF-7 | 根包 383 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 59 + `keyide-product-minimal` 2 + `keyide-ui` 77 = 938 passed；VCS 状态/差异/提交/回滚/推送测试保持 |
| UI-BND-19 | UIF-7 阶段 3h 通用面板框架/令牌/快照/服务 | `PanelName`/`PanelFacts`/`PanelFactory`、令牌结构迁 `keyide-ui`；当前主题/字体/图标快照全局；可见性 provider、按类型/按名面板服务、`PanelDataSignal`；根 `app`/`workspace_session` 注入 | 完成（UIF-7 阶段 3h） | UIF-7 | 全量门禁 938 passed（5 ignored）；主题/图标/字体/面板集成测试保持 |
| UI-BND-20 | UIF-7 阶段 3i–3s 通用/插件面板 UI 迁移 | 终端运行时+面板、Diff/Commit 面板（Git 插件）、Targets 面板（CMake 插件）、PR 占位（vcs-github 插件）、Build/Run 控制台、通知中心、Problems/Structure/Debug/占位面板迁入 keyide-ui/插件；面板宿主回调/文件图标 provider/插件面板工厂注册表/按名服务 | 完成（UIF-7 阶段 3i–3s） | UIF-7 | 全量门禁 938 passed（5 ignored）；各面板集成测试保持，根包对应模块薄出口 |
| UI-BND-21 | UIF-7 阶段 3n–3v 设置入口/目录/schema/布局/产品约定迁移 | 设置入口菜单组件、默认停靠布局占比/尺寸、设置 schema 迁 keyide-ui；设置分类目录数据、产品约定迁 IDEA 产品包；根包薄出口/适配 | 完成（UIF-7 阶段 3n–3w） | UIF-7 | 全量门禁 938 passed（5 ignored）；设置目录/窗口/schema/产品/最小产品测试保持 |
| UI-BND-22 | UIF-7 阶段 3x 根包收敛白名单 + minimal 独立性门禁 | `keyide-ui` 边界测试新增根包顶层过渡白名单、已迁模块薄出口禁回流、minimal 不依赖/引用 IDEA 产品包/资产/插件 | 完成（UIF-7 阶段 3x） | UIF-7 | 根包 378 + 平台 407（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 59 + `keyide-product-minimal` 2 + `keyide-ui` 84 = 940 passed；边界测试 9 项 |
| UI-BND-23 | UIF-7 阶段 3y–3aa 外观运行时/动作状态/项目树面板迁移 | `design::appearance` 通用外观切换 + 宿主提供者；`actions::state`；`panels::tree` 通用项目树面板 + 根包投影服务；根包白名单与薄出口门禁更新 | 完成（UIF-7 阶段 3y–3aa） | UIF-7 | 全量门禁 940 passed（5 ignored）；外观/动作状态/项目树/文件树/编辑器图标测试保持 |
| UI-BND-24 | UIF-7 阶段 3ab Local History 窗口 UI 迁入产品包 | LocalHistoryView/Scope/窗口槽位/差异预览/标签/还原迁 `keyide_product_idea::local_history`，宿主注入工程/VCS/对话框；根包薄组合根 | 完成（UIF-7 阶段 3ab） | UIF-7 | 全量门禁 940 passed（5 ignored）；Local History 集成测试保持 |
| UI-BND-25 | UI 地基 F-0 审计基线 | 根包模块/耦合矩阵/生态词/Host 调用点/边界基线审计落盘 `docs/2026-12-20-ui-foundation-audit.md` | 完成（F-0） | F-0 | 不改生产行为；全量门禁保持 |
| UI-BND-26 | UI 地基 F-1 Host Services 核心 | `keyide-platform::ui::host` DTO；`keyide-ui::host` UiHost/WindowHost traits、HostServices/ProductBrand Global、默认/多窗口隔离测试；根 `src/host.rs` 过渡实现；标题栏消费通用品牌快照；开源复用策略登记 | 完成（F-1） | F-1 | 根包 379 + 平台 409（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 59 + `keyide-product-minimal` 2 + `keyide-ui` 87 = 946 passed；Host 缺失/覆盖/多窗口隔离/品牌/根 Host 测试 |

## 4. 维护规则

1. 每个切片开工前把对应行状态从 `未开始` 改为 `迁移中`，并写清旧实现/兼容入口；完成时改为 `完成`，附提交号、测试名与真实消费者。
2. 任何新增 UI 扩展点/IntelliJ 机制必须先在本清单登记行（ID/切片/目标归属/验证），再写代码。
3. 每个 gpui 兜底例外必须同步更新计划 §10.2 登记表与 `crates/keyide-ui/src/boundary_tests.rs::REGISTERED_GPUI_EXT_FILES`，缺一不可。
4. 计划 §3 的 IntelliJ 对照表与本清单保持同一组类型/职责；若需新增/调整，先改计划与本清单，再施工。
5. 每片完成后更新 `PLAN.md`、`CONVENTIONS.md`、计划 §10.1 施工记录与本清单状态。
