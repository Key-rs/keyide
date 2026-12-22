//! `keyide-ui` 面向产品包、插件与组合根的唯一公开门面（架构解耦 Phase 3）。
//!
//! 外部消费方统一使用 `keyide_ui::api::*`；`keyide-ui` 内部顶层模块均为 crate 私有，
//! `gpui_ext` 属于内部直接 `gpui` 例外层，不对外暴露。

pub use gpui_kit as kit;

/// Action 系统公开契约。
pub mod actions {
    pub use crate::actions::*;
}

/// 窗口 Chrome（标题栏/状态栏等）公开契约。
pub mod chrome {
    pub use crate::chrome::*;
}

/// 通用组件公开契约。
pub mod components {
    pub use crate::components::*;
}

/// UI 上下文公开契约。
pub mod context {
    pub use crate::context::*;
}

/// UI 数据上下文公开契约。
pub mod data {
    pub use crate::data::*;
}

/// 设计令牌/主题/图标公开契约。
pub mod design {
    pub use crate::design::*;
}

/// 对话框公开契约。
pub mod dialogs {
    pub use crate::dialogs::*;
}

/// 编辑器外壳与会话公开契约。
pub mod editor {
    pub use crate::editor::*;
}

/// 宿主服务公开契约。
pub mod host {
    pub use crate::host::*;
}

/// 国际化公开契约。
pub mod i18n {
    pub use crate::i18n::*;
}

/// 语言服务 UI 适配公开契约。
pub mod language {
    pub use crate::language::*;
}

/// 通知运行时公开契约。
pub mod notifications {
    pub use crate::notifications::*;
}

/// 面板注册与运行时服务公开契约。
pub mod panels {
    pub use crate::panels::*;
}

/// 弹层公开契约。
pub mod popups {
    pub use crate::popups::*;
}

/// 每窗口运行时与组合根公开契约。
pub mod runtime {
    pub use crate::runtime::*;
}

/// 搜索 UI 公开契约。
pub mod search {
    pub use crate::search::*;
}

/// 设置窗口公开契约。
pub mod settings {
    pub use crate::settings::*;
}

/// 启动装配公开契约。
pub mod setup {
    pub use crate::setup::*;
}

/// 状态栏公开契约。
pub mod status_bar {
    pub use crate::status_bar::*;
}

/// 终端运行时公开契约。
pub mod terminal {
    pub use crate::terminal::*;
}

/// 工具窗公开契约。
pub mod tool_windows {
    pub use crate::tool_windows::*;
}

/// 欢迎页公开契约。
pub mod welcome {
    pub use crate::welcome::*;
}

/// 工作台与 IDE 框架公开契约。
pub mod workbench {
    pub use crate::workbench::*;
}
