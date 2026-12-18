//! 设置页 / Configurable 贡献（INF-P0.2b）：标题、说明、搜索关键词、延迟加载、校验与重置钩子。
//!
//! 插件在 `Plugin::contribute` 里经 [`contribute`] 贡献页面描述；设置窗口分类树与页面渲染消费它，
//! UI 控件仍由后续切片/插件实现。

use keyide_platform::Application;
use keyide_platform::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;

pub type SettingsValidator = fn() -> Result<(), String>;
pub type SettingsReset = fn(&Application) -> Result<(), String>;

/// 通用 Configurable 描述。`lazy`/`reset` 等元数据在 P0.2b 先由契约与测试消费者钉住，
/// 具体控件/懒加载/重置按钮随设置页框架接入（P1.5）。
#[allow(dead_code)]
#[derive(Clone)]
pub struct Configurable {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub keywords: &'static [&'static str],
    /// 延迟加载：UI 可在真正选中该页时再构建控件。
    pub lazy: bool,
    pub validate: Option<SettingsValidator>,
    pub reset: Option<SettingsReset>,
}

#[allow(dead_code)]
impl Configurable {
    pub const fn new(id: &'static str, title: &'static str) -> Self {
        Self {
            id,
            title,
            description: "此页面由插件通过 SETTINGS_PAGE_EP 贡献。",
            keywords: &[],
            lazy: false,
            validate: None,
            reset: None,
        }
    }

    pub const fn with_description(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    pub const fn with_keywords(mut self, keywords: &'static [&'static str]) -> Self {
        self.keywords = keywords;
        self
    }

    pub const fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    pub const fn with_validate(mut self, validate: SettingsValidator) -> Self {
        self.validate = Some(validate);
        self
    }

    pub const fn with_reset(mut self, reset: SettingsReset) -> Self {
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
#[allow(dead_code)]
pub type SettingsPageContribution = Configurable;

/// 产品侧设置页扩展点（应用级）。
pub const SETTINGS_PAGE_EP: ExtensionPoint<Configurable> =
    ExtensionPoint::new("keyide.settingsPage", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&SETTINGS_PAGE_EP)
}

/// 插件宿主写设置页贡献的入口。
#[allow(dead_code)] // 插件贡献入口（P0.1 假插件/后续插件使用）。
pub fn contribute(host: &mut PluginHost<'_>, page: Configurable) {
    host.register_extension(&SETTINGS_PAGE_EP, 0, page);
}

/// 当前应用的设置页列表（按贡献排序）。
pub fn pages(application: &Application) -> Vec<ExtensionEntry<Configurable>> {
    application.extensions().items(&SETTINGS_PAGE_EP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor};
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
                    .lazy()
                    .with_validate(ok_validate)
                    .with_reset(reset_page),
            );
        }
    }

    #[test]
    fn configurable_describes_search_validation_lazy_and_reset() {
        let app = Application::new(PathBuf::from("target/test-tmp/configurable-tests"));
        declare_extensions(&app).expect("声明");
        let report = app.load_plugins(&[&ConfigurablePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = pages(&app);
        assert_eq!(entries.len(), 1);
        let page = &*entries[0].value;
        assert_eq!(page.title, "可配置页");
        assert_eq!(page.description, "插件设置页说明");
        assert_eq!(page.search_keywords(), "alpha beta");
        assert!(page.lazy);
        assert!(page.validate().is_ok());
        assert!(page.reset(&app).is_ok());
    }
}
