# keyide UI 框架地基补齐计划（2026-12-20）

> 目标：先把支撑 `src/` 收口的**宿主服务层（Host Services）**和产品数据边界打好，再继续物理迁移剩余 UI。  
> 原则：不偷懒、不简化、不绕过边界；直接对齐 IntelliJ Platform 的服务/扩展点/数据上下文分层；每个切片必须可独立验证、可回滚、全量门禁全绿。

---

## 0. 结论与范围

当前状态不是“UI 已经迁完只差搬运”，而是：

- `keyide-platform::ui`：已有中性契约/DTO/EP；
- `keyide-ui`：已有设计系统、通用面板框架、设置框架、通知/状态栏/欢迎屏、动作管理核心、工具窗/编辑器模型；
- **缺失的是**：让根包 UI（`action/`、`settings/`、`dock/`、`chrome/`、`workspace*`、`editor_session`、语言运行时等）能够在不引用根包具体类型、不引入产品/生态词的前提下迁入通用层的 **Host Services 层**，以及把产品数据（动作目录、设置页、工具栏/状态栏内容、语言包/语法 provider、产品占位）彻底外置到产品包/插件。

本计划只做“地基”，不把剩余文件简单挪目录。完成 F-0..F-10 后，根 `src/` 只保留：

- `main.rs`：进程入口；
- `app.rs`：bootstrap/组合根（创建 `Application`/`GpuiRuntime`、声明 EP、装载插件、安装 Host 实现、打开启动窗口）；
- `product.rs`：产品选择/描述符/产品包委托；
- `plugins/`：内置插件清单与组合根注册（插件实现均在独立 crate）。

其余通用 UI、通用运行时/会话服务、语言基础设施进入 `keyide-ui`/`keyide-platform`；产品专属内容进入 `keyide-product-idea`/`keyide-product-minimal`/插件 crate。

### 0.2 开源复用策略（2026-12-20 用户确认：能抄就抄，提高效率）

- **优先复用成熟实现**：IntelliJ Platform Community（Apache-2.0）的接口/职责/生命周期/数据结构/算法，以及 gpui-kit/zed（Apache-2.0）的 GPUI 宿主/组件模式，能直接照搬语义与结构的直接照搬，只做 Rust/gpui-kit 最小翻译；不在已有成熟方案上自创简化版。
- **许可合规**：仅复用 Apache-2.0/MIT/BSD 等宽松许可代码；不引入 GPL/AGPL。直接复制或改编的源码/资产必须保留原版权与许可证头（或 SPDX/来源说明），并登记到 `THIRD_PARTY_NOTICES.md`；产品专属名称/资产不得进入 `keyide-ui`/`keyide-platform`。
- **参考源码位置**：IntelliJ Community 本机参考克隆位于 `D:\Users\ASUS\ZCodeProject\_ref\intellij-community`（Apache-2.0）；gpui-kit 位于 `D:\Users\ASUS\ZCodeProject\gpui-kit`（Apache-2.0）。移植前先查对应源码与现有测试，按真实文件/行号登记来源。
- **效率原则**：优先搬运/适配经过上游验证的接口签名、状态机、扩展点注册/owner 回滚、布局/动作/设置/工具窗数据流与测试用例；不为“看起来原创”重写已有逻辑。适配时保留与上游可对照的命名（如 `AnAction`/`Presentation`/`DataContext`/`Configurable`/`ToolWindowEP`/`FileEditorManager`）。

### 0.1 不可违反的铁律（每个切片都检查）

1. **gpui-kit 优先**：默认只用 `gpui_kit` 公开 API；直接 `gpui` 仅允许 `keyide-ui::gpui_ext/` 已登记例外（当前为空）。
2. **依赖方向**：
   - `keyide-platform` 不依赖 `gpui-kit`/`gpui`；
   - `keyide-ui` 只依赖 `keyide-platform` + `gpui-kit`；
   - 产品包/插件 crate 正式依赖只允许 `keyide-ui` + `keyide-platform`，禁止直接 `gpui-kit`/`gpui`；
   - 根包不直接依赖 `gpui`。
3. **`keyide-ui` 生产源码边界**：不得出现产品/生态词（`idea/jetbrains/intellij/cmake/gdb/git/rust/cargo/cpp/java/kotlin/python/clangd/...`）、根包/产品 crate 引用、`include_bytes!`/`include_str!`、`std::fs`/`std::process`。
4. **平台边界**：`keyide-platform` 生产源码不出现 gpui-kit/gpui 类型，不内置产品/生态枚举与默认值。
5. **minimal 独立**：`keyide-product-minimal` 不依赖/引用 IDEA 产品包、主题资产、IDEA 插件；minimal 必须通过同一套 Host Services 与通用框架工作。
6. **外观冻结**：IDEA 默认主题/资产/布局/几何/文案/测试不回退；每次迁移先跑现有几何/像素/交互测试。
7. **单线程模型**：不引入 Swing/EDT/ReadWriteLock/旧新 UI 双路径；UI 状态/Entity/Window 只在 gpui-kit 主线程读写，后台任务走平台 `Runtime`/`TaskService`。
8. **文档与提交**：代码与文档分开提交；每片更新 `PLAN.md`、`CONVENTIONS.md`、`docs/2026-12-19-ui-framework-intellij-plan.md` §10.1、parity checklist。

---

## 1. 地基缺口清单（审计结论）

| # | 缺口 | 当前表现 | 阻塞的迁移 |
| --- | --- | --- | --- |
| G1 | 窗口/工作区宿主上下文 | `dock/*`、`chrome/*`、`workspace.rs` 直接引用根 `workspace_runtime::WorkspaceRuntime/WorkspaceHandle`、`workspace_session::WorkspaceSession`、`kernel::{application,project}`；依赖“当前窗口兼容镜像” | `dock/{layout,tool_windows,dnd,persistence,locator,panels,skin}.rs`、`chrome/*`、`workspace*.rs` |
| G2 | 面板/工具窗注册表 | `plugin::Registry` 在根包，`Registry::from_extensions` 调根 `dock::panels::factory_for`；产品面板工厂表混在根包 | `dock/panels.rs`、`plugin/mod.rs`、工具窗/动作视图组 |
| G3 | 动作宿主 | `action/*` 直接取根 `kernel`、`workspace_session::editor`、`workspace_runtime`、`plugin::Registry`、`search_everywhere`、`notifications`、`settings`；`catalog.rs` 是 IDEA 菜单数据且引用根 `*_actions` 类型 | `action/*`、`*_actions.rs`、菜单栏/工具栏/命令面板/键位页 |
| G4 | 设置页宿主 | `settings/*` 绑定根 `run/debug/test_runtime/language/EditorSession/extension_host_runtime/operations`；`forms/drafts/content/appearance` 生产文案含 `gdb/python/cargo/IDEA` | `settings/*`、设置窗口/专属页 |
| G5 | 产品品牌/外观内容 | `chrome/title_bar` 读 `product::current`、产品 logo、`rust@20x20` 等工具栏图标；`chrome/status_bar` 内置 `Cargo Check` 产品项 | `chrome/*`、`workspace.rs` |
| G6 | 停靠布局状态归属 | `WorkspaceHandle.tool_layout` / 根 `dock/tool_windows` 持有布局状态；`keyide-ui::tool_windows::ToolWindowManagerImpl` 未成为唯一真源 | `dock/layout`、`dock/tool_windows`、多窗口恢复 |
| G7 | 编辑器/语言运行时边界 | `EditorSession` 依赖根 `language`、`vcs`、`file_tree`、`settings_schema`、`notifications`；`dock/editor` 直接调用根 `action::carrier`/`editor_popups`；PSI/Tree-sitter provider 含生态标识与 `include_str!` | `editor_session.rs`、`dock/editor*.rs`、`language/*` |
| G8 | 产品占位/剩余专属窗口 | Database/Python/Rust 仍是通用 `PlaceholderPanel`；无产品专属工厂/内容 | `keyide-product-idea` 剩余窗口/占位 |

