//! 通用 UI 模型层（Phase 5 物理拆分）：不依赖 GPUI/渲染的 UI 数据上下文、
//! i18n NLS、状态栏/欢迎屏模型；只依赖 `keyide-platform` 的中性契约。

pub mod context;
pub mod data;
pub mod i18n;
pub mod status_bar;
pub mod welcome;
