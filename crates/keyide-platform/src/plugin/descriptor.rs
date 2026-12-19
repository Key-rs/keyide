//! 插件稳定描述符与失败/禁用记录（无 GPUI、无具体语言/产品依赖）。

use std::collections::HashSet;
use std::fmt;
use std::sync::{Mutex, OnceLock};

use crate::plugin::PluginContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(pub &'static str);

impl PluginId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// 运行时插件（进程外 Extension Host）的 id 驻留：同一字符串全局复用同一 `'static str`，
    /// 让既有编译期 `PluginId(&'static str)` 契约与扩展点条目元数据无需改形状即可承载外部插件。
    pub fn interned(id: &str) -> Self {
        if id.is_empty() {
            return Self("");
        }
        static INTERNED: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let mut set = INTERNED
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(existing) = set.get(id) {
            return Self(existing);
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        set.insert(leaked);
        Self(leaked)
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// 一条插件依赖；可带最低版本约束，可选依赖缺失/禁用/失败时不阻断本插件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDependency {
    pub id: PluginId,
    pub optional: bool,
    pub min_version: Option<&'static str>,
}

impl PluginDependency {
    pub fn required(id: &'static str) -> Self {
        Self {
            id: PluginId(id),
            optional: false,
            min_version: None,
        }
    }

    pub fn optional(id: &'static str) -> Self {
        Self {
            id: PluginId(id),
            optional: true,
            min_version: None,
        }
    }

    pub fn with_min_version(mut self, minimum: &'static str) -> Self {
        self.min_version = Some(minimum);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: PluginId,
    pub name: &'static str,
    pub version: &'static str,
    pub dependencies: Vec<PluginDependency>,
    pub enabled: bool,
}

impl PluginDescriptor {
    pub fn new(id: &'static str, name: &'static str, version: &'static str) -> Self {
        Self {
            id: PluginId(id),
            name,
            version,
            dependencies: Vec::new(),
            enabled: true,
        }
    }

    pub fn depends_on(mut self, dependency: &'static str) -> Self {
        self.dependencies
            .push(PluginDependency::required(dependency));
        self
    }

    pub fn depends_on_version(
        mut self,
        dependency: &'static str,
        minimum_version: &'static str,
    ) -> Self {
        self.dependencies
            .push(PluginDependency::required(dependency).with_min_version(minimum_version));
        self
    }

    pub fn optionally_depends_on(mut self, dependency: &'static str) -> Self {
        self.dependencies
            .push(PluginDependency::optional(dependency));
        self
    }

    pub fn optionally_depends_on_version(
        mut self,
        dependency: &'static str,
        minimum_version: &'static str,
    ) -> Self {
        self.dependencies
            .push(PluginDependency::optional(dependency).with_min_version(minimum_version));
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// 一个编译期插件：声明自己的描述符，在 `contribute` 里声明扩展点 / 注册贡献 / 注册服务。
pub trait Plugin {
    fn descriptor(&self) -> PluginDescriptor;
    fn contribute(&self, context: &mut PluginContext<'_>);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginFailure {
    pub plugin: PluginId,
    pub message: String,
}

impl fmt::Display for PluginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "插件 {}: {}", self.plugin, self.message)
    }
}

impl std::error::Error for PluginFailure {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledReason {
    /// 插件描述符里声明的 `disabled()`。
    Descriptor,
    /// 用户在持久化设置里禁用。
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisabledPlugin {
    pub id: PluginId,
    pub reason: DisabledReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginLoadReport {
    pub loaded: Vec<PluginDescriptor>,
    pub disabled: Vec<DisabledPlugin>,
    pub failures: Vec<PluginFailure>,
}

impl PluginLoadReport {
    pub fn disabled_reason(&self, id: PluginId) -> Option<DisabledReason> {
        self.disabled
            .iter()
            .find(|disabled| disabled.id == id)
            .map(|disabled| disabled.reason)
    }
}