---

## 2. 目标架构

```text
keyide-platform::ui
  ├─ data: DataKey<T> / DataContext / UiDataProvider / DataSnapshot
  ├─ action: AnAction / ActionGroup / Presentation / ActionManager / EP
  ├─ toolwindow / editor / settings / notifications / status_bar / welcome / theme
  └─ host DTOs（无 gpui 类型）: HostWindowId, WindowContextKey, 各类快照 DTO
        ▲
        │
keyide-ui
  ├─ framework: design / components / dialogs / popups / notifications / status_bar /
  │             panels / settings / actions / tool_windows / editor / workbench
  ├─ host: HostServices（gpui-facing traits + global registry + default/fake 实现）
  │   ├─ UiHost          Application/Project/WindowContext/日志/产品品牌
  │   ├─ WindowHost      每窗口会话上下文、打开文件、reveal 面板、布局持久化
  │   ├─ ActionHost      动作上下文数据、动作目录 provider、handler registry、键位存储
  │   ├─ SettingsHost    设置目录/页面 provider、各运行时段适配接口
  │   ├─ LanguageHost    PSI/LSP/语法/诊断/导航 provider
  │   └─ AppearanceHost  主题/图标/i18n/渐变（已落地，继续补标题栏/工具栏内容）
  ├─ runtime/host_impl: 可复用的 GPUI 运行时/会话服务（kernel/workspace_session/
  │                     workspace_runtime/editor_session/语言运行时等逐步迁入）
  └─ chrome: 标题栏/竖条/状态栏通用渲染（产品内容通过 provider/registry 注入）
        ▲
        │
产品包 / 插件 crate（只依赖 keyide-ui + keyide-platform）
  ├─ keyide-product-idea: 品牌/主题/图标/i18n/语言包/设置目录与产品设置页/
  │                       动作目录/产品工具栏与状态栏项/产品占位/产品插件清单
  ├─ keyide-product-minimal: 独立最小产品数据与最小插件（不依赖 IDEA）
  └─ keyide-plugin-*: Git/CMake/Terminal/GitHub/Platform 的插件逻辑与面板 UI
        ▲
        │
根包 keyide（只做组合根）
  └─ main.rs / app.rs / product.rs / plugins/mod.rs（把 Host 实现、产品 provider、
     插件清单装配进 keyide-ui；不再包含通用 UI/运行时实现）
```

### 2.1 Host Services 设计原则

- **接口在 `keyide-ui::host`（GPUI 面向）或 `keyide-platform::ui`（中性 DTO）**；实现由根组合根/产品包/插件注入。
- **多窗口正确性优先**：所有窗口相关 API 必须显式带 `Window`/`AnyWindowHandle` 或 `WindowId`；禁止新增“当前窗口兼容镜像”路径。旧 `current_runtime/current_handle` 只允许在过渡测试中保留，切片 F-6 结束时删除。
- **数据所有权清晰**：UI 不直接读根包 `Entity<Runtime>`；只能通过 Host trait、`DataContext` 或 `panel_service` 取 DTO/快照；需要响应式更新时由宿主更新 `PanelDataSignal` 或提供 `Entity` 观察句柄（见 `keyide_ui::panels` 既有模式）。
- **产品内容外置**：`keyide-ui` 只认识 provider trait/注册表/DTO；产品字符串、图标 key、主题 JSON、动作目录、设置页内容全部在 `keyide-product-idea`（或插件）。
- **默认/测试实现**：每个 Host 服务提供无产品依赖的默认/fake 实现（用于 keyide-ui 单测、minimal 基础启动），根/产品覆盖安装；未安装时显式降级/日志，不 panic。
- **生命周期**：`HostServices` 作为 GPUI `Global`，由组合根在 bootstrap 阶段安装；窗口级上下文通过 `WindowHost::window_context(window)` 解析，窗口关闭/切换工程时由宿主更新；订阅随 Entity/Global 生命周期释放。

### 2.2 Host Services 核心接口草案（Rust 示意，最终以实现评审为准）

```rust
// keyide-ui::host
pub trait UiHost: 'static {
    fn application(&self, cx: &App) -> Option<Application>;
    fn project(&self, cx: &App) -> Option<Project>;
    fn window_context(&self, cx: &App, window: AnyWindowHandle) -> Option<Arc<dyn WindowHost>>;
    fn log_error(&self, message: &str);
    fn log_warn(&self, message: &str);
    fn debug_enabled(&self) -> bool;
}

pub trait WindowHost: 'static {
    fn window_id(&self) -> WindowId;
    fn application(&self) -> Application;
    fn project(&self) -> Project;
    fn active_file(&self, cx: &App) -> Option<ActiveFileInfo>;
    fn context_data(&self, cx: &App, key: &str) -> Option<String>;
    fn open_file(&self, path: &Path, window: &mut Window, cx: &mut App) -> Result<(), String>;
    fn reveal_tool_window(&self, name: PanelName, window: &mut Window, cx: &mut App);
    fn persist_tool_window_layout(&self, layout: &ToolWindowLayoutState) -> Result<(), String>;
    fn load_tool_window_layout(&self) -> Option<ToolWindowLayoutState>;
}

pub trait ActionHost: 'static {
    fn context_data(&self, cx: &App, window: Option<AnyWindowHandle>, key: &str) -> Option<String>;
    fn ui_context(&self, cx: &App, window: Option<AnyWindowHandle>) -> DataSnapshot;
    fn catalog(&self) -> ActionCatalogData;
    fn invoke_handler(&self, id: &ActionId, window: &mut Window, cx: &mut App) -> bool;
    fn log_error(&self, message: &str);
}

pub trait SettingsHost: 'static {
    fn catalog_data(&self, application: Option<&Application>) -> SettingsCatalogData;
    fn page_provider(&self, page_id: &str) -> Option<Arc<dyn SettingsPageProvider>>;
    fn open_settings(&self, window: &mut Window, cx: &mut App, page: Option<&str>, query: Option<&str>);
}
```

> 说明：`WindowId`/`ActiveFileInfo`/`ActionCatalogData`/`SettingsCatalogData`/`ToolWindowLayoutState` 等均为 `keyide-platform::ui` 中性 DTO（无 gpui 类型），可 serde 往返，便于持久化、多窗口与插件贡献。

---

## 3. 分阶段切片计划

> 顺序按依赖拓扑：先 Host 核心与注册表（F-0..F-3），再动作/设置/停靠壳层（F-4..F-6），最后编辑器/运行时/语言/产品占位与根收口（F-7..F-10）。  
> 每个切片独立提交（代码、文档分开），每片结束全量门禁全绿且现有测试总数不下降（新增测试计入）。

### F-0：审计基线与边界快照（不改变行为）

**目标**：把当前根包耦合、Host 调用点、产品数据位置、边界禁词固定成可执行审计，避免边迁边乱。

- 产出 `docs/2026-12-20-ui-foundation-audit.md`：
  - 根 `src/` 每个模块的依赖表（谁引用 `kernel/workspace_runtime/workspace_session/theme/product/plugins/action/settings/...`）；
  - Host Services 调用点清单（窗口上下文、动作、设置、面板注册、主题/品牌/图标/语言）；
  - 产品/生态词清单（生产源码，不含注释/cfg(test)），明确哪些必须外置到产品包；
  - 根包过渡白名单与最终目标白名单。
