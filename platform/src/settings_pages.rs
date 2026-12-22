//! 设置页 / Configurable 框架契约（INF-P1.5c，自产品 `settings_pages` 上移）。
//!
//! 旧插件通过 [`SETTINGS_PAGE_EP`] 贡献页面描述（标题/说明/搜索关键词/所属父组、
//! 可选 schema 字段、延迟加载与校验/重置钩子）；SET-1 起该路径仅作过渡兼容，
//! 统一目录通过 `keyide_platform::ui::settings::project_legacy_page` 将其投影为
//! [`keyide_platform::ui::settings::ConfigurableEP`]；新代码使用统一配置页扩展点。
//! 平台不依赖 GPUI 或产品设置窗口实现。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::settings::SettingScope;

pub type SettingsValidator = fn() -> Result<(), String>;
pub type SettingsReset = fn(&Application) -> Result<(), String>;

/// schema 驱动表单的字段形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsFieldKind {
    Text,
    Boolean,
    Integer,
    Choice(&'static [&'static str]),
}

/// 插件设置页中的一个可编辑字段；`key` 必须是已注册的 `SettingKey`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsField {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: SettingsFieldKind,
}

impl SettingsField {
    pub fn new(key: impl Into<String>, label: impl Into<String>, kind: SettingsFieldKind) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            description: String::new(),
            kind,
        }
    }

    pub fn text(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Text)
    }

    pub fn boolean(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Boolean)
    }

    pub fn integer(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, SettingsFieldKind::Integer)
    }

    pub fn choice(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: &'static [&'static str],
    ) -> Self {
        Self::new(key, label, SettingsFieldKind::Choice(choices))
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

/// 通用 Configurable / 设置页描述。
#[derive(Clone)]
pub struct Configurable {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    /// 挂到哪个已有设置分组 id；`None` 归入“其他设置”。
    pub parent: Option<String>,
    /// 该页字段读写的作用域层。
    pub scope: SettingScope,
    /// 延迟加载：UI 可在真正选中该页时再构建控件。
    pub lazy: bool,
    /// schema 驱动的通用表单字段（按顺序渲染）。
    pub fields: Vec<SettingsField>,
    pub validate: Option<SettingsValidator>,
    pub reset: Option<SettingsReset>,
}

impl Configurable {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: "此页面由插件通过 SETTINGS_PAGE_EP 贡献。".to_string(),
            keywords: Vec::new(),
            parent: None,
            scope: SettingScope::Application,
            lazy: false,
            fields: Vec::new(),
            validate: None,
            reset: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords
            .iter()
            .map(|keyword| (*keyword).to_string())
            .collect();
        self
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    pub fn in_scope(mut self, scope: SettingScope) -> Self {
        self.scope = scope;
        self
    }

    pub fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    pub fn with_field(mut self, field: SettingsField) -> Self {
        self.fields.push(field);
        self
    }

    pub fn with_fields(mut self, fields: impl IntoIterator<Item = SettingsField>) -> Self {
        self.fields.extend(fields);
        self
    }

    pub fn with_validate(mut self, validate: SettingsValidator) -> Self {
        self.validate = Some(validate);
        self
    }

    pub fn with_reset(mut self, reset: SettingsReset) -> Self {
        self.reset = Some(reset);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        match self.validate {
            Some(validate) => validate(),
            None => Ok(()),
        }
    }

    pub fn reset(&self, application: &Application) -> Result<(), String> {
        match self.reset {
            Some(reset) => reset(application),
            None => Ok(()),
        }
    }

    pub fn search_keywords(&self) -> String {
        self.keywords.join(" ")
    }
}

/// 向后兼容旧名；新代码使用 [`Configurable`]。
pub type SettingsPageContribution = Configurable;

/// 应用级设置页扩展点。
pub const SETTINGS_PAGE_EP: ExtensionPoint<Configurable> =
    ExtensionPoint::new("keyide.settingsPage", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&SETTINGS_PAGE_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, page: Configurable) {
    host.register_extension(&SETTINGS_PAGE_EP, 0, page);
}

/// 当前应用的设置页列表（按贡献排序）。
pub fn pages(application: &Application) -> Vec<ExtensionEntry<Configurable>> {
    application.extensions().items(&SETTINGS_PAGE_EP)
}

/// 按 id 查找设置页贡献。
pub fn page(application: &Application, id: &str) -> Option<ExtensionEntry<Configurable>> {
    pages(application)
        .into_iter()
        .find(|entry| entry.value.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    fn ok_validate() -> Result<(), String> {
        Ok(())
    }

    fn reset_page(application: &Application) -> Result<(), String> {
        application
            .settings()
            .remove("fake.page")
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    struct ConfigurablePlugin;

    impl Plugin for ConfigurablePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("configurable-plugin", "Configurable", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                Configurable::new("fake.configurable", "可配置页")
                    .with_description("插件设置页说明")
                    .with_keywords(&["alpha", "beta"])
                    .with_parent("group.other")
                    .in_scope(SettingScope::Project)
                    .with_field(
                        SettingsField::text("fake.endpoint", "服务地址")
                            .with_description("插件服务的 HTTP 端点"),
                    )
                    .with_field(SettingsField::boolean("fake.enabled", "启用插件"))
                    .with_field(SettingsField::choice(
                        "fake.level",
                        "日志级别",
                        &["info", "warn", "error"],
                    ))
                    .lazy()
                    .with_validate(ok_validate)
                    .with_reset(reset_page),
            );
        }
    }

    #[test]
    fn configurable_describes_fields_parent_validation_lazy_and_reset() {
        let app = Application::new(PathBuf::from("target/test-tmp/configurable-tests"));
        declare_extensions(&app).expect("声明");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&ConfigurablePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = pages(&app);
        assert_eq!(entries.len(), 1);
        let descriptor = &*entries[0].value;
        assert_eq!(descriptor.id, "fake.configurable");
        assert_eq!(descriptor.title, "可配置页");
        assert_eq!(descriptor.description, "插件设置页说明");
        assert_eq!(descriptor.search_keywords(), "alpha beta");
        assert_eq!(descriptor.parent.as_deref(), Some("group.other"));
        assert_eq!(descriptor.scope, SettingScope::Project);
        assert_eq!(descriptor.fields.len(), 3);
        assert_eq!(descriptor.fields[0].key, "fake.endpoint");
        assert_eq!(descriptor.fields[0].kind, SettingsFieldKind::Text);
        assert_eq!(descriptor.fields[1].kind, SettingsFieldKind::Boolean);
        assert_eq!(
            descriptor.fields[2].kind,
            SettingsFieldKind::Choice(&["info", "warn", "error"])
        );
        assert!(descriptor.lazy);
        assert!(descriptor.validate().is_ok());
        assert!(descriptor.reset(&app).is_ok());
        assert_eq!(entries[0].plugin.0, "configurable-plugin");
        assert_eq!(
            super::page(&app, "fake.configurable").map(|entry| entry.value.title.clone()),
            Some("可配置页".to_string())
        );
    }
}
