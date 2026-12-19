//! 编译期插件内核（PLG-1 模块拆分）：统一目录解析 + 插件上下文（窄能力访问）+
//! 插件生命周期作用域。`PluginCatalog` 同时承载内置与运行时描述符，解析规则统一。

pub mod catalog;
pub mod context;
pub mod descriptor;
pub mod scope;

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};

use crate::application::{Application, Project};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

pub use catalog::{
    CatalogDependency, CatalogDescriptor, CatalogResolution, PluginCatalog, PluginOrigin,
};
pub use context::{PluginContext, PluginHost};
pub use descriptor::{
    DisabledPlugin, DisabledReason, Plugin, PluginDependency, PluginDescriptor, PluginFailure,
    PluginId, PluginLoadReport,
};
pub use scope::PluginScope;

/// 持久化的用户禁用插件 id 列表（JSON 字符串数组）。
pub const PLUGIN_DISABLED_SETTING_KEY: &str = "plugins.disabled";

const PLUGIN_HOST_ID: PluginId = PluginId("keyide.plugin-host");

fn plugin_disabled_key() -> SettingKey<Vec<String>> {
    SettingKey::new(
        PLUGIN_DISABLED_SETTING_KEY,
        "plugin-system",
        SettingScope::Application,
        Vec::new(),
    )
}

fn ensure_plugin_state(settings: &SettingsService) -> Result<(), SettingsError> {
    if !settings.is_registered(PLUGIN_DISABLED_SETTING_KEY) {
        settings.register(&plugin_disabled_key())?;
    }
    Ok(())
}

/// 读取持久化的用户禁用插件 id（排序去重）。旧裸 JSON 数组按 v0 兼容读取。
pub fn disabled_plugin_ids(settings: &SettingsService) -> Result<Vec<String>, SettingsError> {
    ensure_plugin_state(settings)?;
    let ids: Vec<String> = settings.get(&plugin_disabled_key())?;
    let unique: BTreeSet<String> = ids.into_iter().collect();
    Ok(unique.into_iter().collect())
}

fn read_disabled_set(settings: &SettingsService) -> Result<BTreeSet<String>, SettingsError> {
    Ok(disabled_plugin_ids(settings)?.into_iter().collect())
}

/// 查询插件是否未被用户禁用；缺省为启用。
pub fn is_plugin_enabled(settings: &SettingsService, id: &str) -> Result<bool, SettingsError> {
    Ok(!read_disabled_set(settings)?.contains(id))
}

/// 持久化启用/禁用状态；幂等，无变化时不写盘。
pub fn set_plugin_enabled(
    settings: &SettingsService,
    id: &str,
    enabled: bool,
) -> Result<(), SettingsError> {
    let mut disabled = read_disabled_set(settings)?;
    let changed = if enabled {
        disabled.remove(id)
    } else {
        disabled.insert(id.to_owned())
    };
    if !changed {
        return Ok(());
    }
    let ids: Vec<String> = disabled.into_iter().collect();
    ensure_plugin_state(settings)?;
    settings.set(&plugin_disabled_key(), ids)
}

/// 装载一组应用插件：先通过统一 `PluginCatalog` 校验依赖并拓扑排序，再按依赖顺序调用
/// `contribute`；每个成功装载的插件建立 `PluginScope` 并登记到 Application。
pub fn load_plugins(application: &Application, plugins: &[&dyn Plugin]) -> PluginLoadReport {
    load_plugins_for(LoadTarget::Application(application), plugins)
}

/// 装载一组工程插件：贡献落在该工程的扩展注册表/服务容器；启用状态沿用应用设置。
pub fn load_project_plugins(project: &Project, plugins: &[&dyn Plugin]) -> PluginLoadReport {
    load_plugins_for(LoadTarget::Project(project), plugins)
}

#[derive(Clone, Copy)]
enum LoadTarget<'a> {
    Application(&'a Application),
    Project(&'a Project),
}

impl<'a> LoadTarget<'a> {
    fn application(self) -> &'a Application {
        match self {
            Self::Application(application) => application,
            Self::Project(project) => project.application(),
        }
    }

    fn context(self, plugin: PluginId) -> PluginContext<'a> {
        match self {
            Self::Application(application) => PluginContext::new_application(application, plugin),
            Self::Project(project) => PluginContext::new_project(project, plugin),
        }
    }

    fn store_scope(self, scope: PluginScope) {
        match self {
            Self::Application(application) => application.store_plugin_scope(scope),
            Self::Project(project) => project.store_plugin_scope(scope),
        }
    }

    fn dispose_scope(self, plugin: PluginId) {
        match self {
            Self::Application(application) => {
                application.dispose_plugin_scope(plugin);
            }
            Self::Project(project) => {
                project.dispose_plugin_scope(plugin);
            }
        }
    }
}

fn load_plugins_for<'a, 'p>(
    target: LoadTarget<'a>,
    plugins: &'p [&'p dyn Plugin],
) -> PluginLoadReport {
    let settings = target.application().settings_service();
    let mut failures = Vec::new();
    let disabled_by_user = match read_disabled_set(settings) {
        Ok(disabled) => disabled,
        Err(err) => {
            failures.push(PluginFailure {
                plugin: PLUGIN_HOST_ID,
                message: format!("读取插件启用状态失败: {err}"),
            });
            BTreeSet::new()
        }
    };

    let descriptors: Vec<PluginDescriptor> =
        plugins.iter().map(|plugin| plugin.descriptor()).collect();
    let mut catalog = PluginCatalog::new();
    catalog.add_builtins(descriptors.iter().cloned());
    let resolution = catalog.resolve(&disabled_by_user, 0);

    let mut by_id: HashMap<PluginId, usize> = HashMap::new();
    for (index, descriptor) in descriptors.iter().enumerate() {
        by_id.entry(descriptor.id).or_insert(index);
    }

    let mut report = PluginLoadReport {
        loaded: Vec::new(),
        disabled: resolution.disabled,
        failures,
    };
    report.failures.extend(resolution.failures);

    for loaded in resolution.loaded {
        if loaded.origin != PluginOrigin::Builtin {
            continue;
        }
        let Some(&index) = by_id.get(&loaded.id) else {
            continue;
        };
        let descriptor = descriptors[index].clone();
        // 重装同名插件前先释放旧 scope，避免旧清理回调按 owner 误删本次新贡献。
        target.dispose_scope(descriptor.id);
        let mut context = target.context(descriptor.id);
        plugins[index].contribute(&mut context);
        let scope = context.scope().clone();
        let plugin_failures = context.into_failures();
        target.store_scope(scope);
        report.failures.extend(plugin_failures);
        report.loaded.push(descriptor);
    }
    report
}
