//! 产品级 i18n 装配（INF-P1.5b / UIF-7）：内置 zh-CN/en-US 语言包由 `keyide-product-idea`
//! 产品包提供，本模块负责装配到平台 `I18nService` 与插件 `I18N_BUNDLE_EP`。

use gpui_kit::{App, SharedString};
use keyide_platform::Application;
use keyide_platform::i18n::I18N_BUNDLE_EP;

pub fn install(application: &Application) {
    let service = application.i18n();
    for bundle in keyide_product_idea::i18n_bundles() {
        service.merge_bundle(bundle);
    }
    for entry in application.extensions().items(&I18N_BUNDLE_EP) {
        service.merge_bundle((*entry.value).clone());
    }
}

pub fn tr(cx: &App, key: &str) -> SharedString {
    crate::kernel::application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub fn tr_owned(application: Option<&Application>, key: &str) -> String {
    application
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
}
