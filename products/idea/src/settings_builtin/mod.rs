//! IDEA Community 内置设置目录描述符表（SET-2）。
//!
//! 本模块相当于 IDEA 平台模块的 plugin.xml 设置页注册数据：只存描述符数据
//! （id/标题/key/描述/keywords/scope/placement/权重/来源模块/工厂 key），不含树函数，
//! 由平台统一 `SettingsCatalog` 装配算法解析父子关系、排序与过滤。
//!
//! 页面 id 沿用 keyide 设置目录稳定 id（PLAN §4.2），`source_id`/`key`/`bundle`
//! 记录本机 IDEA Community 描述符来源用于追溯。

pub mod descriptors;
pub mod plugin_pages;
pub mod vcs_children;

use std::collections::BTreeSet;

use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    ConfigurableEP, ConfigurableGroupDescriptor, RegisteredGroup, RegisteredPage, SettingsOwner,
    SettingsProviders,
};

pub use descriptors::{BUILTIN_GROUPS, BUILTIN_PAGES};
pub use plugin_pages::BUNDLED_PLUGIN_PAGES;
pub use vcs_children::{VCS_HUB_CHILDREN, VCS_HUB_CHILDREN_PROVIDER, vcs_hub_children};

/// 尚未迁移到独立页面工厂的真实待做页统一使用的通用页面工厂 key。
pub const GENERIC_PAGE_FACTORY_KEY: &str = "generic.page";

/// 内置描述符来源：IDE 平台模块或 bundled 插件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinOwner {
    Ide(&'static str),
    Plugin(&'static str),
}

impl BuiltinOwner {
    pub fn to_settings_owner(self) -> SettingsOwner {
        match self {
            Self::Ide(module) => SettingsOwner::ide(module),
            Self::Plugin(plugin_id) => SettingsOwner::plugin(plugin_id),
        }
    }
}

/// 内置页面内容类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinPageKind {
    /// 复合父页/分组总览（标题/说明 + 子页链接）。
    Group,
    /// 走通用 Schema/选项表单工厂（现有实现工厂或待做页通用页）。
    Factory(&'static str),
}

/// 内置分组描述符。
#[derive(Clone, Copy, Debug)]
pub struct BuiltinGroupDescriptor {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub keywords: &'static [&'static str],
    pub parent_id: Option<&'static str>,
    pub weight: i32,
    pub owner: BuiltinOwner,
    pub icon: Option<&'static str>,
    pub children_ep_name: Option<&'static str>,
}

/// 内置页面描述符。
#[derive(Clone, Copy, Debug)]
pub struct BuiltinPageDescriptor {
    /// keyide 设置目录稳定页面 id（PLAN §4.2）。
    pub id: &'static str,
    /// IDEA Community 描述符原始 id（追溯用；`None` 表示来源描述符无 id）。
    pub source_id: Option<&'static str>,
    pub key: Option<&'static str>,
    pub bundle: Option<&'static str>,
    pub title: &'static str,
    pub description: &'static str,
    pub keywords: &'static [&'static str],
    pub scope: SettingScope,
    /// `parentId` 等价放置（优先于 `group_id`）。
    pub parent_id: Option<&'static str>,
    /// `groupId` 等价放置。
    pub group_id: Option<&'static str>,
    /// 扩展槽位名（与父页/分组 `children_ep_name` 对应）。
    pub slot: Option<&'static str>,
    pub weight: i32,
    pub owner: BuiltinOwner,
    pub kind: BuiltinPageKind,
    pub non_default_project: bool,
    pub dynamic: bool,
    pub provider: Option<&'static str>,
    pub children_provider: Option<&'static str>,
    pub children_ep_name: Option<&'static str>,
}

