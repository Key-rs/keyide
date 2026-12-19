//! 设置框架契约（UIF-5）：`ConfigurableEP`、`ConfigurableGroupDescriptor`、
//! `SearchableOptionContribution`、`SettingsEditorDescriptor` 与对应扩展点。
//!
//! 对应 IntelliJ `applicationConfigurable`/`projectConfigurable`/`settingsGroup`/
//! `search.optionContributor`；平台不含 gpui-kit/gpui 类型，旧 `settings_pages::Configurable` 兼容保留。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::language::LanguageServerConfig;
use crate::plugin::PluginHost;
use crate::settings::SettingScope;
use crate::settings_pages::{SettingsField, SettingsReset, SettingsValidator};

/// 语言服务器设置页的服务器槽位模板（中性 DTO；由宿主从语言注册表投影）。
#[derive(Clone, Debug, PartialEq)]
pub struct LanguageServerTemplateInfo {
    pub id: String,
    pub language_id: String,
    pub title: String,
    pub default_config: LanguageServerConfig,
}

/// 语言服务器健康/日志摘要（设置页展示用中性 DTO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageServerHealthInfo {
    pub state_label: String,
    pub command: String,
    pub failures: usize,
    pub retries: usize,
    pub logs: Vec<String>,
}

/// 设置页类型：Schema 驱动或自定义组件。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConfigurablePageKind {
    #[default]
    Schema,
    Custom,
}

/// Configurable 声明（`plugin.xml <applicationConfigurable>/<projectConfigurable>` 等价）。
#[derive(Clone)]
pub struct ConfigurableEP {
    pub id: String,
    pub group_id: Option<String>,
    pub parent_id: Option<String>,
    pub group_weight: i32,
    pub display_name: String,
    pub key: Option<String>,
    pub bundle: Option<String>,
    pub instance: Option<String>,
    pub provider: Option<String>,
    pub non_default_project: bool,
    pub dynamic: bool,
    pub children_ep_name: Option<String>,
    pub children: Vec<ConfigurableEP>,
    pub tree_renderer: Option<String>,
    pub searchable_in_actions: bool,
    pub description: String,
    pub keywords: Vec<String>,
    pub scope: SettingScope,
    pub lazy: bool,
    pub kind: ConfigurablePageKind,
    pub fields: Vec<SettingsField>,
    pub validate: Option<SettingsValidator>,
    pub reset: Option<SettingsReset>,
}

impl ConfigurableEP {
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            group_id: None,
            parent_id: None,
            group_weight: 0,
            display_name: display_name.into(),
            key: None,
            bundle: None,
            instance: None,
            provider: None,
            non_default_project: false,
            dynamic: false,
            children_ep_name: None,
            children: Vec::new(),
            tree_renderer: None,
            searchable_in_actions: true,
            description: String::new(),
            keywords: Vec::new(),
            scope: SettingScope::Application,
            lazy: false,
            kind: ConfigurablePageKind::Schema,
            fields: Vec::new(),
            validate: None,
            reset: None,
        }
    }

    pub fn with_group(mut self, group_id: impl Into<String>) -> Self {
        self.group_id = Some(group_id.into());
        self
    }

    pub fn with_parent(mut self, parent_id: impl Into<String>) -> Self {
        self.parent_id = Some(parent_id.into());
        self
    }

    pub fn with_group_weight(mut self, weight: i32) -> Self {
        self.group_weight = weight;
        self
    }

    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn with_bundle(mut self, bundle: impl Into<String>) -> Self {
        self.bundle = Some(bundle.into());
        self
    }

    pub fn with_instance(mut self, instance: impl Into<String>) -> Self {
        self.instance = Some(instance.into());
        self
    }

    pub fn with_provider(mut self, provider: impl Into<String>) -> Self {
        self.provider = Some(provider.into());
        self
    }

    pub fn non_default_project(mut self) -> Self {
        self.non_default_project = true;
        self
    }

    pub fn dynamic(mut self) -> Self {
        self.dynamic = true;
        self
    }

    pub fn with_children_ep(mut self, name: impl Into<String>) -> Self {
        self.children_ep_name = Some(name.into());
        self
    }

    pub fn with_child(mut self, child: ConfigurableEP) -> Self {
        self.children.push(child);
        self
    }

    pub fn with_tree_renderer(mut self, renderer: impl Into<String>) -> Self {
        self.tree_renderer = Some(renderer.into());
        self
    }

    pub fn searchable_in_actions(mut self, searchable: bool) -> Self {
        self.searchable_in_actions = searchable;
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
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

    pub fn as_custom(mut self) -> Self {
        self.kind = ConfigurablePageKind::Custom;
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
        if self.id.trim().is_empty() {
            return Err("ConfigurableEP id 不能为空".to_string());
        }
        if self.display_name.trim().is_empty() {
            return Err(format!(
                "ConfigurableEP {} 的 displayName 不能为空",
                self.id
            ));
        }
        for child in &self.children {
            child.validate()?;
        }
        Ok(())
    }

    pub fn search_keywords(&self) -> String {
        self.keywords.join(" ")
    }
}