- 边界测试补充：扫描根包新增未登记顶层模块；扫描 `keyide-ui` 仍无产品词/资产/fs；记录当前边界测试数。
- 验证：不改生产行为；`cargo fmt/clippy/check/test` 全绿；文档提交。

**退出标准**：审计文档评审通过，后续每个切片都能在审计表里勾掉对应行。

### F-1：Host Services 核心（`keyide-ui::host` + platform DTO）

**目标**：建立所有后续迁移共用的 Host 基础，不再让 UI 直接引用根包运行时。

- `keyide-platform::ui::host`（无 gpui）：
  - `WindowId`、`ActiveFileInfo`、`WindowContextSnapshot`、`ActionCatalogData`、`ActionEntryData`、`ActionGroupData`、`SettingsCatalogData`、`SettingsPageKindData`、`ToolWindowLayoutState` 等中性 DTO（可 serde）；
  - `DataKey` 扩展：`ACTIVE_FILE`、`VCS_BRANCH`、`TASK_PROGRESS`、`WINDOW_ID` 等；提供 typed `DataContextExt` 访问器。
- `keyide-ui::host`：
  - `HostServices` Global（`install_host_services`/`host_services`）；
  - traits：`UiHost`、`WindowHost`、`ActionHost`、`SettingsHost`、`LanguageHost`（后续切片扩展方法；本片先落核心 + 默认实现）；
  - 默认/测试实现：`DefaultHostServices`/`TestHost`，无产品依赖；未安装时明确错误/降级；
  - `ProductBrand` Global（`id/display_name/home_title/logo`）与 `install_product_brand/current_product_brand`，由根 `product::install` 镜像写入；
  - `WindowHost` 的 fake 实现与多窗口测试夹具。
- 根过渡适配：新增 `src/host.rs`（组合根实现 `RootHostServices`，委托 `kernel/workspace_runtime/workspace_session/product`，仅此文件允许引用根运行时；后续 F-8 迁移时逐步薄化/删除）。
- 测试：
  - 未安装 Host 的降级行为；安装/覆盖；多窗口上下文按 handle 隔离（不落到“当前窗口”）；ProductBrand 安装与读取；DTO serde 往返；`keyide-ui` 边界测试保持全绿。
- 验收：不改变现有行为；全量门禁绿；`keyide-ui` 生产源码无生态词。

### F-2：工具窗注册表与面板工厂反转

**目标**：把 `plugin::Registry`/`ToolWindowContribution`/`PanelFactoryTable` 从根包移入通用层，产品只提供工厂/描述符。

- `keyide-ui::tool_windows::registry`：
  - 迁入 `Registry`/`ToolWindowContribution`（`PanelName`/`PanelFactory`/`DockPlacement`/`ToolWindowExtensions` 均已是通用类型）；
  - `Registry::from_extensions(application)` 使用 `PanelFactoryResolver` Global（由组合根安装）解析工厂；未安装时 fallback `placeholder_factory`；
  - `PanelFactoryResolver` 支持插件面板工厂注册表（已有）+ 产品默认表 + 占位工厂，解析优先级固定并测试。
- 产品面板工厂表迁出：
  - 通用面板工厂（editor/tree/run/build/console/notifications/problems/structure/debug/terminal/search/placeholder）由 `keyide-ui::panels` 提供默认注册；
  - 产品专属面板（commit/diff/targets/pull-requests）由插件工厂注册表提供；
  - 根 `dock/panels.rs` 只保留组合根薄适配（或在 F-6 删除）；`product.rs`/插件清单只决定插件加载。
- 根 `src/plugin/mod.rs` 改薄 re-export/组合根投影；`src/plugins/mod.rs` 注册插件工厂。
- 测试：现有插件注册/面板工厂/工具窗顺序/未知面板占位/多窗口面板测试保持；新增 resolver 优先级/未安装 fallback/插件覆盖测试。

### F-3：产品品牌/外观/标题栏渐变/工具栏内容外置

**目标**：让 `chrome/*`、`workspace.rs` 不再直接读 `theme`/`product`/产品图标字符串。

- `keyide-ui::design`：
  - `ProductBrand` 接入（F-1）；
  - `TitleBarGradientProvider`/`current_title_bar_gradient`（产品包注入渐变图像生成；IDEA 渐变算法继续留 `keyide-product-idea::gradient`）；
  - 图标快照/文件图标 provider 已有；补充 `current_theme_*` 访问器/类型别名供通用 UI 使用（不暴露产品 JSON）。
- `keyide-product-idea`：
  - 工具栏图标/按钮数据（含 `rust@20x20` 等产品 icon key）、标题栏品牌配置、状态栏产品项（`Cargo Check` 等）从根 `chrome/title_bar/widgets.rs`、`chrome/status_bar.rs` 拆为产品数据/provider；
  - 保留 `theme`/`icons`/`gradient`/`i18n_bundles` 作为产品实现。
- 根 `product::install` 同步安装 `ProductBrand`/渐变 provider/工具栏 provider；`chrome/title_bar.rs`/`status_bar.rs` 只依赖 Host/Provider。
- 测试：标题栏品牌/logo/三态菜单/工具栏插件项/状态栏项目/渐变图像像素测试保持；minimal 品牌/工具栏/状态栏不泄漏 IDEA 数据；新增 provider 覆盖/缺失降级测试。

### F-4：动作框架迁移（ActionHost + 动作目录外置）

**目标**：`src/action/*` 迁入 `keyide-ui::actions`，IDEA 动作目录迁 `keyide-product-idea::action_catalog`，根只留动作处理器适配。

- 动作类型外置（通用小类型）：
  - `*_actions.rs`（workspace/run/debug/editor/test/build/settings/vcs）中的 gpui `Action` 结构迁 `keyide_ui::actions::builtin`（仅结构体/命名空间，无产品词）；根文件改薄 re-export；
  - `GotoAction`/`ResetToolWindowLayoutAction`/`OpenToolwindowMenu` 等载体动作同样迁 `keyide-ui` 对应模块（`dock` 动作类型由 `tool_windows` 提供）。
- 动作内核迁 `keyide_ui::actions`：
  - `mod.rs` 类型（ActionId/Entry/Kind/Member/Group/Presentation/ActionRegistry/EntryAction/present/install/refresh_application_actions）迁入；根包引用改为 `ActionHost`；
  - `carrier.rs`、`keymap.rs`、`palette.rs`、`tree.rs`、`views.rs`、`search.rs`、`rules.rs`、`expanded_menu.rs`、`state.rs` 全部迁入（按依赖顺序：rules/search/tree/views → keymap → carrier/palette/expanded_menu）；
  - 动作目录：`catalog.rs` 数据（菜单/组/占位/动作 id/文本/快捷键）迁 `keyide-product-idea::action_catalog`，实现 `ActionCatalogProvider` 由产品包/组合根注册；`keyide-ui` 不出现 IDEA 菜单字符串；
  - 动作处理器：`ActionHost` 提供 handler registry；根 `workspace_action_handlers.rs` 改为在组合根注册产品 handler（或后续迁 product-idea/plugins 提供 DTO 回调）；通用动作 handler（工具窗/设置/命令面板等）迁 `keyide-ui`。
- 根 `src/action` 变薄/删除；`app.rs` 的 `action::declare_extensions/install` 改调 `keyide_ui::actions`；`settings/keymap` 通过 `SettingsHost`/keymap store 访问。
- 测试：现有动作表/菜单/占位/快捷键/命令面板/工具栏/右键菜单/插件动作/动态刷新/readiness 门禁测试全部保持；新增 `ActionHost` 多窗口上下文/目录 provider/未安装降级测试。

