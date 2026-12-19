//! 工具窗口框架实现（UIF-3）：`ToolWindowManagerImpl` / `ToolWindowFactory` /
//! `ContentManager` / 布局 profile 服务 / Stripe/Pane/Header/DnD 模型。

pub mod chrome;
pub mod dock;
pub mod layout;
pub mod manager;
pub mod registry;

pub use chrome::{
    ContentLayout, Stripe, StripeButton, StripeSide, ToolWindowDragHelper, ToolWindowDropArea,
    ToolWindowHeader, ToolWindowPane, ToolWindowPaneNewButtonManager, ToolWindowStripeManager,
};
pub use layout::{
    LayoutApplyOutcome, LayoutStorage, ProjectFrameToolWindowLayout,
    ToolWindowDefaultLayoutManager, ToolWindowLayoutProfileService,
};
pub use manager::{
    ToolWindowContent, ToolWindowEvent, ToolWindowFactory, ToolWindowManagerImpl,
    ToolWindowSubscription,
};
pub use registry::{
    Registry, TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowContribution, ToolWindowDescriptor,
    ToolWindowExtensions, contribute_tool_window, declare_extensions,
    install_panel_factory_resolver, resolve_panel_factory,
};
