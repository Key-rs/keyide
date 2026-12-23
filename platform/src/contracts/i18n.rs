//! 国际化契约（INF-P1.5b）：消息包扩展点与轻量格式化服务。
//!
//! 平台不绑定 UI 库，只保存 `key -> 文本` 的 `MessageBundle`（按 locale）。
//! 插件通过 [`I18N_BUNDLE_EP`] 贡献或补充语言包；产品 UI 通过
//! [`I18nService::text`] / [`I18nService::format`] 读取当前语言并回退到默认语言。

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 默认界面语言（产品内置中文资源）。
pub const DEFAULT_LOCALE: &str = "zh-CN";
/// 回退语言。
pub const FALLBACK_LOCALE: &str = "en-US";

/// 一种语言的消息表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageBundle {
    pub locale: String,
    pub messages: BTreeMap<String, String>,
}

impl MessageBundle {
    pub fn new(locale: impl Into<String>) -> Self {
        Self {
            locale: locale.into(),
            messages: BTreeMap::new(),
        }
    }

    /// Creates a bundle with IntelliJ's `bundle:key` identity for compatibility.
    pub fn with_bundle_messages(
        locale: impl Into<String>,
        bundle: &str,
        messages: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        let mut result = Self::new(locale);
        result.messages.extend(
            messages
                .into_iter()
                .map(|(key, value)| (format!("{bundle}:{key}"), value)),
        );
        result
    }

    pub fn with_message(mut self, key: impl Into<String>, text: impl Into<String>) -> Self {
        self.messages.insert(key.into(), text.into());
        self
    }

    pub fn with_messages(mut self, messages: impl IntoIterator<Item = (String, String)>) -> Self {
        self.messages.extend(messages);
        self
    }
}

/// 应用级消息包贡献扩展点。
pub const I18N_BUNDLE_EP: ExtensionPoint<MessageBundle> =
    ExtensionPoint::new("keyide.i18n.bundle", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&I18N_BUNDLE_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, bundle: MessageBundle) {
    host.register_extension(&I18N_BUNDLE_EP, 0, bundle);
}

struct I18nData {
    default_locale: String,
    current_locale: String,
    bundles: BTreeMap<String, BTreeMap<String, String>>,
    revision: u64,
}

/// 应用级 i18n 服务：支持多语言包合并、当前语言切换与占位符格式化。
pub struct I18nService {
    inner: RefCell<I18nData>,
}

impl Default for I18nService {
    fn default() -> Self {
        Self::new()
    }
}

impl I18nService {
    pub fn new() -> Self {
        Self {
            inner: RefCell::new(I18nData {
                default_locale: DEFAULT_LOCALE.to_string(),
                current_locale: DEFAULT_LOCALE.to_string(),
                bundles: BTreeMap::new(),
                revision: 0,
            }),
        }
    }

    pub fn default_locale(&self) -> String {
        self.inner.borrow().default_locale.clone()
    }

    pub fn locale(&self) -> String {
        self.inner.borrow().current_locale.clone()
    }