### F-5：设置窗口与专属页迁移（SettingsHost + 产品页面 provider）

**目标**：`src/settings/*` 通用壳迁 `keyide-ui::settings::ui`，产品设置页与产品文案迁 `keyide-product-idea::settings_pages`，根只保留组合根入口。

- `keyide-ui::settings`：
  - 通用 UI 壳：`mod.rs` 窗口/单实例/初始请求、`render.rs`、`sidebar.rs`、`chrome.rs`、`icons.rs`、`tree.rs`（通用树/搜索模型迁入，产品目录数据留产品包）、`content.rs` 通用页容器/占位/总览、`actions.rs` 导航/搜索/Apply 事务、`drafts.rs` 通用草稿/文本域、`forms.rs` 通用表单卡片/字段行；
  - `SettingsHost`：目录 provider、页面 provider 注册表、运行时适配接口（见 2.2）；`open/open_at/search/generic_catalog` 通用入口；
  - `SettingsPageProvider` trait：`id/title/kind/description/keywords/parent`、`create_view`、`is_dirty/apply/reset/validate`；支持旧 `Configurable`/EP 页适配。
- `keyide-product-idea::settings_pages`：
  - `appearance`（主题/语法/图标/语言页，通过 `AppearanceHost`）、`keymap`（键位页，通过 `ActionHost`/keymap store）、`plugins`（插件状态页，通过 `SettingsHost` 插件状态回调）、`operations`（安全/遥测/更新页，通过运行时回调）、`plugin_page`（EP 配置页）、`forms` 中 run/debug/test 产品页与 `drafts` 产品文案（`gdb/python/cargo/IDEA` 等生态词只在产品包）；
  - `language_servers` 页通过 `SettingsHost` 的语言服务器设置接口；
  - 目录数据继续用 `keyide-product-idea::settings_catalog`，通过 provider 提供给通用壳。
- 根 `src/settings*`：`settings_schema.rs` 薄出口保留（或迁入 `keyide-ui::settings::schema` 后删除）；`settings_pages.rs` 保留平台契约 re-export；`settings_actions.rs` 动作迁 `keyide-ui`；根只注册 `SettingsHost`/产品页面 provider。
- 测试：现有设置窗口/搜索/Apply/Reset/插件页/运行时插件设置/键位/外观/语言服务器测试全部保持；新增页面 provider 注册/覆盖/缺失降级/多窗口设置窗口隔离测试；`keyide-ui` 生产源码无生态词。

### F-6：停靠/工具窗/壳层宿主迁移（Dock + Chrome + Workspace）

**目标**：`dock/{layout,tool_windows,dnd,persistence,locator,panels,skin}.rs`、`chrome/*`、`workspace*.rs` 迁入 `keyide-ui`，根只保留组合根。

- 工具窗状态真源：
  - `keyide-ui::tool_windows::manager` 成为唯一 ToolWindow 布局真源，按 `WindowId` 隔离；移除 `WorkspaceHandle.tool_layout` 兼容路径；
  - `ToolWindowHost`/`WindowHost` 提供布局持久化（走平台 `SettingsStore`/`WindowSessionService`，不直接 `std::fs`）、窗口会话绑定、关闭/恢复、reveal/hide/toggle。
- 停靠区迁入 `keyide_ui::tool_windows::dock`：
  - `layout.rs`（默认布局应用/重建/尺寸计算，尺寸计算已在 keyide-ui）、`tool_windows.rs`、`dnd.rs`、`persistence.rs`、`locator.rs`、`skin/*`；
  - `panels.rs` 由 F-2 注册表/provider 替代；
  - 皮肤渲染全部走当前主题令牌/当前图标/字体快照。
- 壳层迁入 `keyide_ui::chrome`：
  - `title_bar.rs`/`title_bar/widgets.rs`：通用框架 + 产品工具栏 provider（F-3）；
  - `rail.rs`/`rail/drop.rs`：通用竖条 + 工具窗注册表；
  - `status_bar.rs`：通用状态栏宿主 + 状态栏内容 provider（项目/路径/VCS/任务/产品项）。
- 工作区迁入 `keyide_ui::workbench::ide_frame`：
  - `workspace.rs` 主窗视图/窗口会话/布局保存/焦点/DnD/弹层宿主迁入；`workspace_action_handlers.rs` 通用处理器迁入，产品处理器通过 `ActionHost` 注册；
  - `workspace_runtime.rs`/`workspace_session.rs`/`kernel.rs` 如仍未迁，通过 `UiHost`/`WindowHost` 组合根适配；F-8 再迁其本体。
- 测试：现有停靠/竖条/标题栏/状态栏/拖拽/持久化/多窗口恢复/多工程隔离/最小产品测试全部保持；新增 `WindowId` 隔离、布局真源唯一性、provider 缺失降级、旧 `WorkspaceHandle.tool_layout` 删除门禁。

### F-7：编辑器面板与 EditorSession 边界迁移

**目标**：`editor_session.rs`、`dock/editor.rs`、`dock/editor_popups.rs` 迁入 `keyide_ui::editor`（会话实现可放 `keyide_ui::editor::session`，面板放 `keyide_ui::panels::editor`）。

- `EditorSession`：
  - 根依赖改为 `LanguageHost`（PSI/LSP/高亮/诊断/导航/重命名）、`WindowHost`（VFS/工程/打开文件/通知）、`SettingsHost`/`schema`、`Host` 日志；
  - 文件类型图标/编辑器 tab 图标走 `current_file_icon`/文件类型 provider（消除 `rust` 特判字符串）；
  - 保留 `EditorAreaState`/`EditorTabbedContainer` 通用模型投影与现有行为。
- `dock/editor.rs`：
  - 迁 `keyide_ui::panels::editor::EditorPanel`，使用 `panel_service`/DTO 取 EditorSession 句柄（或 `WindowHost::editor_handle` 类型别名）；`editor_popups.rs` 迁 `keyide_ui::editor::popups`；
  - 编辑器动作/右键菜单走 `keyide_ui::actions`，不再引用根 `action::carrier`。
- 测试：现有编辑器标签/分屏/高亮/补全/诊断/重命名/断点/多窗口/几何像素测试全部保持；新增编辑器面板服务/无 Host 降级/文件图标 provider 测试。

### F-8：领域运行时与会话服务迁移（根包收敛）

**目标**：把根包通用运行时/会话服务迁入 `keyide_ui::host`/`keyide_ui::runtime`（GPUI 耦合）或 `keyide_platform`（纯领域服务），产品数据留产品包/插件。

- 依赖排序迁移：
  1. `debug_log.rs`、`dialogs.rs`、`i18n.rs` 薄化（平台日志/对话框/消息包）；
  2. `kernel.rs`、`window_sessions.rs`、`workspace_session.rs`、`workspace_runtime.rs`（含 `WindowHost` 实现、多窗口/恢复逻辑）；
  3. `file_tree.rs`、`index_runtime.rs`、`run.rs`、`debug/*`、`test_runtime/*`、`build_runtime.rs`、`project_import.rs`、`task_status.rs`、`notifications.rs`、`operations.rs`、`extension_host_runtime.rs`、`search_everywhere.rs`、`diff.rs`；
  4. 逐项替换根引用 `crate::theme/product/plugins/settings_schema/product_conventions` 为 `keyide_ui::host`/产品 provider/平台服务；
  5. 产品约定常量/默认适配器（`product_conventions`）已迁产品包；插件各自本地常量保持；
  6. 根 `src/` 只保留 `main.rs`、`app.rs`、`product.rs`、`plugins/mod.rs`（以及必要薄入口测试文件，最终删除）。