impl BuiltinGroupDescriptor {
    pub const fn new(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        keywords: &'static [&'static str],
        weight: i32,
        owner: BuiltinOwner,
    ) -> Self {
        Self {
            id,
            title,
            description,
            keywords,
            parent_id: None,
            weight,
            owner,
            icon: None,
            children_ep_name: None,
        }
    }

    pub const fn parent(mut self, parent_id: &'static str) -> Self {
        self.parent_id = Some(parent_id);
        self
    }

    pub const fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn children_ep(mut self, name: &'static str) -> Self {
        self.children_ep_name = Some(name);
        self
    }

    pub fn to_registered_group(&self) -> RegisteredGroup {
        let mut descriptor = ConfigurableGroupDescriptor::new(self.id, self.title)
            .with_description(self.description)
            .with_keywords(self.keywords.iter().copied())
            .with_weight(self.weight);
        if let Some(icon) = self.icon {
            descriptor = descriptor.with_icon(icon);
        }
        if let Some(parent_id) = self.parent_id {
            descriptor = descriptor.with_parent(parent_id);
        }
        if let Some(children_ep_name) = self.children_ep_name {
            descriptor = descriptor.with_children_ep(children_ep_name);
        }
        RegisteredGroup {
            owner: self.owner.to_settings_owner(),
            descriptor,
        }
    }
}

impl BuiltinPageDescriptor {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        keywords: &'static [&'static str],
        scope: SettingScope,
        owner: BuiltinOwner,
        kind: BuiltinPageKind,
    ) -> Self {
        Self {
            id,
            source_id: None,
            key: None,
            bundle: None,
            title,
            description,
            keywords,
            scope,
            parent_id: None,
            group_id: None,
            slot: None,
            weight: 0,
            owner,
            kind,
            non_default_project: false,
            dynamic: false,
            provider: None,
            children_provider: None,
            children_ep_name: None,
        }
    }

    pub const fn factory(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        keywords: &'static [&'static str],
        scope: SettingScope,
        owner: BuiltinOwner,
        factory_key: &'static str,
    ) -> Self {
        Self::new(
            id,
            title,
            description,
            keywords,
            scope,
            owner,
            BuiltinPageKind::Factory(factory_key),
        )
    }

    pub const fn group_page(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        keywords: &'static [&'static str],
        scope: SettingScope,
        owner: BuiltinOwner,
    ) -> Self {
        Self::new(
            id,
            title,
            description,
            keywords,
            scope,
            owner,
            BuiltinPageKind::Group,
        )
    }

    pub const fn generic(
        id: &'static str,
        title: &'static str,
        description: &'static str,
        keywords: &'static [&'static str],
        scope: SettingScope,
        owner: BuiltinOwner,
    ) -> Self {
        Self::factory(
            id,
            title,
            description,
            keywords,
            scope,
            owner,
            GENERIC_PAGE_FACTORY_KEY,
        )
    }

    pub const fn source(
        mut self,
        source_id: &'static str,
        key: &'static str,
        bundle: &'static str,
    ) -> Self {
        self.source_id = Some(source_id);
        self.key = Some(key);
        self.bundle = Some(bundle);
        self
    }

    pub const fn source_id(mut self, source_id: &'static str) -> Self {
        self.source_id = Some(source_id);
        self
    }

    pub const fn parent(mut self, parent_id: &'static str) -> Self {
        self.parent_id = Some(parent_id);
        self
    }

    pub const fn under_group(mut self, group_id: &'static str) -> Self {
        self.group_id = Some(group_id);
        self
    }

    pub const fn slot(mut self, slot: &'static str) -> Self {
        self.slot = Some(slot);
        self
    }

    pub const fn weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }

    pub const fn non_default_project(mut self) -> Self {
        self.non_default_project = true;
        self
    }

    pub const fn dynamic(mut self) -> Self {
        self.dynamic = true;
        self
    }

    pub const fn provider(mut self, provider: &'static str) -> Self {
        self.provider = Some(provider);
        self
    }

    pub const fn children_ep(mut self, name: &'static str) -> Self {
        self.children_ep_name = Some(name);
        self
    }

    pub const fn children_provider(mut self, key: &'static str) -> Self {
        self.children_provider = Some(key);
        self
    }

    pub fn factory_key(&self) -> &'static str {
        match self.kind {
            BuiltinPageKind::Group => "",
            BuiltinPageKind::Factory(key) => key,
        }
    }

    pub fn to_registered_page(&self) -> RegisteredPage {
        let mut ep = ConfigurableEP::new(self.id, self.title)
            .with_description(self.description)
            .with_keywords(self.keywords.iter().copied())
            .in_scope(self.scope)
            .with_group_weight(self.weight);
        if let Some(parent_id) = self.parent_id {
            ep = ep.with_parent(parent_id);
        }
        if let Some(group_id) = self.group_id {
            ep = ep.with_group(group_id);
        }
        if let Some(slot) = self.slot {
            ep = ep.with_slot(slot);
        }
        if self.non_default_project {
            ep = ep.non_default_project();
        }
        if self.dynamic {
            ep = ep.dynamic();
        }
        if let Some(provider) = self.provider {
            ep = ep.with_provider(provider);
        }
        if let Some(children_provider) = self.children_provider {
            ep = ep.with_children_provider(children_provider);
        }
        if let Some(children_ep_name) = self.children_ep_name {
            ep = ep.with_children_ep(children_ep_name);
        }
        ep = match self.kind {
            BuiltinPageKind::Group => ep.as_group(),
            BuiltinPageKind::Factory(key) => ep.with_factory_key(key),
        };
        RegisteredPage {
            owner: self.owner.to_settings_owner(),
            descriptor: ep,
        }
    }
}

