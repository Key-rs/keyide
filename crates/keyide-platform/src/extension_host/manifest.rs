//! 运行时插件描述符/清单与依赖版本解析（INF-P2.2a）。
//!
//! 进程外插件以 `config/extensions/*.json` 清单描述：稳定 id、显示名、语义版本、宿主 API 版本、
//! 启动命令/环境/工作目录、声明权限与依赖区间。解析只产出纯数据，不启动进程；
//! [`resolve_runtime_plugins`] 负责重复 id、启用/禁用、版本区间、依赖拓扑与循环诊断。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 当前扩展宿主协议版本；清单 `api_version` 必须等于它。
pub const EXTENSION_HOST_API_VERSION: u32 = 1;
/// 配置目录下存放运行时插件清单的子目录。
pub const EXTENSIONS_DIR: &str = "extensions";
const MAX_ID_LEN: usize = 128;

/// 语义化版本（主/次/修订，忽略 `-pre` / `+build` 后缀）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// 解析 `1` / `1.2` / `1.2.3`（可带 `-pre`/`+build` 后缀）。拒绝空串、非数字、超过 3 段。
    pub fn parse(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("版本字符串为空".to_string());
        }
        let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
        if core.is_empty() {
            return Err(format!("版本字符串 `{text}` 缺少主版本号"));
        }
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() > 3 {
            return Err(format!("版本 `{text}` 超过三段数字（major.minor.patch）"));
        }
        let mut numbers = [0u64; 3];
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("版本 `{text}` 的 `{part}` 不是非负整数"));
            }
            numbers[index] = part
                .parse::<u64>()
                .map_err(|_| format!("版本 `{text}` 的 `{part}` 超出范围"))?;
        }
        Ok(Self::new(numbers[0], numbers[1], numbers[2]))
    }

    pub fn display(self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// 闭区间版本要求：`min_version <= actual <= max_version`（缺省一端表示不限）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VersionRange {
    pub min: Option<Version>,
    pub max: Option<Version>,
}

impl VersionRange {
    pub fn new(min: Option<Version>, max: Option<Version>) -> Self {
        Self { min, max }
    }

    pub fn contains(&self, version: Version) -> bool {
        self.min.is_none_or(|min| version >= min) && self.max.is_none_or(|max| version <= max)
    }

    pub fn is_unbounded(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    pub fn describe(&self) -> String {
        match (self.min, self.max) {
            (Some(min), Some(max)) => format!("[{min}, {max}]"),
            (Some(min), None) => format!(">= {min}"),
            (None, Some(max)) => format!("<= {max}"),
            (None, None) => "任意版本".to_string(),
        }
    }
}

/// 宿主进程启动描述。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHostEntry {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<PathBuf>,
}

impl RuntimeHostEntry {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: BTreeMap::new(),
            working_directory: None,
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    pub fn with_working_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(directory.into());
        self
    }
}

/// 外部插件在清单里声明的权限。P2.2a 校验贡献权限匹配；更细粒度的 OS 沙箱在后续切片落地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimePermission {
    Command,
    Settings,
    Language,
    DebugAdapter,
    ProcessSpawn,
    Network,
    FileSystem,
}

impl fmt::Display for RuntimePermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Command => "command",
            Self::Settings => "settings",
            Self::Language => "language",
            Self::DebugAdapter => "debugAdapter",
            Self::ProcessSpawn => "processSpawn",
            Self::Network => "network",
            Self::FileSystem => "fileSystem",
        };
        f.write_str(text)
    }
}

/// 运行时插件依赖（可带闭区间版本要求；可选依赖缺失/禁用/失败时跳过）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeDependency {
    pub id: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_version: Option<String>,
}

impl RuntimeDependency {
    pub fn required(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            optional: false,
            min_version: None,
            max_version: None,
        }
    }

    pub fn optional(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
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

    pub fn version_range(&self) -> Result<VersionRange, String> {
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
        Ok(VersionRange::new(min, max))
    }
}

fn default_api_version() -> u32 {
    EXTENSION_HOST_API_VERSION
}

fn default_enabled() -> bool {
    true
}

/// 运行时插件清单（对应 `config/extensions/<name>.json`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePluginDescriptor {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub entry: RuntimeHostEntry,
    #[serde(default)]
    pub permissions: Vec<RuntimePermission>,
    #[serde(default)]
    pub dependencies: Vec<RuntimeDependency>,
}