- 门禁：
  - 根包顶层白名单收紧为 `main.rs/app.rs/product.rs/plugins/`（测试文件允许在 `tests/`）；
  - 根包生产源码不得出现 `impl Render`/`impl BasePanel`/`impl Panel for` 等 UI 实现（边界测试扫描）；
  - `WorkspaceHandle.tool_layout`、`current_runtime/current_handle` 兼容镜像删除门禁；
  - 多窗口/多工程/重启恢复/最小产品测试全绿。

### F-9：语言基础设施分层

**目标**：通用语言框架与产品语言包解耦；解决生态词/资产边界。

- 通用层（`keyide-ui::language` 或 `keyide_platform::language`）：
  - `language/runtime.rs`、`router.rs`、`providers.rs` 中通用部分迁入；使用 `LanguageHost` 提供项目/编辑器/设置/VFS 能力；
  - LSP client/PSI 核心/高亮/诊断/导航契约继续留 `keyide-platform`（已有 PSI 核心与 LSP 模块）；补全通用 `LanguageService` provider 注册/回滚测试。
- 产品语言包（具体 Rust/C/C++/Markdown 语法/PSI provider/queries）：
  - 从根 `language/{psi,markdown_psi,syntax/tree_sitter}.rs` 及 queries 资产迁出；因含生态标识/`include_str!`/Tree-sitter 依赖，不能进入 `keyide-ui`/`keyide-platform`；按依赖评审决定落在：
    - 方案 A（推荐）：新增独立语言包核心 crate（例如 `keyide-language-pack-core`，仅依赖 `keyide-platform` + `keyide-ui` + 经评审的 tree-sitter 依赖；不受产品包依赖限制，需登记依赖边界测试与 `CONVENTIONS`）；产品包通过 EP/贡献挂载；
    - 方案 B：保留在根产品核心模块作为语言包实现，待依赖政策明确后再迁；
  - 无论哪种方案，`keyide-ui`/`keyide-platform` 保持无生态词/无资产；产品包不直接依赖 tree-sitter。
- 测试：现有 PSI/语法/高亮/注入/索引/语言包撤回/重命名/诊断/LSP 回退测试全部保持；新增语言 provider 边界/插件注册/回滚测试。

### F-10：剩余产品专属窗口/占位与最终根收口

**目标**：Database/Python/Rust 等产品占位 UI、剩余产品专属窗口迁产品包/插件；根包最终收敛。

- `keyide-product-idea`：
  - 为 `database`/`python-console`/`rust` 等工具窗提供产品专属占位/内容 provider（或产品面板工厂），平台插件只贡献描述符；占位文案/图标/行为由产品包提供；
  - 检查其余根产品专属模块（`workspace_policy.rs` 忽略目录、`settings_*` 产品文案、工具栏/状态栏产品项等）全部归产品包或产品核心；
- 根包：
  - 删除所有薄 re-export 兼容模块（`theme`/`vcs`/`terminal_runtime`/`dock/commit` 等）；
  - 根 `src/` 只留 `main.rs`、`app.rs`、`product.rs`、`plugins/mod.rs`；
  - `app.rs` 只做 bootstrap/组合根：创建 Application/GpuiRuntime、声明 EP、加载插件、安装 HostServices/产品 provider/插件工厂、打开启动窗口；
  - 边界测试升级：根包顶层文件/目录白名单精确断言、根包生产源码禁止 UI/运行时实现、产品/插件依赖边界、minimal 独立装配/启动/面板/设置/通知验证、`git grep -i` 旧品牌为零。
- 验收：全量门禁全绿；IDEA 默认外观/资产/布局/交互测试/截图基线不回退；minimal 独立测试全绿；文档/parity checklist 完成。

---

## 4. 测试与验证矩阵

| 层级 | 测试内容 | 触发切片 |
| --- | --- | --- |
| 平台契约 | Host DTO serde、DataKey/DataContext、Action/EP、ToolWindow/Settings/Editor 契约、provider 注册/回滚 | F-1..F-5 |
| keyide-ui 单元 | Host 默认/fake、多窗口上下文隔离、resolver 优先级、面板服务/数据信号、设置页 provider、动作目录 provider、主题/图标/字体快照 | F-1..F-7 |
| 产品包 | 产品数据/provider 安装、IDEA 品牌/主题/图标/语言包/设置页/动作目录、minimal 独立性 | F-3..F-10 |
| 插件 | Git/CMake/Terminal/GitHub/Platform 面板 UI/工厂/描述符/依赖边界 | F-2/F-6/F-10 |
| 根包集成 | 现有全部窗口/停靠/面板/设置/动作/编辑器/语言/VCS/CMake/通知/多窗口/恢复测试 | 全程 |
| 视觉/几何 | IDEA 标题栏/竖条/状态栏/面板头/停靠/设置窗/面板几何/像素/截图基线 | F-3/F-6/F-7 |
| 边界门禁 | `keyide-ui` 无产品/生态词、无资产/fs、Cargo 依赖方向、产品包只依赖 keyide-ui/platform、根包白名单/薄出口、minimal 独立、gpui 例外表 | 全程 |
| 性能 | 启动/插件装载/窗口首帧/工具窗懒创建/设置页搜索/动作更新会话 | F-6/F-8 |

**每片 DoD**：

1. `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿；
2. `cargo test --workspace` 全绿，测试总数不下降；新增测试覆盖新接口/边界/失败路径；
3. 既有 IDEA 外观/资产/几何/交互测试保持；
4. `keyide-ui` 边界测试全绿，新增边界门禁有注入违规自测；
5. 更新 `PLAN.md`、`CONVENTIONS.md`、计划 §10.1、parity checklist；代码/文档分开提交。

---

## 5. 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| Host 接口设计过宽/过细 | 变成新 monolith 或频繁改接口 | 按真实消费者逐片扩展；先落核心 DTO/traits，后续方法只在迁移文件需要时加；接口评审与测试同步 |
| 多窗口状态串线 | 窗口 A 的工程/布局/编辑器数据出现在窗口 B | 所有 Host API 显式带 Window/WindowId；禁止 `current_runtime/current_handle` 新调用；多窗口隔离测试贯穿 F-1/F-6/F-8 |
| 产品词/资产泄漏到 keyide-ui | 边界测试红、框架不可复用 | 产品数据/文案/icon key 在 F-3/F-4/F-5/F-10 外置；keyide-ui 只收 DTO/provider；边界测试每次跑 |
| 设置/动作迁移丢功能 | Apply/Reset/键位/菜单/命令面板行为回退 | 先迁壳与 provider，逐页迁移并保留既有测试；产品页测试迁产品包/保持根集成测试；每步全量测试 |
| 停靠布局双真源 | 拖拽/持久化/多窗口恢复错乱 | F-6 明确 `ToolWindowManagerImpl` 唯一真源，先迁移状态与持久化接口，再替换 `WorkspaceHandle.tool_layout`，删除旧路径并加门禁 |
| 语言包依赖政策冲突 | Tree-sitter/PSI provider 无处安放或破坏边界 | F-9 提前做依赖评审，优先独立语言包核心 crate + 边界登记；不把生态词/资产塞进 keyide-ui/platform |
| 测试迁移/路径变化 | 测试丢失或弱化 | 测试随实现迁到对应 crate 或在根保留集成测试；每片核对测试计数与断言；不删测试只改归属 |
| 大重构导致 IDEA 外观回退 | 违反外观冻结 | 先搬后改；每片跑几何/像素/截图基线；发现差异先修再合 |

---

## 6. 明确不做（非目标）

- 不引入 Swing/EDT/ReadWriteLock/旧新 UI 双路径；
- 不 fork/重写 gpui-kit 渲染引擎；
- 不为了“搬完”把产品字符串/资产塞进 `keyide-ui` 或放宽边界测试；
- 不新增产品包对 gpui-kit/gpui 的直接依赖；
- 不在本阶段做 UIF-8 AI/插件生态扩展（编辑器 inline edit/overlay、运行时声明式 UI 等），只保留接口扩展位；
- 不改变 IDEA 默认外观/资产/布局/交互；minimal 不依赖 IDEA 包。

---

## 7. 执行顺序总览

```text
F-0 审计基线
  → F-1 Host Services 核心 + ProductBrand
    → F-2 工具窗注册表/面板工厂反转
      → F-3 产品品牌/外观/渐变/工具栏/状态栏内容外置
        → F-4 ActionHost + 动作框架/目录迁移
        → F-5 SettingsHost + 设置壳/产品页面迁移
          → F-6 Dock/ToolWindow/Chrome/Workspace 迁移
            → F-7 EditorSession/EditorPanel 迁移
              → F-8 领域运行时/会话服务迁移
                → F-9 语言基础设施/语言包分层
                  → F-10 剩余产品占位 + 根包最终收口
