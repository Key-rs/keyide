//! 统一插件目录与依赖解析（PLG-1）：内置插件与运行时插件共用一套描述符、
//! 重复/禁用/API 版本/依赖/optional/版本区间/循环诊断与拓扑装载顺序。

use std::collections::{BTreeSet, HashMap};

use crate::plugin::descriptor::{
    DisabledPlugin, DisabledReason, PluginDependency, PluginDescriptor, PluginFailure, PluginId,
};
use crate::version::{Version, VersionRange};

/// 插件形态：编译期内置静态插件 / 进程外运行时插件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PluginOrigin {
    Builtin,
    Runtime,
    /// 纯数据语言包插件（UI 本地化，不启动进程）。
    LanguagePack,
}

/// 统一依赖形状（版本约束以原始字符串保存，解析失败在 resolve 时形成诊断）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogDependency {
    pub id: PluginId,
    pub optional: bool,
    pub min_version: Option<String>,
    pub max_version: Option<String>,
}

impl CatalogDependency {
    pub fn from_builtin(dependency: &PluginDependency) -> Self {
        Self {
            id: dependency.id,
            optional: dependency.optional,
            min_version: dependency.min_version.map(str::to_owned),
            max_version: None,
        }
    }

    pub fn required(id: PluginId) -> Self {
        Self {
            id,
            optional: false,
            min_version: None,
            max_version: None,
        }
    }

    pub fn optional(id: PluginId) -> Self {
        Self {
            id,
            optional: true,
            min_version: None,
            max_version: None,
        }
    }

    pub fn with_min_version(mut self, minimum: impl Into<String>) -> Self {
        self.min_version = Some(minimum.into());
        self
    }

    pub fn with_max_version(mut self, maximum: impl Into<String>) -> Self {
        self.max_version = Some(maximum.into());
        self
    }

    fn version_range(&self) -> Result<VersionRange, String> {
        let min = self
            .min_version
            .as_deref()
            .map(Version::parse)
            .transpose()
            .map_err(|error| format!("依赖 {} 的 min_version 无效: {error}", self.id))?;
        let max = self
            .max_version
            .as_deref()
            .map(Version::parse)
            .transpose()
            .map_err(|error| format!("依赖 {} 的 max_version 无效: {error}", self.id))?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!(
                "依赖 {} 的版本区间下界 {} 高于上界 {}",
                self.id, min, max
            ));
        }
        Ok(VersionRange::new(min, max))
    }
}

/// 目录中一个插件的统一元数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogDescriptor {
    pub id: PluginId,
    pub name: String,
    pub version: String,
    pub origin: PluginOrigin,
    pub enabled: bool,
    pub dependencies: Vec<CatalogDependency>,
    /// 运行时插件填写宿主 API 版本；内置插件为 `None`（不参与 API 版本校验）。
    pub api_version: Option<u32>,
    /// 运行时清单校验错误（在解析时作为该插件失败诊断，不阻止其它插件解析）。
    pub validation_error: Option<String>,
}

impl CatalogDescriptor {
    pub fn from_builtin(descriptor: &PluginDescriptor) -> Self {
        Self {
            id: descriptor.id,
            name: descriptor.name.to_string(),
            version: descriptor.version.to_string(),
            origin: PluginOrigin::Builtin,
            enabled: descriptor.enabled,
            dependencies: descriptor
                .dependencies
                .iter()
                .map(CatalogDependency::from_builtin)
                .collect(),
            api_version: None,
            validation_error: None,
        }
    }

    pub fn with_dependency(mut self, dependency: CatalogDependency) -> Self {
        self.dependencies.push(dependency);
        self
    }

    pub fn with_api_version(mut self, api_version: u32) -> Self {
        self.api_version = Some(api_version);
        self
    }