    pub fn set_locale(&self, locale: impl Into<String>) {
        let locale = locale.into();
        let mut data = self.inner.borrow_mut();
        if data.current_locale != locale {
            data.current_locale = locale;
            data.revision += 1;
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    /// 合并一个语言包；同 locale 同 key 后注册者覆盖（插件可局部修订内置译文）。
    pub fn merge_bundle(&self, bundle: MessageBundle) {
        if bundle.locale.trim().is_empty() {
            return;
        }
        let mut data = self.inner.borrow_mut();
        data.bundles
            .entry(bundle.locale)
            .or_default()
            .extend(bundle.messages);
        data.revision += 1;
    }

    pub fn locales(&self) -> Vec<String> {
        self.inner.borrow().bundles.keys().cloned().collect()
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.text_in_bundle(None, key)
    }

    /// Resolves an IntelliJ-compatible bundle/key pair without flattening the public key.
    pub fn text_in_bundle(&self, bundle: Option<&str>, key: &str) -> Option<String> {
        let qualified = bundle.map(|bundle| format!("{bundle}:{key}"));
        let data = self.inner.borrow();
        let lookup = |locale: &str| {
            data.bundles.get(locale).and_then(|messages| {
                qualified
                    .as_ref()
                    .and_then(|qualified| messages.get(qualified))
                    .or_else(|| messages.get(key))
                    .cloned()
            })
        };
        lookup(&data.current_locale)
            .or_else(|| lookup(&data.default_locale))
            .or_else(|| lookup(FALLBACK_LOCALE))
    }

    pub fn format_in_bundle(&self, bundle: &str, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self
            .text_in_bundle(Some(bundle), key)
            .unwrap_or_else(|| key.to_string());
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    pub fn text_or_key(&self, key: &str) -> String {
        self.text(key).unwrap_or_else(|| key.to_string())
    }

    /// 按 IntelliJ bundle/key 查找；缺失 key 原样返回。
    pub fn text_or_key_in_bundle(&self, bundle: &str, key: &str) -> String {
        self.text_in_bundle(Some(bundle), key)
            .unwrap_or_else(|| key.to_string())
    }

    /// 读取当前语言文本并替换 `{name}` 占位符；缺失 key 原样返回 key。
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.text_or_key(key);
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(I18nService::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    struct I18nPlugin;

    impl Plugin for I18nPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("i18n-plugin", "I18n Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                MessageBundle::new("zh-CN")
                    .with_message("action.save", "保存插件")
                    .with_message("greet", "你好，{name}（{count}）"),
            );
            contribute(
                host,
                MessageBundle::new("en-US")
                    .with_message("action.save", "Save (plugin)")
                    .with_message("greet", "Hello, {name} ({count})"),
            );
        }
    }

    #[test]
    fn bundle_identity_keeps_idea_keys_compatible_and_formats_values() {
        let service = I18nService::new();
        service.merge_bundle(MessageBundle::with_bundle_messages(
            "en-US",
            "messages.IdeBundle",
            [
                ("button.ok".to_string(), "OK".to_string()),
                ("message.test".to_string(), "Hello {name}".to_string()),
            ],
        ));
        service.merge_bundle(MessageBundle::with_bundle_messages(
            "zh-CN",
            "messages.IdeBundle",
            [
                ("button.ok".to_string(), "确定".to_string()),
                ("message.test".to_string(), "你好 {name}".to_string()),
            ],
        ));
        service.set_locale("en-US");
        assert_eq!(
            service.text_or_key_in_bundle("messages.IdeBundle", "button.ok"),
            "OK"
        );
        assert_eq!(
            service.format_in_bundle("messages.IdeBundle", "message.test", &[("name", "keyide")]),
            "Hello keyide"
        );
        service.set_locale("zh-CN");
        assert_eq!(
            service.text_or_key_in_bundle("messages.IdeBundle", "button.ok"),
            "确定"
        );
    }

    #[test]
    fn service_falls_back_and_formats_placeholders() {
        let service = I18nService::new();
        service.merge_bundle(
            MessageBundle::new(DEFAULT_LOCALE)
                .with_message("action.open", "打开")
                .with_message("greet", "你好 {name}"),
        );
        service
            .merge_bundle(MessageBundle::new(FALLBACK_LOCALE).with_message("only_en", "English"));
        assert_eq!(service.text("action.open").as_deref(), Some("打开"));
        assert_eq!(service.text("only_en").as_deref(), Some("English"));
        assert_eq!(service.text("missing"), None);
        assert_eq!(service.text_or_key("missing"), "missing");
        assert_eq!(service.format("greet", &[("name", "世界")]), "你好 世界");
        let before = service.revision();
        service.set_locale("en-US");
        assert_eq!(service.locale(), "en-US");
        assert_eq!(service.revision(), before + 1);
        service.set_locale("en-US");
        assert_eq!(
            service.revision(),
            before + 1,
            "重复设置同一语言不递增 revision"
        );
        assert_eq!(
            service.text("action.open").as_deref(),
            Some("打开"),
            "缺译文回退默认语言"
        );
        assert_eq!(service.text("only_en").as_deref(), Some("English"));
    }

    #[test]
    fn plugin_bundles_flow_through_extension_point_and_overlay_builtin_text() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-i18n"));
        app.i18n().merge_bundle(
            MessageBundle::new(DEFAULT_LOCALE).with_message("action.open", "打开内置"),
        );
        declare_extensions(&app).expect("声明 i18n 扩展点");
        let report = app.load_plugins(&[&I18nPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        for entry in app.extensions().items(&I18N_BUNDLE_EP) {
            app.i18n().merge_bundle((*entry.value).clone());
        }
        assert_eq!(app.i18n().locale(), "zh-CN");
        assert_eq!(
            app.i18n()
                .format("greet", &[("name", "Keyide"), ("count", "2")]),
            "你好，Keyide（2）"
        );
        assert_eq!(app.i18n().text("action.save").as_deref(), Some("保存插件"));
        assert_eq!(app.i18n().text("action.open").as_deref(), Some("打开内置"));
        app.i18n().set_locale("en-US");
        assert_eq!(
            app.i18n().text("action.save").as_deref(),
            Some("Save (plugin)")
        );
        assert_eq!(app.i18n().text("action.open").as_deref(), Some("打开内置"));
    }
}
