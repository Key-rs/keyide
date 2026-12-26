//! 测试辅助：读取当前应用的平台 i18n 文案。

use gpui_kit::{App, SharedString};

#[allow(dead_code)]
pub fn tr(cx: &App, key: &str) -> SharedString {
    keyide_ui::api::host::current_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}
