//! 设置框架契约（UIF-5 / SET-1）：`ConfigurableEP`、`ConfigurableGroupDescriptor`、
//! 统一目录树装配/校验/诊断/快照通知（[`catalog`]）、`SearchableOptionContribution`、
//! `SettingsEditorDescriptor` 与对应扩展点。
//!
//! 对应 IntelliJ `applicationConfigurable`/`projectConfigurable`/`settingsGroup`/
//! `search.optionContributor`；平台不含 gpui-kit/gpui 类型，旧 `settings_pages::Configurable`
//! 通过 [`project_legacy_page`] 投影为统一 [`ConfigurableEP`]（过渡兼容，不再维护第二套目录模型）。

pub mod catalog;
pub mod fs_paths;

/// 通用分组/父页总览工厂 key。
pub const GROUP_OVERVIEW_FACTORY_KEY: &str = "group.overview";
/// 通用 Schema 表单工厂 key（字段/选项/校验/重置/Apply/搜索）。
pub const SCHEMA_FORM_FACTORY_KEY: &str = "schema.form";

pub use catalog::{
    DEFAULT_BUILTIN_MODULE, DEFAULT_OTHER_GROUP_TITLE, OTHER_SETTINGS_GROUP_ID,
    PLATFORM_SETTINGS_MODULE, RegisteredGroup, RegisteredPage, SettingsAssemblyInput,
    SettingsDiagnostic, SettingsDiagnosticKind, SettingsDirectory, SettingsFilterContext,
    SettingsNode, SettingsProviders, SettingsSnapshot, SettingsSnapshotSubscription,
    assemble_settings_snapshot, collect_application_entries, project_legacy_page,
};
pub use fs_paths::{
    DirectoryAccess, EnsureDirectoryError, check_directory, ensure_directory, file_size,
};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::language::LanguageServerConfig;
use crate::plugin::PluginHost;
use crate::settings::SettingScope;
use crate::settings_pages::{SettingsField, SettingsReset, SettingsValidator};

/// 设置节点来源：IDE 内置模块或插件 owner（只存入目录节点，UI 不展示）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SettingsOwner {
    Ide { module: String },
    Plugin { plugin_id: String },
}

impl SettingsOwner {
    pub fn ide(module: impl Into<String>) -> Self {
        Self::Ide {
            module: module.into(),
        }
    }

    pub fn plugin(plugin_id: impl Into<String>) -> Self {
        Self::Plugin {
            plugin_id: plugin_id.into(),
        }
    }

    pub fn module(&self) -> Option<&str> {
        match self {
            Self::Ide { module } => Some(module),
            Self::Plugin { .. } => None,
        }
    }

    pub fn plugin_id(&self) -> Option<&str> {
        match self {
            Self::Plugin { plugin_id } => Some(plugin_id),
            Self::Ide { .. } => None,
        }
    }
}

/// 节点在设置树中的实际放置方式（解析 `parent_id`/`group_id`/`slot` 后生成）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SettingsPlacement {
    Root,
    Group { group_id: String },
    Page { parent_id: String },
    Slot { parent_id: String, slot: String },
}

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

/// 设置页类型：分组总览 / Schema 驱动 / 自定义页面工厂。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConfigurablePageKind {
    /// 复合父页/分组总览（标题/说明 + 子页链接，无独立表单内容）。
    Group,
    #[default]
    Schema,
    Custom {
        factory_key: String,
    },
}

impl ConfigurablePageKind {
    pub fn custom(factory_key: impl Into<String>) -> Self {
        Self::Custom {
            factory_key: factory_key.into(),
        }
    }

    pub fn factory_key(&self) -> Option<&str> {
        match self {
            Self::Custom { factory_key } => Some(factory_key.as_str()),
            Self::Group | Self::Schema => None,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group)
    }

    pub fn is_schema(&self) -> bool {
        matches!(self, Self::Schema)
    }

    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom { .. })
    }
}

/// 设置项值（选项级模型：复选框/单选/下拉/文本/数字统一值域）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsOptionValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl SettingsOptionValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value.as_str()),
            _ => None,
        }
    }

    pub fn display_text(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::Text(value) => value.clone(),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Bool(value) => serde_json::Value::Bool(*value),
            Self::Int(value) => serde_json::Value::from(*value),
            Self::Text(value) => serde_json::Value::String(value.clone()),
        }
    }

    pub fn from_json(value: &serde_json::Value) -> Option<Self> {
        match value {
            serde_json::Value::Bool(flag) => Some(Self::Bool(*flag)),
            serde_json::Value::Number(number) => number.as_i64().map(Self::Int),
            serde_json::Value::String(text) => Some(Self::Text(text.clone())),
            _ => None,
        }
    }
}

