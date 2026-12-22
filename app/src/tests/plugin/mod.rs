//! 工具窗口扩展组合根薄出口（F-2）：实现已迁入 `keyide_ui::api::tool_windows::registry`。
//! 插件只贡献平台中性的 `ToolWindowDescriptor`；面板工厂由插件注册表/产品解析器/通用默认工厂解析。

#[allow(unused_imports)] // 根包过渡期薄出口（测试与 F-10 前兼容）
pub use keyide_ui::api::panels::{PanelFactory, PanelFacts, PanelName};
#[allow(unused_imports)] // 根包过渡期薄出口（测试与 F-10 前兼容）
pub use keyide_ui::api::tool_windows::registry::{
    Registry, TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowContribution, ToolWindowDescriptor,
    ToolWindowExtensions, contribute_tool_window, declare_extensions,
};