impl RuntimePluginDescriptor {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        program: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            api_version: EXTENSION_HOST_API_VERSION,
            description: String::new(),
            enabled: true,
            entry: RuntimeHostEntry::new(program),
            permissions: Vec::new(),
            dependencies: Vec::new(),
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_entry(mut self, entry: RuntimeHostEntry) -> Self {
        self.entry = entry;
        self
    }

    pub fn with_permission(mut self, permission: RuntimePermission) -> Self {
        if !self.permissions.contains(&permission) {
            self.permissions.push(permission);
        }
        self
    }

    pub fn with_dependency(mut self, dependency: RuntimeDependency) -> Self {
        self.dependencies.push(dependency);
        self
    }

    pub fn with_api_version(mut self, api_version: u32) -> Self {
        self.api_version = api_version;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn has_permission(&self, permission: RuntimePermission) -> bool {
        self.permissions.contains(&permission)
    }

    pub fn parsed_version(&self) -> Result<Version, String> {
        Version::parse(&self.version)
            .map_err(|error| format!("插件 {} 的 version 无效: {error}", self.id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Io {
        path: PathBuf,
        message: String,
    },
    Json {
        path: Option<PathBuf>,
        message: String,
    },
    Invalid {
        plugin: String,
        message: String,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "读取运行时插件清单失败 {}: {message}", path.display())
            }
            Self::Json {
                path: Some(path),
                message,
            } => write!(f, "解析运行时插件清单失败 {}: {message}", path.display()),
            Self::Json {
                path: None,
                message,
            } => {
                write!(f, "解析运行时插件清单失败: {message}")
            }
            Self::Invalid { plugin, message } => {
                write!(f, "运行时插件清单 {plugin} 无效: {message}")
            }
        }
    }
}

impl std::error::Error for ManifestError {}

/// 清单校验：id 形状、版本、宿主 API、启动命令非空、依赖 id/版本区间与无重复。
pub fn validate_runtime_descriptor(descriptor: &RuntimePluginDescriptor) -> Result<(), String> {
    if descriptor.id.is_empty() || descriptor.id.len() > MAX_ID_LEN {
        return Err(format!("id 必须非空且长度不超过 {MAX_ID_LEN} 字符"));
    }
    if !descriptor
        .id
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        || !descriptor.id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
    {
        return Err(format!(
            "id `{}` 只能由小写字母/数字/`.`/`_`/`-` 组成且以字母或数字开头",
            descriptor.id
        ));
    }
    if descriptor.name.trim().is_empty() {
        return Err("name 不能为空".to_string());
    }
    descriptor
        .parsed_version()
        .map(|_| ())
        .map_err(|error| error.to_string())?;
    if descriptor.entry.program.trim().is_empty() {
        return Err("entry.program 不能为空".to_string());
    }
    let mut dependency_ids = BTreeSet::new();
    for dependency in &descriptor.dependencies {
        if dependency.id.trim().is_empty() {
            return Err("依赖 id 不能为空".to_string());
        }
        if !dependency_ids.insert(dependency.id.as_str()) {
            return Err(format!("依赖 {} 重复声明", dependency.id));
        }
        let range = dependency.version_range()?;
        if let (Some(min), Some(max)) = (range.min, range.max)
            && min > max
        {
            return Err(format!(
                "依赖 {} 的版本区间下界 {min} 高于上界 {max}",
                dependency.id
            ));
        }
    }
    Ok(())
}

/// 解析并校验一份清单 JSON 文本。
pub fn parse_runtime_manifest(
    text: &str,
    source: Option<&Path>,
) -> Result<RuntimePluginDescriptor, ManifestError> {
    let descriptor: RuntimePluginDescriptor =
        serde_json::from_str(text).map_err(|error| ManifestError::Json {
            path: source.map(Path::to_path_buf),
            message: error.to_string(),
        })?;
    validate_runtime_descriptor(&descriptor).map_err(|message| ManifestError::Invalid {
        plugin: descriptor.id.clone(),
        message,
    })?;
    Ok(descriptor)
}

/// 读取单个清单文件。
pub fn load_runtime_manifest(path: &Path) -> Result<RuntimePluginDescriptor, ManifestError> {
    let text = std::fs::read_to_string(path).map_err(|error| ManifestError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    parse_runtime_manifest(&text, Some(path))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePluginFailure {
    pub plugin: String,
    pub message: String,
}

impl fmt::Display for RuntimePluginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "运行时插件 {}: {}", self.plugin, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestLoadFailure {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for ManifestLoadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

/// 运行时插件版本变化方向（更新管理：本地清单版本升级/降级记录）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimePluginUpdateKind {
    Upgrade,
    Downgrade,
}

/// 一次已持久化记录的运行时插件版本变化。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePluginUpdate {
    pub plugin_id: String,
    pub from_version: String,
    pub to_version: String,
    pub kind: RuntimePluginUpdateKind,
}

impl fmt::Display for RuntimePluginUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let direction = match self.kind {
            RuntimePluginUpdateKind::Upgrade => "升级",
            RuntimePluginUpdateKind::Downgrade => "降级",
        };
        write!(
            f,
            "{}: {} {} → {}",
            self.plugin_id, direction, self.from_version, self.to_version
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManifestLoadReport {
    pub descriptors: Vec<RuntimePluginDescriptor>,
    pub failures: Vec<ManifestLoadFailure>,
    pub updates: Vec<RuntimePluginUpdate>,
}

/// 扫描目录下 `*.json` 清单（按文件名排序；目录不存在视为空，不报错）。
pub fn load_manifest_dir(dir: &Path) -> ManifestLoadReport {
    let mut report = ManifestLoadReport::default();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return report,
        Err(error) => {
            report.failures.push(ManifestLoadFailure {
                path: dir.to_path_buf(),
                message: format!("读取扩展目录失败: {error}"),
            });
            return report;
        }
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    for path in files {
        match load_runtime_manifest(&path) {
            Ok(descriptor) => report.descriptors.push(descriptor),
            Err(error) => report.failures.push(ManifestLoadFailure {
                path: path.clone(),
                message: error.to_string(),
            }),
        }
    }
    report
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimeDisabledReason {
    Descriptor,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledRuntimePlugin {
    pub id: String,
    pub reason: RuntimeDisabledReason,
}

/// 依赖解析结果：`loaded` 按依赖优先拓扑序排列（可依次启动外部宿主）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimePluginResolution {
    pub loaded: Vec<RuntimePluginDescriptor>,
    pub disabled: Vec<DisabledRuntimePlugin>,
    pub failures: Vec<RuntimePluginFailure>,
}

impl RuntimePluginResolution {
    pub fn loaded_ids(&self) -> Vec<&str> {
        self.loaded
            .iter()
            .map(|descriptor| descriptor.id.as_str())
            .collect()
    }

    pub fn is_loaded(&self, id: &str) -> bool {
        self.loaded.iter().any(|descriptor| descriptor.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitState {
    Unvisited,
    Visiting,
    Done,
    Disabled,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisitOutcome {
    Done,
    Disabled,
    Failed,
}

struct Resolver<'a> {
    descriptors: &'a [RuntimePluginDescriptor],
    by_id: HashMap<&'a str, usize>,
    states: Vec<VisitState>,
    reported_failed: BTreeSet<usize>,
    loaded_order: Vec<usize>,
    disabled: Vec<DisabledRuntimePlugin>,
    failures: Vec<RuntimePluginFailure>,
    disabled_by_user: &'a BTreeSet<String>,
    host_api_version: u32,
}

impl<'a> Resolver<'a> {
    fn fail(&mut self, index: usize, message: impl Into<String>) {
        self.states[index] = VisitState::Failed;
        if self.reported_failed.insert(index) {
            self.failures.push(RuntimePluginFailure {
                plugin: self.descriptors[index].id.clone(),
                message: message.into(),
            });
        }
    }

    fn descriptor_version(&self, index: usize) -> Option<Version> {
        self.descriptors[index].parsed_version().ok()
    }

    fn visit(&mut self, index: usize, stack: &mut Vec<usize>) -> VisitOutcome {
        match self.states[index] {
            VisitState::Done => return VisitOutcome::Done,
            VisitState::Disabled => return VisitOutcome::Disabled,
            VisitState::Failed => return VisitOutcome::Failed,
            VisitState::Visiting => {
                // 环：把栈上从目标节点起的全部成员标记失败（含当前正在访问的 index）。
                let cycle_start = stack.iter().position(|item| *item == index).unwrap_or(0);
                let cycle: Vec<usize> = stack[cycle_start..].to_vec();
                let names = cycle
                    .iter()
                    .map(|item| self.descriptors[*item].id.as_str())
                    .collect::<Vec<_>>();
                let mut message = format!("依赖循环: {}", names.join(" -> "));
                if let Some(first) = names.first() {
                    message.push_str(&format!(" -> {first}"));
                }
                for member in cycle {
                    self.fail(member, message.clone());
                }
                return VisitOutcome::Failed;
            }
            VisitState::Unvisited => {}
        }

        let descriptor = &self.descriptors[index];
        self.states[index] = VisitState::Visiting;
        stack.push(index);

        if let Err(error) = validate_runtime_descriptor(descriptor) {
            stack.pop();
            self.fail(index, error);
            return VisitOutcome::Failed;
        }
        if descriptor.api_version != self.host_api_version {
            let expected = self.host_api_version;
            let actual = descriptor.api_version;
            stack.pop();
            self.fail(
                index,
                format!("不支持的 Extension Host API 版本 {actual}（宿主支持 {expected}）"),
            );
            return VisitOutcome::Failed;
        }
        if !descriptor.enabled {
            stack.pop();
            self.states[index] = VisitState::Disabled;
            self.disabled.push(DisabledRuntimePlugin {
                id: descriptor.id.clone(),
                reason: RuntimeDisabledReason::Descriptor,
            });
            return VisitOutcome::Disabled;
        }
        if self.disabled_by_user.contains(&descriptor.id) {
            stack.pop();
            self.states[index] = VisitState::Disabled;
            self.disabled.push(DisabledRuntimePlugin {
                id: descriptor.id.clone(),
                reason: RuntimeDisabledReason::User,
            });
            return VisitOutcome::Disabled;
        }

        let dependencies = descriptor.dependencies.clone();
        let version = self.descriptor_version(index);
        for dependency in &dependencies {
            let optional = dependency.optional;
            let Some(&dependency_index) = self.by_id.get(dependency.id.as_str()) else {
                if !optional {
                    stack.pop();
                    self.fail(index, format!("缺少必需依赖 {}", dependency.id));
                    return VisitOutcome::Failed;
                }
                continue;
            };
            if dependency_index == index {
                stack.pop();
                self.fail(
                    index,
                    format!("依赖循环: {} -> {}", descriptor.id, descriptor.id),
                );
                return VisitOutcome::Failed;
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
                        stack.pop();
                        self.fail(
                            index,
                            format!(
                                "依赖 {} 的版本 {} 不满足要求 {}",
                                dependency.id,
                                dependency_version,
                                range.describe()
                            ),
                        );
                        return VisitOutcome::Failed;
                    }
                }
                VisitOutcome::Disabled => {
                    if !optional {
                        stack.pop();
                        self.fail(index, format!("依赖的插件 {} 已禁用", dependency.id));
                        return VisitOutcome::Failed;
                    }
                }
                VisitOutcome::Failed => {
                    if !optional {
                        stack.pop();
                        self.fail(index, format!("依赖的插件 {} 未装载", dependency.id));
                        return VisitOutcome::Failed;
                    }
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

/// 解析运行时插件清单集合：重复 id（首个生效/其余失败）、禁用（用户/描述符）、API 版本、
/// 依赖缺失/禁用/失败、闭区间版本、循环依赖；产出依赖优先的装载顺序。
pub fn resolve_runtime_plugins(
    descriptors: &[RuntimePluginDescriptor],
    disabled_by_user: &BTreeSet<String>,
    host_api_version: u32,
) -> RuntimePluginResolution {
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    let mut duplicate_failures = Vec::new();
    let mut duplicate_states = BTreeMap::new();
    for (index, descriptor) in descriptors.iter().enumerate() {
        if by_id.contains_key(descriptor.id.as_str()) {
            duplicate_states.insert(index, VisitState::Failed);
            duplicate_failures.push(RuntimePluginFailure {
                plugin: descriptor.id.clone(),
                message: "运行时插件 id 重复声明（同一 id 仅首次声明生效）".to_string(),
            });
        } else {
            by_id.insert(descriptor.id.as_str(), index);
        }
    }
    let mut resolver = Resolver {
        descriptors,
        by_id,
        states: vec![VisitState::Unvisited; descriptors.len()],
        reported_failed: BTreeSet::new(),
        loaded_order: Vec::new(),
        disabled: Vec::new(),
        failures: duplicate_failures,
        disabled_by_user,
        host_api_version,
    };
    for (index, state) in duplicate_states {
        resolver.states[index] = state;
        resolver.reported_failed.insert(index);
    }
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
    RuntimePluginResolution {
        loaded,
        disabled: resolver.disabled,
        failures: resolver.failures,
    }
}