/// 设置项控件类型（对应选项级 Configurable 的控件声明）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsOptionControl {
    CheckBox,
    RadioGroup(Vec<String>),
    ComboBox(Vec<String>),
    Text,
    Password,
    Integer { min: i64, max: i64 },
    Path,
}

impl SettingsOptionControl {
    pub fn choices(&self) -> &[String] {
        match self {
            Self::RadioGroup(choices) | Self::ComboBox(choices) => choices,
            _ => &[],
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::CheckBox => "checkbox",
            Self::RadioGroup(_) => "radio",
            Self::ComboBox(_) => "combo",
            Self::Text => "text",
            Self::Password => "password",
            Self::Integer { .. } => "integer",
            Self::Path => "path",
        }
    }

    pub fn accepts(&self, value: &SettingsOptionValue) -> Result<(), String> {
        match (self, value) {
            (Self::CheckBox, SettingsOptionValue::Bool(_)) => Ok(()),
            (Self::CheckBox, _) => Err("需要布尔值".to_string()),
            (
                Self::RadioGroup(choices) | Self::ComboBox(choices),
                SettingsOptionValue::Text(text),
            ) => {
                if choices.iter().any(|choice| choice == text) {
                    Ok(())
                } else {
                    Err(format!("无效选项 {text:?}"))
                }
            }
            (Self::RadioGroup(_) | Self::ComboBox(_), _) => Err("需要选项字符串".to_string()),
            (Self::Text | Self::Password | Self::Path, SettingsOptionValue::Text(_)) => Ok(()),
            (Self::Text | Self::Password | Self::Path, _) => Err("需要字符串".to_string()),
            (Self::Integer { min, max }, SettingsOptionValue::Int(number)) => {
                if number < min || number > max {
                    Err(format!("需要 {min}–{max} 之间的整数"))
                } else {
                    Ok(())
                }
            }
            (Self::Integer { .. }, _) => Err("需要整数".to_string()),
        }
    }
}

/// 选项级设置声明（对应 `Configurable` 内的单个可编辑选项：标签/控件/默认值/作用域/
/// 持久化 key/校验/关键词/联动/帮助）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsOptionDescriptor {
    pub id: String,
    pub label: String,
    pub description: String,
    pub help: String,
    pub control: SettingsOptionControl,
    pub default: SettingsOptionValue,
    pub scope: SettingScope,
    pub persist_key: Option<String>,
    pub keywords: Vec<String>,
    pub enabled: bool,
    pub visible: bool,
    /// 联动源选项 id：源为 false/空/0 时本选项禁用。
    pub linked_to: Option<String>,
}