/// 设置分组声明（`settingsGroup`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurableGroupDescriptor {
    pub id: String,
    pub title: String,
    pub parent_id: Option<String>,
    pub weight: i32,
    pub icon: Option<String>,
    pub keywords: Vec<String>,
}

impl ConfigurableGroupDescriptor {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            parent_id: None,
            weight: 0,
            icon: None,
            keywords: Vec::new(),
        }
    }

    pub fn with_parent(mut self, parent_id: impl Into<String>) -> Self {
        self.parent_id = Some(parent_id.into());
        self
    }

    pub fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.title.trim().is_empty() {
            return Err("设置分组 id/标题不能为空".to_string());
        }
        Ok(())
    }
}

/// 设置搜索选项贡献（`search.optionContributor`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchableOptionContribution {
    pub configurable_id: String,
    pub keywords: Vec<String>,
    pub options: Vec<String>,
}

impl SearchableOptionContribution {
    pub fn new(configurable_id: impl Into<String>) -> Self {
        Self {
            configurable_id: configurable_id.into(),
            keywords: Vec::new(),
            options: Vec::new(),
        }
    }

    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_option(mut self, option: impl Into<String>) -> Self {
        self.options.push(option.into());
        self
    }
}

/// 自定义设置页编辑器声明（如 Keymap 页）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsEditorDescriptor {
    pub id: String,
    pub configurable_id: String,
    pub factory_key: String,
}

impl SettingsEditorDescriptor {
    pub fn new(
        id: impl Into<String>,
        configurable_id: impl Into<String>,
        factory_key: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            configurable_id: configurable_id.into(),
            factory_key: factory_key.into(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.configurable_id.trim().is_empty()
            || self.factory_key.trim().is_empty()
        {
            return Err("SettingsEditorDescriptor 字段不能为空".to_string());
        }
        Ok(())
    }
}

/// 应用级 Configurable 扩展点。
pub const APPLICATION_CONFIGURABLE_EP: ExtensionPoint<ConfigurableEP> =
    ExtensionPoint::new("keyide.applicationConfigurable", ExtensionArea::Application);
/// 工程级 Configurable 扩展点（应用注册表内按 scope 标记，便于运行时统一投影）。
pub const PROJECT_CONFIGURABLE_EP: ExtensionPoint<ConfigurableEP> =
    ExtensionPoint::new("keyide.projectConfigurable", ExtensionArea::Application);
/// 设置分组扩展点。
pub const SETTINGS_GROUP_EP: ExtensionPoint<ConfigurableGroupDescriptor> =
    ExtensionPoint::new("keyide.settingsGroup", ExtensionArea::Application);
/// 设置搜索选项贡献扩展点。
pub const SEARCHABLE_OPTION_CONTRIBUTOR_EP: ExtensionPoint<SearchableOptionContribution> =
    ExtensionPoint::new(
        "keyide.search.optionContributor",
        ExtensionArea::Application,
    );
/// 自定义设置页编辑器扩展点。
pub const SETTINGS_EDITOR_EP: ExtensionPoint<SettingsEditorDescriptor> =
    ExtensionPoint::new("keyide.settingsEditor", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&APPLICATION_CONFIGURABLE_EP)?;
    application.extensions().declare(&PROJECT_CONFIGURABLE_EP)?;
    application.extensions().declare(&SETTINGS_GROUP_EP)?;
    application
        .extensions()
        .declare(&SEARCHABLE_OPTION_CONTRIBUTOR_EP)?;
    application.extensions().declare(&SETTINGS_EDITOR_EP)
}

pub fn contribute_application_configurable(host: &mut PluginHost<'_>, ep: ConfigurableEP) {
    let order = ep.group_weight;
    host.register_extension(&APPLICATION_CONFIGURABLE_EP, order, ep);
}

pub fn contribute_project_configurable(host: &mut PluginHost<'_>, ep: ConfigurableEP) {
    let order = ep.group_weight;
    host.register_extension(&PROJECT_CONFIGURABLE_EP, order, ep);
}

