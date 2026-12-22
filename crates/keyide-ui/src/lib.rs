//! keyide UI 框架层（UIF-0 起按 IntelliJ Platform UI 架构重建）。
//!
//! 本 crate 依赖 `keyide-platform` 与 gpui-kit，承载与具体产品外观无关的通用 UI 框架实现：
//! - [`runtime`]：把 gpui-kit 后台/前台/专用线程执行器包装为平台中性 `Runtime`，并提供
//!   产品侧 gpui-kit 任务便捷扩展（保持 `&App`/`&mut App` 体验）；
//! - [`dialogs::DialogRuntime`]：消费平台 [`keyide_platform::dialogs::DialogService`] 的事件流，
//!   把排队请求交给 gpui-kit 宿主的 AlertDialog 呈现并回写响应；
//! - [`notifications::NotificationRuntime`]：消费平台通知事件流，供通知中心与测试查询；
//! - [`gpui_ext`]：唯一允许直接使用 `gpui` 的隔离适配层（默认空，每个例外须登记计划 §10.2）。
//!
//! 模块骨架（UIF-1 已落地 `data`/`context`/`actions`；UIF-2 已落地 `design`/`components`/`dialogs`/`popups`；UIF-3 已落地 `workbench`/`tool_windows`；UIF-4 已落地 `editor`；UIF-5 已落地 `settings`；UIF-6 已落地 `notifications`/`status_bar`/`welcome`/`panels`；UIF-7 起 `kit` 作为产品包唯一 gpui-kit 公开 API 出口）：
//! - `data/`：DataContext 实现、UiDataProvider 链、UiDataRule 应用（UIF-1）；
//! - `context/`：UiContext 快照与组装（UIF-1）；
//! - `actions/`：ActionManager/Presentation/更新会话/工具栏/弹出菜单/菜单模型与载体（UIF-1）；
//! - `workbench/`：WorkbenchConfig/Workbench/WindowManager/IdeFrame/ProjectFrameHelper/IdeRootPane/
//!   IdeGlassPane/ContentLayout（UIF-3 基础已落地）；
//! - `tool_windows/`：ToolWindowManagerImpl/ToolWindowFactory/Content/ToolWindowLayoutProfileService/
//!   ProjectFrameToolWindowLayout/Stripe/Pane/Header/DnD 模型（UIF-3 基础已落地）；
//! - `editor/`：FileEditorManagerImpl/FileEditor/TextEditor/FileEditorProvider/EditorNotificationProvider/
//!   EditorTabbedContainer/EditorTabs/EditorWindow/EditorsSplitters/Editor/EditorEx/EditorFactory/各 Model/
//!   事件/动作/高亮器（UIF-4 基础已落地）；
//! - `settings/`：SettingsCatalog/Configurable/SchemaConfigurable/OptionsEditorContext/
//!   SettingsSession/SettingsDialog/SettingsNonModalDialog/Factory/ShowSettingsUtil/SettingsEditor
//!   （UIF-5 基础已落地）；
//! - `dialogs/`、`popups/`：DialogWrapper/DialogPanel/DialogValidation/Messages、JBPopupFactory/
//!   ListPopup/PopupChooserBuilder/Balloon（UIF-2 基础已落地）；
//! - `notifications/`、`status_bar/`、`welcome/`：通知中心/气泡/分组注册表、状态栏宿主/widget 管理/持久化、
//!   欢迎屏 provider/onboarding（UIF-6 基础已落地）；
//! - `panels/`：通用面板描述符/注册表/状态模型（UIF-6 基础已落地）；
//! - `design/`：UITheme/LafManager/UiColor/UiMetrics/CurrentTheme/IconLoader/AllIcons（UIF-2 已落地）；
//! - `components/`：对应 `JB*` 组件、FormBuilder/UI DSL、ComponentValidator（UIF-2 已落地）。
//!
//! 产品主题/外观令牌、停靠布局、设置窗口与面板工厂在 UIF-7 前仍留在根包 `keyide`，随后迁入
//! `keyide-product-idea`；本 crate 不出现产品/生态名称、产品资产或 `std::fs`。
//!
//! 工具链铁律（计划 §0.3）：默认只用 gpui-kit；直接 `gpui` 仅允许 `gpui_ext/` 已登记例外。
//! 可执行边界门禁见 [`boundary_tests`]。

/// 产品包统一通过 `keyide_ui::api::kit` 使用 gpui-kit 公开 API（视图/窗口/实体/组件类型）；
/// `keyide-product-*` 不得在 Cargo.toml 直接依赖 `gpui-kit`/`gpui`，也不得直接 `use gpui_kit::`。
pub(crate) use gpui_kit as kit;

pub(crate) mod actions;
pub mod api;
pub(crate) mod chrome;
pub(crate) mod components;
pub(crate) mod context;
pub(crate) mod data;
pub(crate) mod design;
pub(crate) mod dialogs;
pub(crate) mod editor;
pub(crate) mod gpui_ext;
pub(crate) mod host;
pub(crate) mod i18n;
pub(crate) mod language;
pub(crate) mod notifications;
pub(crate) mod panels;
pub(crate) mod popups;
pub(crate) mod runtime;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod status_bar;
pub(crate) mod terminal;
pub(crate) mod tool_windows;
pub(crate) mod welcome;
pub(crate) mod workbench;

#[cfg(test)]
mod boundary_tests;