impl SettingsOptionDescriptor {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        control: SettingsOptionControl,
        default: SettingsOptionValue,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: String::new(),
            help: String::new(),
            control,
            default,
            scope: SettingScope::Application,
            persist_key: None,
            keywords: Vec::new(),
            enabled: true,
            visible: true,
            linked_to: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = help.into();
        self
    }

    pub fn with_scope(mut self, scope: SettingScope) -> Self {
        self.scope = scope;
        self
    }

    pub fn with_persist_key(mut self, key: impl Into<String>) -> Self {
        self.persist_key = Some(key.into());
        self
    }

    pub fn with_keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn linked_to(mut self, source_option_id: impl Into<String>) -> Self {
        self.linked_to = Some(source_option_id.into());
        self
    }

    /// 持久化 key：显式 `persist_key` 优先，否则 `<page_id>.<option_id>`。
    pub fn storage_key(&self, page_id: &str) -> String {
        self.persist_key
            .clone()
            .unwrap_or_else(|| format!("{page_id}.{}", self.id))
    }

    pub fn validate_definition(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("设置选项 id 不能为空".to_string());
        }
        if self.label.trim().is_empty() {
            return Err(format!("设置选项 {} 的标签不能为空", self.id));
        }
        if self.control.accepts(&self.default).is_err() {
            return Err(format!("设置选项 {} 的默认值不符合控件类型", self.id));
        }
        if let Some(key) = &self.persist_key
            && key.trim().is_empty()
        {
            return Err(format!("设置选项 {} 的持久化 key 不能为空", self.id));
        }
        Ok(())
    }

    pub fn validate_value(&self, value: &SettingsOptionValue) -> Result<(), String> {
        self.control.accepts(value)
    }

    pub fn search_text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.id,
            self.label,
            self.description,
            self.help,
            self.keywords.join(" ")
        )
    }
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
    /// 挂载到父节点扩展槽的名称（对应 IDEA `childrenEPName` 槽；父节点声明 [`Self::children_ep_name`]）。
    pub slot: Option<String>,
    /// 复合页动态子页 provider key（由 [`SettingsProviders`] 注册，SET-5 代码组装子页使用）。
    pub children_provider: Option<String>,
    pub tree_renderer: Option<String>,
    pub searchable_in_actions: bool,
    pub description: String,
    pub keywords: Vec<String>,
    pub help_link: Option<String>,
    pub scope: SettingScope,
    pub lazy: bool,
    pub kind: ConfigurablePageKind,
    pub fields: Vec<SettingsField>,
    pub options: Vec<SettingsOptionDescriptor>,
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
            slot: None,
            children_provider: None,
            tree_renderer: None,
            searchable_in_actions: true,
            description: String::new(),
            keywords: Vec::new(),
            help_link: None,
            scope: SettingScope::Application,
            lazy: false,
            kind: ConfigurablePageKind::Schema,
            fields: Vec::new(),
            options: Vec::new(),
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

    pub fn with_slot(mut self, slot: impl Into<String>) -> Self {
        self.slot = Some(slot.into());
        self
    }

    pub fn with_children_provider(mut self, provider: impl Into<String>) -> Self {
        self.children_provider = Some(provider.into());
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

    pub fn with_help_link(mut self, help_link: impl Into<String>) -> Self {
        self.help_link = Some(help_link.into());
        self
    }

    pub fn with_option(mut self, option: SettingsOptionDescriptor) -> Self {
        self.options.push(option);
        self
    }

    pub fn with_options(
        mut self,
        options: impl IntoIterator<Item = SettingsOptionDescriptor>,
    ) -> Self {
        self.options.extend(options);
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

    pub fn as_group(mut self) -> Self {
        self.kind = ConfigurablePageKind::Group;
        self
    }

    pub fn with_factory_key(mut self, factory_key: impl Into<String>) -> Self {
        self.kind = ConfigurablePageKind::custom(factory_key);
        self
    }

    /// 标记为自定义页面；未显式指定工厂 key 时以页面 id 作为默认 key。
    pub fn as_custom(mut self) -> Self {
        self.kind = ConfigurablePageKind::custom(self.id.clone());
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
        if self
            .group_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(format!("ConfigurableEP {} 的 group_id 不能为空", self.id));
        }
        if self
            .parent_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(format!("ConfigurableEP {} 的 parent_id 不能为空", self.id));
        }
        if self
            .slot
            .as_deref()
            .is_some_and(|slot| slot.trim().is_empty())
        {
            return Err(format!("ConfigurableEP {} 的 slot 不能为空", self.id));
        }
        if self
            .provider
            .as_deref()
            .is_some_and(|key| key.trim().is_empty())
        {
            return Err(format!("ConfigurableEP {} 的 provider 不能为空", self.id));
        }
        if self
            .children_provider
            .as_deref()
            .is_some_and(|key| key.trim().is_empty())
        {
            return Err(format!(
                "ConfigurableEP {} 的 children_provider 不能为空",
                self.id
            ));
        }
        if let ConfigurablePageKind::Custom { factory_key } = &self.kind
            && factory_key.trim().is_empty()
        {
            return Err(format!(
                "ConfigurableEP {} 的自定义页面缺少 factory_key",
                self.id
            ));
        }
        let mut option_ids = std::collections::BTreeSet::new();
        for option in &self.options {
            option.validate_definition()?;
            if !option_ids.insert(option.id.as_str()) {
                return Err(format!(
                    "ConfigurableEP {} 的选项 id 重复: {}",
                    self.id, option.id
                ));
            }
        }
        for option in &self.options {
            if let Some(source) = &option.linked_to
                && !option_ids.contains(source.as_str())
            {
                return Err(format!(
                    "ConfigurableEP {} 的选项 {} 联动了不存在的选项 {source}",
                    self.id, option.id
                ));
            }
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
    pub description: String,
    pub parent_id: Option<String>,
    pub weight: i32,
    pub icon: Option<String>,
    pub keywords: Vec<String>,
    /// 分组对外声明可接收子页挂载的扩展槽名（与子页 `slot` 对应）。
    pub children_ep_name: Option<String>,
}

impl ConfigurableGroupDescriptor {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            parent_id: None,
            weight: 0,
            icon: None,
            keywords: Vec::new(),
            children_ep_name: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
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

    pub fn with_children_ep(mut self, name: impl Into<String>) -> Self {
        self.children_ep_name = Some(name.into());
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.title.trim().is_empty() {
            return Err("设置分组 id/标题不能为空".to_string());
        }
        if self
            .parent_id
            .as_deref()
            .is_some_and(|parent| parent.trim().is_empty())
        {
            return Err(format!("设置分组 {} 的 parent_id 不能为空", self.id));
        }
        if self
            .children_ep_name
            .as_deref()
            .is_some_and(|name| name.trim().is_empty())
        {
            return Err(format!("设置分组 {} 的 children_ep_name 不能为空", self.id));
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
        assert_eq!(
            projects[0].value.kind,
            ConfigurablePageKind::Custom {
                factory_key: "project.page".to_string()
            }
        );
        assert!(projects[0].value.kind.is_custom());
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

    #[test]
    fn option_descriptors_validate_control_types_defaults_linkage_and_search_text() {
        let checkbox = SettingsOptionDescriptor::new(
            "enabled",
            "启用",
            SettingsOptionControl::CheckBox,
            SettingsOptionValue::Bool(false),
        )
        .with_help("总开关")
        .with_persist_key("page.enabled");
        let text = SettingsOptionDescriptor::new(
            "host",
            "主机",
            SettingsOptionControl::Text,
            SettingsOptionValue::Text("localhost".into()),
        )
        .with_description("代理主机")
        .with_keywords(["proxy", "hostname"])
        .linked_to("enabled");
        let integer = SettingsOptionDescriptor::new(
            "port",
            "端口",
            SettingsOptionControl::Integer { min: 1, max: 65535 },
            SettingsOptionValue::Int(8080),
        )
        .with_scope(SettingScope::Project);
        let choice = SettingsOptionDescriptor::new(
            "mode",
            "模式",
            SettingsOptionControl::ComboBox(vec!["auto".into(), "manual".into()]),
            SettingsOptionValue::Text("auto".into()),
        );
        assert_eq!(checkbox.storage_key("page"), "page.enabled");
        assert_eq!(integer.storage_key("page"), "page.port");
        assert_eq!(checkbox.control.kind_label(), "checkbox");
        assert_eq!(choice.control.choices().len(), 2);
        assert!(checkbox.validate_definition().is_ok());
        assert!(
            checkbox
                .validate_value(&SettingsOptionValue::Bool(true))
                .is_ok()
        );
        assert!(
            checkbox
                .validate_value(&SettingsOptionValue::Int(1))
                .is_err()
        );
        assert!(
            integer
                .validate_value(&SettingsOptionValue::Int(0))
                .is_err()
        );
        assert!(
            integer
                .validate_value(&SettingsOptionValue::Int(65535))
                .is_ok()
        );
        assert!(
            choice
                .validate_value(&SettingsOptionValue::Text("manual".into()))
                .is_ok()
        );
        assert!(
            choice
                .validate_value(&SettingsOptionValue::Text("x".into()))
                .is_err()
        );
        assert!(text.search_text().contains("proxy"));
        assert_eq!(
            SettingsOptionValue::from_json(&SettingsOptionValue::Int(42).to_json()),
            Some(SettingsOptionValue::Int(42))
        );
        assert_eq!(SettingsOptionValue::Bool(true).display_text(), "true");

        // 选项级 EP：默认值类型不匹配、重复 id、联动指向不存在选项都必须拒绝
        let bad_default =
            ConfigurableEP::new("p", "页").with_option(SettingsOptionDescriptor::new(
                "flag",
                "开关",
                SettingsOptionControl::CheckBox,
                SettingsOptionValue::Text("yes".into()),
            ));
        assert!(bad_default.validate().is_err());
        let duplicate =
            ConfigurableEP::new("p", "页").with_options([checkbox.clone(), checkbox.clone()]);
        assert!(duplicate.validate().is_err());
        let dangling_link =
            ConfigurableEP::new("p", "页").with_option(text.clone().linked_to("missing"));
        assert!(dangling_link.validate().is_err());
        let good = ConfigurableEP::new("p", "页")
            .with_help_link("settings://proxy")
            .with_options([checkbox, text, integer, choice]);
        assert!(good.validate().is_ok());
        assert_eq!(good.options.len(), 4);
        assert_eq!(good.help_link.as_deref(), Some("settings://proxy"));
    }
}
