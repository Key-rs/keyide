//! UI 公共 API（UIF-0 骨架；无 gpui-kit/gpui 类型）。
//!
//! 对应 IntelliJ `core-ui` / `editor-ui-api` / `platform-api` / `ide-core` 的 UI 公共契约。
//! 本模块只放中性类型、描述符、扩展点与 trait；返回视图/组件、依赖 gpui-kit 实体/窗口的
//! trait 与实现放 `keyide-ui`（`gpui` 仅 `keyide-ui::gpui_ext` 已登记例外）。
//!
//! 目标子模块（按 UIF-1..UIF-6 逐步落地，当前仅文档骨架）：
//! - `data`：`DataKey<T>` / `DataContext` / `DataProvider` / `UiDataProvider` / `DataSink` /
//!   `DataSnapshot` / `UiDataRule`；
//! - `action`：`AnAction` / `ActionGroup` / `Presentation` / `ActionManager` / `ActionToolbar` /
//!   `ActionPopupMenu` / `ActionPlaces` / `ActionPromoter` / `ActionUpdateThread`；
//! - `toolwindow`：`ToolWindowEP` / `LayoutProfileDescriptor` / `LayoutApplyMode` / 布局与状态 DTO /
//!   `ToolWindowManager` 服务契约；
//! - `settings`：`ConfigurableEP` / `ConfigurableGroup` / `SearchableConfigurable` /
//!   `SettingsPageDescriptor` / `SettingsEditor` 描述符 / `search.optionContributor` EP；
//! - `editor`：`FileEditorProviderDescriptor` / `EditorNotificationProviderDescriptor` /
//!   `EditorAreaState` / `EditorTabState` / `EditorColorsScheme` 元数据；
//! - `dialog`：`DialogRequest` / `DialogPanel` 数据契约 / `ValidationInfo` / `Modality` 描述；
//! - `status_bar` / `notification` / `welcome`：既有 EP/描述符扩展；
//! - `theme`：`ThemeTokenMetadata` / `IconDescriptor` / `IconSource` / `ThemePackage` 元数据。
//!
//! 可执行边界门禁：`crates/keyide-platform/src/boundary_tests.rs` 与
//! `crates/keyide-ui/src/boundary_tests.rs`。

pub mod action;
pub mod data;
pub mod dialog;
pub mod editor;
pub mod host;
pub mod notifications;
pub mod settings;
pub mod status_bar;
pub mod theme;
pub mod toolwindow;
pub mod welcome;