    /// 从平台发现的纯数据语言包生成统一插件目录条目。
    pub fn from_language_pack(pack: &crate::i18n::LanguagePackDescriptor) -> Self {
        Self {
            id: PluginId::interned(&pack.id),
            name: pack.name.clone(),
            version: pack.version.clone(),
            origin: PluginOrigin::LanguagePack,
            enabled: pack.enabled,
            dependencies: Vec::new(),
            api_version: None,
            validation_error: None,
        }
    }

    pub fn with_validation_error(mut self, error: impl Into<String>) -> Self {
        self.validation_error = Some(error.into());
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// 统一目录解析结果：`loaded` 为依赖优先拓扑序。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogResolution {
    pub loaded: Vec<CatalogDescriptor>,
    pub disabled: Vec<DisabledPlugin>,
    pub failures: Vec<PluginFailure>,
}

impl CatalogResolution {
    pub fn loaded_ids(&self) -> Vec<PluginId> {
        self.loaded.iter().map(|descriptor| descriptor.id).collect()
    }

    pub fn is_loaded(&self, id: PluginId) -> bool {
        self.loaded.iter().any(|descriptor| descriptor.id == id)
    }
}

/// 统一插件目录：收集内置/运行时描述符并解析依赖。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginCatalog {
    descriptions: Vec<CatalogDescriptor>,
}