/// 全部内置分组（转换为平台注册项）。
pub fn registered_groups() -> Vec<RegisteredGroup> {
    BUILTIN_GROUPS
        .iter()
        .map(BuiltinGroupDescriptor::to_registered_group)
        .collect()
}

/// IDE 自有内置页面（不含 bundled plugin 页与插件 crate 贡献页）。
pub fn registered_ide_pages() -> Vec<RegisteredPage> {
    BUILTIN_PAGES
        .iter()
        .map(BuiltinPageDescriptor::to_registered_page)
        .collect()
}

/// bundled plugin 拥有的静态描述符页（按 Community plugin id 归属）。
pub fn registered_bundled_plugin_pages() -> Vec<RegisteredPage> {
    BUNDLED_PLUGIN_PAGES
        .iter()
        .map(BuiltinPageDescriptor::to_registered_page)
        .collect()
}

/// IDE 自有 + bundled plugin 静态页面（插件 crate 通过扩展点贡献的页面不在此表）。
pub fn registered_pages() -> Vec<RegisteredPage> {
    let mut pages = registered_ide_pages();
    pages.extend(registered_bundled_plugin_pages());
    pages
}

/// 内置目录声明的页面工厂 key 集合（含通用页工厂与 SchemaForm 工厂）。
pub fn known_factory_keys() -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    keys.insert(GENERIC_PAGE_FACTORY_KEY.to_string());
    keys.insert(keyide_platform::ui::settings::SCHEMA_FORM_FACTORY_KEY.to_string());
    keys.insert(keyide_platform::ui::settings::GROUP_OVERVIEW_FACTORY_KEY.to_string());
    for page in BUILTIN_PAGES
        .iter()
        .chain(BUNDLED_PLUGIN_PAGES.iter())
        .chain(VCS_HUB_CHILDREN.iter())
    {
        if let BuiltinPageKind::Factory(key) = page.kind {
            keys.insert(key.to_string());
        }
    }
    keys
}

/// 内置目录的工厂/provider 登记表：所有内置工厂 key 与描述符声明的 provider key
/// 在静态 Community 目录中视为可用（真实动态显隐在 SET-6 接入运行时可用性）。
pub fn providers() -> SettingsProviders {
    let mut providers = SettingsProviders::new();
    for key in known_factory_keys() {
        providers.register_factory(key);
    }
    for page in BUILTIN_PAGES
        .iter()
        .chain(BUNDLED_PLUGIN_PAGES.iter())
        .chain(VCS_HUB_CHILDREN.iter())
    {
        if let Some(provider) = page.provider {
            providers.register_provider(provider, |_| true);
        }
        if let Some(provider) = page.children_provider {
            providers.register_provider(provider, |_| true);
        }
    }
    providers.register_children_provider(VCS_HUB_CHILDREN_PROVIDER, |_| vcs_hub_children());
    providers
}
