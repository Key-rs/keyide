//! 统一 i18n UI API（G-6）：`NlsString` / `DynamicBundle`。
//!
//! 包装平台 `I18nService`（不可变 catalog/locale/fallback），为 UI 文案提供
//! 延迟解析、fallback、占位符参数与 key 身份；不硬编码产品名称。

use keyide_platform::i18n::I18nService;

/// 本地化字符串（对应 IntelliJ `@Nls String` 的延迟 key + fallback 形式）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NlsString {
    key: String,
    fallback: String,
}

impl NlsString {
    pub fn key(key: impl Into<String>, fallback: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            fallback: fallback.into(),
        }
    }

    /// 字面量文案（无 key 查找，原样返回）。
    pub fn literal(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            key: text.clone(),
            fallback: text,
        }
    }

    pub fn key_id(&self) -> &str {
        &self.key
    }

    pub fn fallback(&self) -> &str {
        &self.fallback
    }

    /// 在给定 `I18nService` 中解析：命中则返回译文，否则回退 fallback（空时回退 key）。
    pub fn resolve(&self, i18n: &I18nService) -> String {
        i18n.text(&self.key).unwrap_or_else(|| {
            if self.fallback.is_empty() {
                self.key.clone()
            } else {
                self.fallback.clone()
            }
        })
    }

    pub fn into_string(self, i18n: &I18nService) -> String {
        self.resolve(i18n)
    }
}

impl From<&str> for NlsString {
    fn from(value: &str) -> Self {
        Self::literal(value)
    }
}

impl From<String> for NlsString {
    fn from(value: String) -> Self {
        Self::literal(value)
    }
}

/// 带占位符参数的动态文案（对应 `DynamicBundle`/`MessageFormat`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DynamicBundle {
    template: NlsString,
    params: Vec<String>,
}

impl DynamicBundle {
    pub fn new(key: impl Into<String>, fallback: impl Into<String>) -> Self {
        Self {
            template: NlsString::key(key, fallback),
            params: Vec::new(),
        }
    }

    pub fn literal(template: impl Into<String>) -> Self {
        Self {
            template: NlsString::literal(template),
            params: Vec::new(),
        }
    }

    pub fn with_params(mut self, params: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.params = params.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_param(mut self, param: impl Into<String>) -> Self {
        self.params.push(param.into());
        self
    }

    pub fn key_id(&self) -> &str {
        self.template.key_id()
    }

    pub fn fallback(&self) -> &str {
        self.template.fallback()
    }

    pub fn params(&self) -> &[String] {
        &self.params
    }

    /// 解析模板并替换 `{0}`/`{1}`…（越界占位符保持原样，未知裸 `{}` 保持原样）。
    pub fn resolve(&self, i18n: &I18nService) -> String {
        format_template(&self.template.resolve(i18n), &self.params)
    }

    /// 仅按 fallback 解析（无 `I18nService` 的默认/测试路径）。
    pub fn resolve_fallback(&self) -> String {
        let template = if self.template.fallback().is_empty() {
            self.template.key_id()
        } else {
            self.template.fallback()
        };
        format_template(template, &self.params)
    }
}

fn format_template(template: &str, params: &[String]) -> String {
    let mut out = String::with_capacity(template.len());
    let chars: Vec<char> = template.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '{'
            && let Some(close) = chars[index + 1..].iter().position(|ch| *ch == '}')
        {
            let close = index + 1 + close;
            let inner: String = chars[index + 1..close].iter().collect();
            if let Ok(param_index) = inner.parse::<usize>()
                && let Some(value) = params.get(param_index)
            {
                out.push_str(value);
                index = close + 1;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn service_for_locale(tag: &str, locale: &str) -> (I18nService, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "keyide-ui-model-i18n-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let i18n_root = root.join("i18n");
        let messages = i18n_root.join("base/messages");
        std::fs::create_dir_all(&messages).unwrap();
        std::fs::write(
            messages.join("KeyideBundle.properties"),
            "action.save=Save\ndialog.delete=Delete {0}?\n",
        )
        .unwrap();
        let overlay = i18n_root.join("keyide/zh-CN");
        std::fs::create_dir_all(&overlay).unwrap();
        std::fs::write(
            overlay.join("KeyideBundle_zh_CN.properties"),
            "action.save=保存\ndialog.delete=删除 {0}？\n",
        )
        .unwrap();
        let pack = i18n_root.join("plugins/localization-zh/META-INF");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(
            pack.join("plugin.xml"),
            r#"<idea-plugin><id>com.intellij.zh</id><version>1.0</version><extensions><languageBundle locale="zh-CN" displayName="简体中文" /></extensions></idea-plugin>"#,
        )
        .unwrap();
        let service = I18nService::new();
        let report = service.bootstrap(
            &root.join("config"),
            &i18n_root,
            &[],
            Some(locale),
            Some(locale),
        );
        assert_eq!(report.active_locale.as_str(), locale);
        (service, root)
    }

    #[test]
    fn nls_string_resolves_bundle_falls_back_and_formats_params() {
        let (english, english_root) = service_for_locale("en", "en");
        let (chinese, chinese_root) = service_for_locale("zh", "zh-CN");

        let save = NlsString::key("action.save", "保存文件");
        assert_eq!(save.resolve(&english), "Save");
        assert_eq!(save.resolve(&chinese), "保存");
        assert_eq!(save.fallback(), "保存文件");
        assert_eq!(save.key_id(), "action.save");

        let missing = NlsString::key("missing.key", "回退文案");
        assert_eq!(missing.resolve(&chinese), "回退文案");
        let empty_fallback = NlsString::key("missing.key", "");
        assert_eq!(empty_fallback.resolve(&chinese), "missing.key");
        assert_eq!(NlsString::from("字面量").resolve(&chinese), "字面量");

        let dynamic = DynamicBundle::new("dialog.delete", "删除 {0}？").with_param("Demo.rs");
        assert_eq!(dynamic.resolve(&chinese), "删除 Demo.rs？");
        assert_eq!(dynamic.resolve(&english), "Delete Demo.rs?");
        assert_eq!(dynamic.params(), &["Demo.rs".to_string()]);
        assert_eq!(dynamic.fallback(), "删除 {0}？");
        assert_eq!(dynamic.key_id(), "dialog.delete");
        let many = DynamicBundle::literal("{0} / {1} / {9} / {}").with_params(["a", "b"]);
        assert_eq!(many.resolve_fallback(), "a / b / {9} / {}");
        assert_eq!(
            DynamicBundle::literal("no params").resolve_fallback(),
            "no params"
        );
        std::fs::remove_dir_all(english_root).ok();
        std::fs::remove_dir_all(chinese_root).ok();
    }
}