```

> 每片完成后先提交代码、再提交文档；任何一片失败即回滚该片，不带半成品进入下一片。

---

## 8. 施工记录（F-6..F-10）

### 2026-12-20 F-6：停靠/工具窗/壳层/工作区宿主迁移（完成）

- **F-6.1（`d07e65a`）**：`crates/keyide-ui/src/tool_windows/dock/{layout_state,persistence}.rs`：
  - 工具窗口布局状态（`ToolWindowState`/`SavedToolWindowState`/`default_states`/`apply_move`/`restore_layout_for`/`rail_slots_for` 等）迁入通用层，`ToolWindowLayoutStore` 按显式 `HostWindowId` 隔离；`layout_from_area` 保留旧存档降级。
  - 持久化继续走平台 `SettingsStore`（`dock-layout`/`tool-window-layout`，`LAYOUT_VERSION=2`，损坏/旧版/缺省分流，原子写测试随迁）；`keyide-ui` 无 `std::fs`。
  - 根 `WorkspaceHandle.tool_layout`/`set_tool_layout` 删除，改为 `host_window_id` 标记（`register_window`/`acquire_runtime_for_window` 写入），`layout_window_id` 显式解析到布局真源；根 `dock/{tool_windows,persistence}.rs` 变薄 re-export（门禁登记）。
- **F-6.2（`c8223ed`）**：`keyide_ui::tool_windows::dock::{dnd,locator,layout,skin,panels}` 承接拖拽落点/预览/反馈、面板实时身份 `reveal/hide/focus`、默认布局应用/重建、`KeyideDock` 皮肤与面板头（单面板标题、多内容 chip、更多/隐藏、底线条件）、面板工厂解析与 `PanelFactoryInvoker` 多窗口上下文注入；`keyide_ui::design` 补 `button_icon_token`/`blend_colors_in_rgb` 与 `current_{header,editor,tree,drag,vcs}` 快照访问器。根 `dock/{dnd,layout,locator,skin}.rs` 与子文件删除/薄化；根 `dock/panels.rs` 只保留编辑区工厂（F-7）与解析器/注入装配。
- **F-6.3（`7b7e0ad`）**：`keyide_ui::chrome::{title_bar,rail,status_bar}` 承接标题栏三态/控件、左右竖条（含 drop 预览）、状态栏；`StatusBarHost` 显式按 `HostWindowId` 注入应用/工程、左侧面包屑/分支与活动任务区（取消回调），缺失宿主回退中性默认名/产品项；根 `RootStatusBarHost` 适配 `WorkspaceSession` 与 `TaskService`。根 `src/chrome/*` 变薄并有独立测试模块。
- **F-6.4（`52e465d`）**：`keyide_ui::workbench::ide_frame` 承接 `Workspace`（`DockArea` 构建/皮肤/底栏跨侧 opt-in、布局存档安装与旧版确认框、500ms 保存防抖、退出刷盘、窗口会话几何/激活/切换工程回调、`DialogRuntime`、`ExpandedMenu`/`SettingsEntryMenu`/`Palette`、动作弹层与菜单锚点）。`FrameHost` 提供显式 `HostWindowId` 的会话/标题/运行态/状态目录/动作/对话框注入；通用工具窗/菜单/插件动作/命令面板处理器内聚到 frame，产品领域动作经 `FrameAction` 交组合根。根 `src/workspace.rs` 变薄 re-export，`src/workspace_action_handlers.rs` 删除，逻辑进入 `src/host.rs::RootFrameHost`；根 `RootUiHost` 等仍为 F-8 过渡适配。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets`、`cargo test --workspace` 全绿；**根包 348 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 141 = 976 passed**（5 ignored，0 failed）。新增 `keyide_ui` 布局/DnD/落点/边框几何测试；既有标题栏三态/竖条/状态栏/拖拽/持久化/多窗口恢复/最小产品测试保持。
- **偏差/下片入口**：`src/dock/panels.rs` 仍保留编辑区过渡工厂与 `gpui_kit` 面板句柄桥（F-7 删除）；根 `src/dock/editor*.rs`、`src/editor_session.rs` 与领域运行时仍留根包；F-7 从 EditorSession/EditorPanel/editor_popups 边界迁移开始。

### 2026-12-20 F-7：EditorSession / EditorPanel / editor_popups 边界迁移（完成）

- **F-7.1（`48c9594`）**：平台新增 `language::text`（UTF-8 字节偏移 ↔ UTF-16 `LineColumn` ↔ 标量列、语法预算常量与判定）、`language::edits`（`apply_text_edits` 校验/冲突/caret 映射，测试随迁）、`language::router`（`LanguageFeatureRouter`/`FeatureSource`/`LanguageFeature`/`Routed`/诊断合并，测试随迁）；根 `src/language/{mod,edits,router,highlighter}.rs` 仅保留薄 re-export 与产品测试。
- **F-7.2（`f1d71e0`）**：`keyide_ui::editor::highlighter` 承接 `PlatformHighlighter`/`install`/`editor_diagnostics`（UTF-16→标量列，使用 gpui-kit `Position`，不直依赖 lsp_types）；根高亮器测试拆到 `src/language/highlighter/tests.rs`。
- **F-7.3（`38b27b3`）**：`keyide_ui::editor::session` 承接 `EditorSession`/`EditorTab`/`SignatureHelpView`/`RenamePromptView`；新增 `EditorHost`（初始工程、语言服务启动、LSP/PSI provider 安装、语言激活、通知/去重、结构化日志）与 `install_editor_host`，缺失宿主时中性降级。`new_with_project(&Project)` 显式绑定窗口工程，删除 `WorkspaceHandle` 字段与未读的 `LanguageRuntime` 字段；工程切换仍 `rebind_project` 重绑 DocumentService/SyntaxRegistry/PSI；根 `host.rs::RootEditorHost` 注入产品语言运行时与 provider；根 `src/editor_session.rs` 变薄 re-export，原测试迁 `src/editor_session/tests.rs`。
- **F-7.4（`0e633ff`）**：`keyide_ui::editor::popups` 承接重命名/参数信息锚定浮层（主题令牌取 `current_settings`）；`keyide_ui::panels::editor` 承接 `EditorPanel`、`editor_contribution`/`editor_factory`/`install_factory_resolver`，新增 `EditorPanelHost`（会话、断点 `grouped` 数据与观察回调、文件图标字节/颜色）；上下文菜单走通用 `actions::carrier::populate_native_menu(CommandPlace::EditorPopup)`；根 `dock/{editor,editor_popups,panels}.rs` 变薄 re-export，测试保留根集成；`dock/panels.rs` 仅保留窗口上下文工厂注入薄适配，纳入薄出口门禁。
- **验证**：全量门禁全绿；**根包 337 + 平台 419（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 145 = 979 passed**（5 ignored，0 failed）。新增平台文本/编辑测试 2 项与编辑器诊断转换测试 1 项；既有编辑会话/补全/悬停/签名/重命名/断点/多窗口/PSI 回退/图标/几何测试保持。
- **偏差/下片入口**：`src/language/{runtime,providers}.rs` 仍留根包作为产品语言运行时/LSP provider 适配（F-9 继续拆通用/语言包）；`src/host.rs` 与领域运行时（`kernel`/`file_tree`/`run`/`debug`/`test_runtime`/`project_import`/`extension_host_runtime` 等）仍留根包，下一棒 F-8。

### 2026-12-20 F-8：领域运行时与会话服务迁移（进行中）

- **F-8.1（`3de077d`）**：
  - `keyide_ui::runtime::index`（`IndexRuntime`/`INDEX_SYNC_DEBOUNCE`）：订阅 `IndexService::event_stream`，失效事件按 120ms 防抖合并 `flush`，工程切换取消旧事件/防抖任务并重新订阅；`open_project` 无根时清空运行时。
  - `keyide_ui::runtime::task_status`（`TaskStatusRuntime`）：消费 `TaskService::event_stream` 生成活动任务快照，取消入口经 `TaskService::cancel`；构造改用 `host::host_application(cx)`，不再直接引用根 `kernel`。
  - `keyide_ui::runtime::run`（`RunRuntime`/`RunStatus`/`RUN_CONFIGURATIONS_KEY`）：工程运行配置加载/持久化/活动配置切换/真实进程启动与事件任务/停止与强杀/控制台/外部任务读写/测试结果摘要；测试辅助入口改为稳定公开方法（`stop_requested`/`set_stop_requested_for_test`/`test_begin_run`/`test_process_event`），日志经 `host_services` 输出；根 `src/run/tests.rs` 与 `test_runtime` 集成保持。
  - 根 `src/{index_runtime,task_status,run}.rs` 变薄 re-export（纳入 `MIGRATED_THIN_ROOT_FILES`）；根测试拆到 `src/index_runtime/tests.rs`、`src/task_status/tests.rs`、`src/run/tests.rs` 并保留原断言。
- **F-8.2（`f254d3c`）**：
  - `keyide_ui::host`：`install_application`/`current_application` 保存应用级 `Application` 服务句柄；`host_application` 优先 Host 实现后回退该全局；新增 `log_warn`/`log_error`（宿主缺失退回 `Application` 日志）。`UiHost` 根实现改读该全局，不再依赖根 `kernel` 全局。
  - `keyide_ui::runtime::window`：显式窗口运行时单一真源（`WindowHandle` + 类型擦除 `WindowRuntimeRegistry`）：按 `AnyWindowHandle`/`HostWindowId` 严格查询，`active_runtime`/`primary_runtime` 仅作为明确的活动/主运行时入口；支持待开窗口队列、窗口关闭清理、`with_active_window` 作用域；根包 `current_runtime`/`current_handle`/`install_compat`/`with_window_compat`/`WorkspaceHandle.tool_layout` 全部删除。
  - `keyide_ui::runtime::window_sessions`：窗口会话几何/尺寸夹取/绑定/活动标记/工程重绑/持久化/活动工程根解析迁入通用层；根 `src/window_sessions.rs`、`src/kernel.rs` 删除。
  - 领域运行时迁入 `keyide_ui::runtime::{build,debug,file_tree,project_import,test_runtime,extension_host,language,vcs,workspace}`：`WorkspaceSession`/`WorkspaceRuntime`（含 `bind_project` 与多实体会话构造）落在通用层，产品语言包/调试默认适配器经 `WorkspaceRuntimeOptions`/`LanguageRuntimeOptions`/`DebugRuntime::with_default_adapter` 注入（C/C++ 编译数据库参数策略留在根产品适配 `language/runtime.rs::apply_compile_commands_dir`/`product_options`）；`extension_host` 的工作区扫描改走平台 `LocalFileSystem` + `WorkspaceScanPolicy` 服务（无 `std::fs`、无生态目录硬编码）；`LanguageRuntime` 去掉句柄字段存储当前工程、`std::fs::canonicalize` 改词法归一化、产品 `clientInfo`/编译数据库产物 key 注入。
  - `keyide_platform::debug_log`、`keyide_platform::diff::WorkspaceContentSource`；`keyide_ui::search`、`keyide_ui::notifications::toast`、`keyide_ui::dialogs::pending`（确认/取消回调表 + 2 项单测）；`keyide_plugin_git::vcs` 薄 re-export 通用 `keyide_ui::runtime::vcs`。
  - 根 `src/{debug_log,dialogs,kernel,window_sessions}.rs` 删除；`build_runtime.rs`/`debug/mod.rs`/`diff.rs`/`extension_host_runtime.rs`/`file_tree.rs`/`language/runtime.rs`/`notifications.rs`/`project_import.rs`/`search_everywhere.rs` 变薄并纳入 `MIGRATED_THIN_ROOT_FILES`；`workspace_session.rs`/`workspace_runtime.rs` 仅作组合根与面板数据服务装配；新增边界门禁 `root_crate_has_no_legacy_window_compat_mirror`。
  - 验证：全量门禁全绿；**根包 331 + 平台 422（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = 981 passed**（5 ignored，0 failed）。新增键窗口注册表隔离/关闭/待开队列 2 项、对话框确认回调 2 项、旧兼容镜像删除门禁 1 项；`debug_log` 3 项测试随迁平台；其余既有测试全部保留。
- **F-9（`4ee58a7`，完成）**：
  - 新增独立核心语言包 crate `crates/keyide-language-pack-core`：`syntax/`（Rust/C/C++ Tree-sitter grammar/query/折叠/大纲/`builtin_syntax_contributions`）、`psi.rs`（Tree-sitter PSI provider、Stub/LightStubBuilder、`psi/queries/{rust,c,cpp}.locals.scm`）、`markdown_psi.rs`（CommonMark 围栏标题扫描/注入/大纲折叠）、`providers.rs`（gpui-kit LSP provider seam；经 `keyide_ui::kit` 使用 gpui-kit，不直接依赖 `gpui-kit` 于生产依赖；仅 dev-dep 测试宏）。
  - 语言包核心装配 API：`contribution_batch`/`install_contributions`/`install_registries` 接收由 `keyide-product-idea::language_pack` 注入的文件类型/语言描述；owner `core` 可回滚/重装并登记内置插件目录；产品包不依赖 tree-sitter；根 `language_pack.rs` 仅做产品数据注入薄装配。
  - 通用层：`keyide_ui::language` 承接语言/文件类型注册表查询、路径描述符与初始语法快照（语法引擎不可用/失败降级空快照并告警）；根 `src/language/{psi,markdown_psi,providers,edits}.rs`、`src/language/syntax/`、`src/language/psi/queries/` 删除；`src/language/{mod,highlighter,router,runtime}.rs` 与 `language_pack.rs` 薄化。
  - 边界：`keyide-platform::boundary_tests::language_pack_core_crate_respects_boundary_and_generic_crates_have_no_assets` 校验新 crate 依赖白名单/禁用根包与产品包/gpui 直接引用/查询资产仅 `psi/queries/`/根旧路径不回流；平台与 `keyide-ui` 生产源码无 `include_str!`/`include_bytes!` 资产泄漏。根 Cargo 移除 tree-sitter/lsp-types/anyhow/futures 依赖。
  - 验证：全量门禁全绿；**根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = 983 passed**（5 ignored，0 failed）；新增核心语言包回滚/重装 1 项与语言包边界门禁 1 项；既有 PSI/语法/Markdown 注入/LSP 回退/索引/重命名/语言包测试随迁移全部保留。
- **F-10.1（`a3d1f24`，部分完成/进行中）**：
  - 产品占位：`keyide_product_idea::placeholders`（`database`/`python-console`/`rust` 描述符文案/图标与占位面板工厂；`install(application)` 由组合根在插件装载后注册，`PLACEHOLDER_PLUGIN_ID = "idea.placeholders"`）；`PlatformPlugin` 移除三项产品占位描述符，删除插件侧重复图标资产；`plugins::register_panel_factories` 按 IDEA 产品注册占位工厂；`full_registry` 测试夹具同步安装产品占位，面板归属测试更新为 `idea.placeholders`；新增 `product_placeholders_keep_idea_copy_icons_and_right_rail_orders` 单测。
  - 面板投影服务：`keyide_ui::panels::{console_service,targets_service,editor_services,debug_service}` 承接控制台/目标/Problems-Structure/Debug 数据投影服务（根文件删除、`workspace_session.rs` 薄装配；目标面板未生成编译数据库提示改中性文案，符合 keyide-ui 无生态词边界）；`keyide_product_idea::tree_panel` 承接项目树图标键/颜色/文件图标投影与测试辅助，根 `tree_panel_service.rs` 删除，`dock/tree.rs` 与 `host.rs` 直接引用产品包。
  - 设置入口菜单：产品菜单项/路由迁 `keyide_product_idea::settings_entry_menu`（根 `src/settings_entry_menu/mod.rs` 薄 re-export + 测试，删除未被编译的旧 `view.rs`）；`keyide-ui` 薄出口清单登记 `settings_entry_menu/mod.rs`。
  - 测试：根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **984 passed**（5 ignored，0 failed）。
  - **F-10 剩余（未完成，下一唯一入口）**：根 `src/` 最终收口尚未完成——`host.rs`、`appearance.rs`、`i18n.rs`、`theme/`、`workspace_policy.rs`、`settings_schema.rs`、`product_conventions.rs`、`settings_pages.rs`、`local_history.rs`、`language_pack.rs`、`language/{mod,runtime}.rs` 等产品/组合适配以及 `action/`、`dock/`、`chrome/`、`settings/` 与薄 re-export/集成测试入口仍在根包，需要继续迁产品包/通用层并把根 `src/` 顶层白名单最终收紧到 `main.rs`/`app.rs`/`product.rs`/`plugins/`、边界测试升级最终断言；阶段 B 暂不启动。
### 2026-12-20 F-10.2：根包最终收口与最终白名单门禁（完成，`6f7af1e`）

- **最终目录**：`src/` 顶层精确为 `main.rs`、`app.rs`、`product.rs`、`plugins/`（生产组合根）与 `tests/`（仅测试目录）；`main.rs` 中生产模块仅 `app`/`plugins`/`product`，测试模块全部由 `#[cfg(test)] #[path = "tests/..."]` 声明；边界门禁 `root_crate_source_stays_within_final_whitelist` 精确断言顶层集合、旧路径禁回流（`MIGRATED_ROOT_PATHS`）、`main.rs` 生产/测试声明扫描（含注入自测），且根生产源码不得出现 `impl Render`/`impl BasePanel`/`impl Panel for`/`impl FrameHost for`/`std::fs`。
- **产品适配迁入 `keyide-product-idea`**：新增 `appearance`（产品外观宿主注入 + `sync_overlay_offsets`）、`i18n`（`install`/`tr`）、`language`（`language_client_info`/`apply_compile_commands_dir`/`product_options`）、`runtime_options`（`workspace_runtime_options`）、`settings_schema`（`register`）、`workspace_policy`（产品忽略目录与 `install`）；`local_history::open` 承接窗口/活动工作区上下文适配；`tree_panel::file_color_for_path` 承接源文件图标着色；`theme::health_check` 承接通用主题/图标桥健康检查。产品包正式依赖仍仅 `keyide-ui` + `keyide-platform`（不直接依赖 gpui-kit/gpui）。
- **通用层承接 `keyide-ui`**：新增 `host::ProductHooks`/`product_hooks`/`open_local_history` 产品钩子（运行时选项经 `runtime::workspace::install_runtime_options_provider`、面板服务安装/设置入口菜单/插件面板工厂登记/本地历史打开/健康检查/工作台配置由产品安装阶段注入）；`host::root` 承接原根 `host.rs` 的 `RootUiHost`/`RootWindowHost`/`RootStatusBarHost`/`RootSettingsHost`/`RootActionHost`/`RootFrameHost`/`RootEditorPanelHost` 通用实现（编辑器宿主默认实现升级为等价行为：语言激活、语言服务启动、LSP/PSI provider 钩子、去重通知与结构化日志）；`runtime::workspace` 新增 `create_runtime_for_product`/`install_services` 及窗口运行时查询/登记/切换/销毁包装；`setup::{declare_core_extensions,finish_install,ProductExtensionData,install_workbench_config,current_workbench_config}` 承接扩展点声明、产品声明式贡献登记与启动终装（含默认布局 profile 登记、面板宿主回调、动作/键位表、欢迎屏校验、Extension Host 启动）；`design::FileIconColorProvider` 与 `editor::session::install_language_provider_hooks` 提供产品注入点；`workbench::ide_frame` 导出 `MIN_WORKSPACE_WIDTH/HEIGHT`。
- **语言包钩子**：`keyide-language-pack-core::install_ui_provider_hooks` 把 LSP/PSI 编辑器 provider 安装函数注册到通用编辑器宿主；根 `app.rs` bootstrap 直接调用核心语言包 `install_registries`（产品描述数据来自 `keyide_product_idea::language_pack`）并安装钩子。
- **根组合根**：`app.rs` 仅保留 bootstrap/launch/恢复打开窗口/测试入口/诊断包/窗口选项（`init` 系列在 `#[cfg(test)]`）；`product.rs` 保留产品选择与描述符（新增 `extension_data` 与产品钩子安装）；`plugins/` 保留插件组合表、按产品表注册面板工厂与插件 crate re-export（插件实现仍在独立 crate）。原根测试模块整体归位 `src/tests/` 并在 `main.rs` 以 `#[cfg(test)]` 模块声明，`tests/` 内保留测试夹具/shims 使全部既有断言不变。
- **边界更新**：`keyide-platform::boundary_tests` 产品静态插件边界同步语言包产品数据单元位置（`crates/keyide-product-idea/src/language_pack.rs` + `crates/keyide-language-pack-core/src/lib.rs`）；`keyide-ui` 新增 `product_hooks_install_override_and_missing_degrades`、`workbench_config_installs_and_reads_back` 两项测试。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets`、`cargo test --workspace` 全绿；**根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 152 = 986 passed**（5 ignored，0 failed）；既有 IDEA 外观/资产/几何/交互/设置/动作/编辑/PSI/多窗口/最小产品测试全部保持。
- 阶段 A（F-10）收口完成；下一入口为阶段 B 总账 `docs/2026-12-20-idea-community-ui-parity-ledger.md` 第一条未开始 P0：`IDEA-THM-04` → `IDEA-SHELL-01`。

- **检查点（2026-12-20）**：阶段 A F-10.2 代码（`6f7af1e`）与文档已提交；工作区干净；下一入口阶段 B 总账 `IDEA-THM-04` → `IDEA-SHELL-01`。