pub fn contribute_settings_group(host: &mut PluginHost<'_>, group: ConfigurableGroupDescriptor) {
    let order = group.weight;
    host.register_extension(&SETTINGS_GROUP_EP, order, group);
}

pub fn contribute_searchable_options(
    host: &mut PluginHost<'_>,
    contribution: SearchableOptionContribution,
) {
    host.register_extension(&SEARCHABLE_OPTION_CONTRIBUTOR_EP, 0, contribution);
}

pub fn contribute_settings_editor(host: &mut PluginHost<'_>, descriptor: SettingsEditorDescriptor) {
    host.register_extension(&SETTINGS_EDITOR_EP, 0, descriptor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct SettingsPlugin;
    impl Plugin for SettingsPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("settings-plugin", "Settings Plugin", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_application_configurable(
                host,
                ConfigurableEP::new("app.page", "应用页")
                    .with_group("group.appearance")
                    .with_parent("group.appearance")
                    .with_group_weight(5)
                    .with_key("app.page.title")
                    .with_bundle("messages.AppBundle")
                    .with_instance("AppPage")
                    .with_provider("AppPageProvider")
                    .with_children_ep("app.page.children")
                    .with_child(ConfigurableEP::new("app.page.child", "子页"))
                    .with_tree_renderer("tree")
                    .searchable_in_actions(false)
                    .with_description("应用设置页")
                    .with_keywords(["alpha", "beta"])
                    .with_field(SettingsField::text("app.endpoint", "地址"))
                    .lazy(),
            );
            contribute_project_configurable(
                host,
                ConfigurableEP::new("project.page", "工程页")
                    .in_scope(SettingScope::Project)
                    .non_default_project()
                    .dynamic()
                    .as_custom(),
            );
            contribute_settings_group(
                host,
                ConfigurableGroupDescriptor::new("group.appearance", "外观")
                    .with_parent("root")
                    .with_weight(1)
                    .with_icon("settings")
                    .with_keywords(["theme", "外观"]),
            );
            contribute_searchable_options(
                host,
                SearchableOptionContribution::new("app.page")
                    .with_keywords(["keyword"])
                    .with_option("选项一"),
            );
            contribute_settings_editor(
                host,
                SettingsEditorDescriptor::new("keymap.editor", "keymap", "keymap.factory"),
            );
        }
    }

    #[test]
    fn configurable_eps_flow_through_extension_points_and_validate() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-settings-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明设置 EP");
        let report = app.load_plugins(&[&SettingsPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let apps = app.extensions().items(&APPLICATION_CONFIGURABLE_EP);
        assert_eq!(apps.len(), 1);
        let page = &apps[0].value;
        assert_eq!(page.id, "app.page");
        assert_eq!(page.group_id.as_deref(), Some("group.appearance"));
        assert_eq!(page.parent_id.as_deref(), Some("group.appearance"));
        assert_eq!(page.group_weight, 5);
        assert_eq!(page.key.as_deref(), Some("app.page.title"));
        assert_eq!(page.bundle.as_deref(), Some("messages.AppBundle"));
        assert_eq!(page.instance.as_deref(), Some("AppPage"));
        assert_eq!(page.provider.as_deref(), Some("AppPageProvider"));
        assert_eq!(page.children_ep_name.as_deref(), Some("app.page.children"));
        assert_eq!(page.children.len(), 1);
        assert_eq!(page.tree_renderer.as_deref(), Some("tree"));
        assert!(!page.searchable_in_actions);
        assert!(page.lazy);
        assert_eq!(page.fields.len(), 1);
        assert_eq!(page.search_keywords(), "alpha beta");
        assert!(page.validate().is_ok());

        let projects = app.extensions().items(&PROJECT_CONFIGURABLE_EP);
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].value.scope, SettingScope::Project);
        assert!(projects[0].value.non_default_project);
        assert!(projects[0].value.dynamic);
        assert_eq!(projects[0].value.kind, ConfigurablePageKind::Custom);
        assert_eq!(
            app.extensions().items(&SETTINGS_GROUP_EP)[0].value.title,
            "外观"
        );
        assert_eq!(
            app.extensions().items(&SEARCHABLE_OPTION_CONTRIBUTOR_EP)[0]
                .value
                .options,
            vec!["选项一".to_string()]
        );
        assert_eq!(
            app.extensions().items(&SETTINGS_EDITOR_EP)[0]
                .value
                .factory_key,
            "keymap.factory"
        );
        assert!(ConfigurableEP::new("", "x").validate().is_err());
        assert!(ConfigurableEP::new("x", " ").validate().is_err());
    }
}
