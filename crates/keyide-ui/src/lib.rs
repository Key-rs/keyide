//! keyide UI 平台适配层（INF-P1.5c）。
//!
//! 本 crate 依赖 `keyide-platform` 与 GPUI，承载与具体产品外观无关的通用 UI 适配器：
//! - [`runtime`]：把 GPUI 后台/前台/专用线程执行器包装为平台中性 `Runtime`，并提供
//!   产品侧 GPUI 任务便捷扩展（保持 `&App`/`&mut App` 体验）；
//! - [`dialogs::DialogRuntime`]：消费平台 [`keyide_platform::dialogs::DialogService`] 的事件流，
//!   把排队请求交给 GPUI 宿主的 AlertDialog 呈现并回写响应；
//! - [`notifications::NotificationRuntime`]：消费平台通知事件流，供通知中心与测试查询。
//!
//! 产品主题/外观令牌、停靠布局、设置窗口与面板工厂仍在根包 `keyide` 中。

pub mod dialogs;
pub mod notifications;
pub mod runtime;