impl PluginCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条描述符（重复 id 由 [`Self::resolve`] 统一诊断）。
    pub fn add(&mut self, descriptor: CatalogDescriptor) {
        self.descriptions.push(descriptor);
    }

    /// 追加内置插件描述符。
    pub fn add_builtins(&mut self, descriptors: impl IntoIterator<Item = PluginDescriptor>) {
        self.descriptions.extend(
            descriptors
                .into_iter()
                .map(|descriptor| CatalogDescriptor::from_builtin(&descriptor)),
        );
    }

    /// 用新的内置描述符集合替换目录中原有 Builtin 条目（保留 Runtime 条目）。
    pub fn replace_builtins(&mut self, descriptors: impl IntoIterator<Item = PluginDescriptor>) {
        self.descriptions
            .retain(|descriptor| descriptor.origin != PluginOrigin::Builtin);
        self.add_builtins(descriptors);
    }

    /// 同步一批内置插件描述符：按 id 替换目录中已有的 Builtin 条目（保留其它 id 与 Runtime），
    /// 同一批内重复 id 原样保留交由解析阶段诊断。
    pub fn update_builtins(&mut self, descriptors: impl IntoIterator<Item = PluginDescriptor>) {
        let incoming: Vec<PluginDescriptor> = descriptors.into_iter().collect();
        let ids: BTreeSet<PluginId> = incoming.iter().map(|descriptor| descriptor.id).collect();
        self.descriptions.retain(|descriptor| {
            !(descriptor.origin == PluginOrigin::Builtin && ids.contains(&descriptor.id))
        });
        self.add_builtins(incoming);
    }

    /// 追加运行时插件描述符（保留 Runtime origin 及 api_version 元数据）。
    /// 追加语言包插件描述符（保留 `LanguagePack` origin，不参与进程装载）。
    pub fn add_language_packs(&mut self, descriptors: impl IntoIterator<Item = CatalogDescriptor>) {
        self.descriptions.extend(
            descriptors
                .into_iter()
                .filter(|descriptor| descriptor.origin == PluginOrigin::LanguagePack),
        );
    }

    pub fn add_runtime(&mut self, descriptors: impl IntoIterator<Item = CatalogDescriptor>) {
        self.descriptions.extend(
            descriptors
                .into_iter()
                .filter(|descriptor| descriptor.origin == PluginOrigin::Runtime),
        );
    }

    pub fn descriptors(&self) -> &[CatalogDescriptor] {
        &self.descriptions
    }

    /// 统一解析：重复 id（首个生效/其余失败）、禁用（描述符/用户）、运行时 API 版本、
    /// 依赖缺失/禁用/失败、可选项跳过、版本区间与循环依赖。
    pub fn resolve(
        &self,
        disabled_by_user: &BTreeSet<String>,
        host_api_version: u32,
    ) -> CatalogResolution {
        self.resolve_supported(disabled_by_user, &[host_api_version])
    }

    /// 同 [`Self::resolve`]，但宿主支持一组 API 版本（PLG-2：v1 兼容 + v2）。
    pub fn resolve_supported(
        &self,
        disabled_by_user: &BTreeSet<String>,
        supported_api_versions: &[u32],
    ) -> CatalogResolution {
        let descriptors = &self.descriptions;
        let mut by_id: HashMap<PluginId, usize> = HashMap::new();
        let mut states = vec![VisitState::Unvisited; descriptors.len()];
        let mut failures = Vec::new();
        let mut reported = BTreeSet::new();
        let mut duplicate_indices = Vec::new();
        for (index, descriptor) in descriptors.iter().enumerate() {
            match by_id.entry(descriptor.id) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(index);
                }
                std::collections::hash_map::Entry::Occupied(_) => {
                    states[index] = VisitState::Failed;
                    duplicate_indices.push(index);
                }
            }
        }
        for index in duplicate_indices {
            failures.push(PluginFailure {
                plugin: descriptors[index].id,
                message: format!("插件 id 重复: {}", descriptors[index].id),
            });
            reported.insert(index);
        }

        let mut resolver = Resolver {
            descriptors,
            by_id,
            states,
            reported,
            failures,
            disabled: Vec::new(),
            loaded_order: Vec::new(),
            disabled_by_user,
            supported_api_versions,
        };
        let mut stack = Vec::new();
        for index in 0..descriptors.len() {
            if resolver.states[index] == VisitState::Unvisited {
                resolver.visit(index, &mut stack);
            }
        }
        let loaded = resolver
            .loaded_order
            .iter()
            .map(|index| descriptors[*index].clone())
            .collect();
        CatalogResolution {
            loaded,
            disabled: resolver.disabled,
            failures: resolver.failures,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitState {
    Unvisited,
    Visiting,
    Done,
    Failed,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitOutcome {
    Done,
    Disabled,
    Failed,
}

struct Resolver<'a> {
    descriptors: &'a [CatalogDescriptor],
    by_id: HashMap<PluginId, usize>,
    states: Vec<VisitState>,
    reported: BTreeSet<usize>,
    failures: Vec<PluginFailure>,
    disabled: Vec<DisabledPlugin>,
    loaded_order: Vec<usize>,
    disabled_by_user: &'a BTreeSet<String>,
    supported_api_versions: &'a [u32],
}

impl<'a> Resolver<'a> {
    fn fail(&mut self, index: usize, message: impl Into<String>) {
        self.states[index] = VisitState::Failed;
        if self.reported.insert(index) {
            self.failures.push(PluginFailure {
                plugin: self.descriptors[index].id,
                message: message.into(),
            });
        }
    }

    fn descriptor_version(&self, index: usize) -> Option<Version> {
        Version::parse(&self.descriptors[index].version).ok()
    }

    fn visit(&mut self, index: usize, stack: &mut Vec<usize>) -> VisitOutcome {
        match self.states[index] {
            VisitState::Done => return VisitOutcome::Done,
            VisitState::Failed => return VisitOutcome::Failed,
            VisitState::Disabled => return VisitOutcome::Disabled,
            VisitState::Visiting => {
                let cycle_start = stack.iter().position(|item| *item == index).unwrap_or(0);
                let cycle: Vec<usize> = stack[cycle_start..].to_vec();
                for member in cycle {
                    let member_id = self.descriptors[member].id;
                    self.fail(member, format!("插件 {member_id} 存在循环依赖"));
                }
                return VisitOutcome::Failed;
            }
            VisitState::Unvisited => {}
        }

        let descriptor = self.descriptors[index].clone();
        self.states[index] = VisitState::Visiting;
        stack.push(index);

        if let Some(error) = &descriptor.validation_error {
            stack.pop();
            self.fail(index, error.clone());
            return VisitOutcome::Failed;
        }
        if let Some(actual) = descriptor.api_version
            && !self.supported_api_versions.contains(&actual)
        {
            stack.pop();
            let supported = self
                .supported_api_versions
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join("/");
            self.fail(
                index,
                format!("不支持的 Extension Host API 版本 {actual}（宿主支持 {supported}）"),
            );
            return VisitOutcome::Failed;
        }
        if !descriptor.enabled {
            stack.pop();
            self.states[index] = VisitState::Disabled;
            self.disabled.push(DisabledPlugin {
                id: descriptor.id,
                reason: DisabledReason::Descriptor,
            });
            return VisitOutcome::Disabled;
        }
        if self.disabled_by_user.contains(descriptor.id.0) {
            stack.pop();
            self.states[index] = VisitState::Disabled;
            self.disabled.push(DisabledPlugin {
                id: descriptor.id,
                reason: DisabledReason::User,
            });
            return VisitOutcome::Disabled;
        }

        let dependencies = descriptor.dependencies.clone();
        let version = self.descriptor_version(index);
        for dependency in &dependencies {
            let optional = dependency.optional;
            let Some(&dependency_index) = self.by_id.get(&dependency.id) else {
                if optional {
                    continue;
                }
                stack.pop();
                self.fail(
                    index,
                    format!("插件 {} 依赖缺失的插件 {}", descriptor.id, dependency.id),
                );
                return VisitOutcome::Failed;
            };
            if dependency_index == index {
                stack.pop();
                self.fail(
                    index,
                    format!("依赖循环: {} -> {}", descriptor.id, descriptor.id),
                );
                return VisitOutcome::Failed;
            }
            if optional && self.states[dependency_index] == VisitState::Visiting {
                continue;
            }
            match self.visit(dependency_index, stack) {
                VisitOutcome::Done => {
                    let range = match dependency.version_range() {
                        Ok(range) => range,
                        Err(error) => {
                            if optional {
                                continue;
                            }
                            stack.pop();
                            self.fail(index, error);
                            return VisitOutcome::Failed;
                        }
                    };
                    if range.is_unbounded() {
                        continue;
                    }
                    let Some(dependency_version) = self.descriptor_version(dependency_index) else {
                        if optional {
                            continue;
                        }
                        stack.pop();
                        self.fail(index, format!("依赖 {} 的版本无法解析", dependency.id));
                        return VisitOutcome::Failed;
                    };
                    if !range.contains(dependency_version) {
                        if optional {
                            continue;
                        }
                        let message = match (range.min, range.max) {
                            (Some(min), None) => format!(
                                "插件 {} 依赖的插件 {} 版本 {} 低于最低要求 {}",
                                descriptor.id, dependency.id, dependency_version, min
                            ),
                            _ => format!(
                                "插件 {} 依赖的插件 {} 版本 {} 不满足要求 {}",
                                descriptor.id,
                                dependency.id,
                                dependency_version,
                                range.describe()
                            ),
                        };
                        stack.pop();
                        self.fail(index, message);
                        return VisitOutcome::Failed;
                    }
                }
                VisitOutcome::Disabled => {
                    if optional {
                        continue;
                    }
                    stack.pop();
                    self.fail(
                        index,
                        format!("插件 {} 依赖未启用的插件 {}", descriptor.id, dependency.id),
                    );
                    return VisitOutcome::Failed;
                }
                VisitOutcome::Failed => {
                    if optional {
                        continue;
                    }
                    stack.pop();
                    self.fail(
                        index,
                        format!(
                            "插件 {} 依赖的插件 {} 装载失败",
                            descriptor.id, dependency.id
                        ),
                    );
                    return VisitOutcome::Failed;
                }
            }
        }
        stack.pop();
        if version.is_none() {
            self.fail(index, "版本无法解析");
            return VisitOutcome::Failed;
        }
        self.states[index] = VisitState::Done;
        self.loaded_order.push(index);
        VisitOutcome::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime(id: &str, version: &str, dependencies: Vec<CatalogDependency>) -> CatalogDescriptor {
        CatalogDescriptor {
            id: PluginId::interned(id),
            name: id.to_string(),
            version: version.to_string(),
            origin: PluginOrigin::Runtime,
            enabled: true,
            dependencies,
            api_version: Some(1),
            validation_error: None,
        }
    }

    #[test]
    fn mixed_catalog_resolves_runtime_dependency_on_builtin_and_reports_version_errors() {
        let builtin = PluginDescriptor::new("keyide.language-pack", "Language Pack", "1.2.0");
        let mut catalog = PluginCatalog::new();
        catalog.add(CatalogDescriptor::from_builtin(&builtin));
        catalog.add(runtime(
            "dev.language.ext",
            "0.1.0",
            vec![
                CatalogDependency::required(PluginId("keyide.language-pack"))
                    .with_min_version("1.0.0"),
            ],
        ));
        catalog.add(runtime(
            "dev.too-new",
            "0.1.0",
            vec![
                CatalogDependency::required(PluginId("keyide.language-pack"))
                    .with_min_version("2.0.0"),
            ],
        ));
        catalog.add(runtime(
            "dev.optional",
            "0.1.0",
            vec![CatalogDependency::optional(PluginId("missing.builtin"))],
        ));
        let resolution = catalog.resolve(&BTreeSet::new(), 1);
        assert_eq!(
            resolution.loaded_ids(),
            vec![
                PluginId("keyide.language-pack"),
                PluginId::interned("dev.language.ext"),
                PluginId::interned("dev.optional")
            ]
        );
        assert!(
            resolution.failures.iter().any(|failure| {
                failure.plugin == PluginId::interned("dev.too-new")
                    && failure.message.contains("2.0.0")
            }),
            "{:?}",
            resolution.failures
        );
    }

    #[test]
    fn mixed_catalog_detects_duplicates_disabled_cycles_and_api_version() {
        let mut catalog = PluginCatalog::new();
        catalog.add_builtins([
            PluginDescriptor::new("base", "Base", "1.0.0"),
            PluginDescriptor::new("base", "Base Duplicate", "2.0.0"),
            PluginDescriptor::new("off", "Off", "1.0.0").disabled(),
        ]);
        catalog.add(runtime(
            "needs.off",
            "1.0.0",
            vec![CatalogDependency::required(PluginId("off"))],
        ));
        catalog.add(runtime("bad.api", "1.0.0", vec![]).with_api_version(9));
        catalog.add(runtime(
            "cycle.a",
            "1.0.0",
            vec![CatalogDependency::required(PluginId::interned("cycle.b"))],
        ));
        catalog.add(runtime(
            "cycle.b",
            "1.0.0",
            vec![CatalogDependency::required(PluginId::interned("cycle.a"))],
        ));
        let resolution = catalog.resolve(&BTreeSet::new(), 1);
        assert!(resolution.is_loaded(PluginId("base")));
        assert_eq!(resolution.disabled.len(), 1);
        assert_eq!(resolution.disabled[0].id, PluginId("off"));
        assert_eq!(resolution.disabled[0].reason, DisabledReason::Descriptor);
        let failed: BTreeSet<PluginId> = resolution
            .failures
            .iter()
            .map(|failure| failure.plugin)
            .collect();
        assert!(failed.contains(&PluginId("base")));
        assert!(failed.contains(&PluginId::interned("needs.off")));
        assert!(failed.contains(&PluginId::interned("bad.api")));
        assert!(failed.contains(&PluginId::interned("cycle.a")));
        assert!(failed.contains(&PluginId::interned("cycle.b")));
        assert!(
            resolution
                .failures
                .iter()
                .any(|failure| failure.message.contains("循环"))
        );
        assert!(
            resolution
                .failures
                .iter()
                .any(|failure| failure.message.contains("API 版本"))
        );
    }
}
