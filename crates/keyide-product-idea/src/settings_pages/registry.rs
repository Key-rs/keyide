//! 新设置页统一注册表：每页以 `SettingsPageModule` 接入，`IdeaSettingsPages` 遍历分发
//! 脏态/输入框/校验/Apply 更新/保存/放弃/渲染/设置事件，避免继续在 `mod.rs` 堆叠逐页分支。
//!
//! Phase 4b 起 trait 与 `PageInitContext` 定义在 `keyide_ui::api::settings::ui::page_module`，
//! 产品包只提供宿主类型 `IdeaSettingsPages`，不再私有复制契约。

pub(super) use keyide_ui::api::settings::ui::{PageInitContext, SettingsPageModule};
