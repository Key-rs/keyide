//! `keyide-ui` 面向产品包、插件与组合根的唯一公开门面（架构解耦 Phase 3）。
//!
//! 外部消费方统一使用 `keyide_ui::api::*`；后续可逐步把 `keyide-ui` 内部模块收窄为
//! `pub(crate)`，而不必逐个迁移调用方。`gpui_ext` 属于内部直接 `gpui` 例外层，不对外暴露。

pub use crate::actions;
pub use crate::chrome;
pub use crate::components;
pub use crate::context;
pub use crate::data;
pub use crate::design;
pub use crate::dialogs;
pub use crate::editor;
pub use crate::host;
pub use crate::i18n;
pub use crate::kit;
pub use crate::language;
pub use crate::notifications;
pub use crate::panels;
pub use crate::popups;
pub use crate::runtime;
pub use crate::search;
pub use crate::settings;
pub use crate::setup;
pub use crate::status_bar;
pub use crate::terminal;
pub use crate::tool_windows;
pub use crate::welcome;
pub use crate::workbench;
