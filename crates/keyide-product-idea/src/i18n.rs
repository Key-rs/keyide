//! 产品侧 i18n 装配：把内置 zh-CN/en-US 消息包合并进平台 `I18nService` 并纳入 EP 贡献。

use keyide_platform::Application;
use keyide_platform::i18n::I18N_BUNDLE_EP;
use keyide_ui::api::kit::{App, SharedString};

pub fn install(application: &Application) {
    let service = application.i18n();
    for bundle in crate::i18n_bundles() {
        service.merge_bundle(bundle);
    }
    for entry in application.extensions().items(&I18N_BUNDLE_EP) {
        service.merge_bundle((*entry.value).clone());
    }
}

pub fn tr(cx: &App, key: &str) -> SharedString {
    keyide_ui::api::host::current_application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}
