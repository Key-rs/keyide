//! 工程模型数据对象：Module / 内容根 / 源码根 / 依赖 / Library / SDK。
//!
//! 这些类型是外部构建系统导入与 Project View 的中性契约，不依赖 GPUI 或任何构建系统。

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 模块（IDE 的编译/依赖单位；外部工程模型中的一个目标映射为一个 Module）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleKind {
    Executable,
    Library,
    Unknown,
}

/// 源码根分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceRootKind {
    Main,
    Test,
    /// 构建生成目录（如 `build/`、自动生成的源码根）。
    Generated,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceRoot {
    pub path: PathBuf,
    pub kind: SourceRootKind,
}

impl SourceRoot {
    pub fn main(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            kind: SourceRootKind::Main,
        }
    }

    pub fn test(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            kind: SourceRootKind::Test,
        }
    }

    pub fn generated(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            kind: SourceRootKind::Generated,
        }
    }
}

/// 模块的内容根：包含源码根与排除目录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentRoot {
    pub path: PathBuf,
    #[serde(default)]
    pub source_roots: Vec<SourceRoot>,
    #[serde(default)]
    pub excluded: Vec<PathBuf>,
}

impl ContentRoot {
    pub fn new(path: impl Into<PathBuf>, source_roots: Vec<SourceRoot>) -> Self {
        Self {
            path: path.into(),
            source_roots,
            excluded: Vec::new(),
        }
    }

    pub fn with_excluded(mut self, excluded: impl IntoIterator<Item = PathBuf>) -> Self {
        self.excluded = excluded.into_iter().collect();
        self
    }
}

/// 依赖作用域（对齐 IntelliJ OrderEntry 的 scope 概念）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyScope {
    #[default]
    Compile,
    Runtime,
    Test,
    Provided,
}

/// 模块依赖项：其它模块、库或 SDK。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrderEntry {
    Module { id: String, scope: DependencyScope },
    Library { id: String, scope: DependencyScope },
    Sdk,
}

impl OrderEntry {
    pub fn module(id: impl Into<String>) -> Self {
        Self::Module {
            id: id.into(),
            scope: DependencyScope::Compile,
        }
    }

    pub fn library(id: impl Into<String>) -> Self {
        Self::Library {
            id: id.into(),
            scope: DependencyScope::Compile,
        }
    }

    pub fn with_scope(mut self, next: DependencyScope) -> Self {
        match &mut self {
            Self::Module { scope, .. } | Self::Library { scope, .. } => *scope = next,
            Self::Sdk => {}
        }
        self
    }
}

/// 工程模块。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub id: String,
    pub name: String,
    #[serde(default = "default_module_kind")]
    pub kind: ModuleKind,
    #[serde(default)]
    pub content_roots: Vec<ContentRoot>,
    #[serde(default)]
    pub dependencies: Vec<OrderEntry>,
}

fn default_module_kind() -> ModuleKind {
    ModuleKind::Unknown
}

impl Module {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: ModuleKind,
        content_roots: Vec<ContentRoot>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            content_roots,
            dependencies: Vec::new(),
        }
    }

    pub fn with_dependencies(mut self, dependencies: Vec<OrderEntry>) -> Self {
        self.dependencies = dependencies;
        self
    }
}

/// 工程级库（第三方库/预编译库的根目录集合）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub roots: Vec<PathBuf>,
}

impl Library {
    pub fn new(id: impl Into<String>, name: impl Into<String>, roots: Vec<PathBuf>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            roots,
        }
    }
}

/// 工程 SDK / 工具链描述。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sdk {
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub path: Option<PathBuf>,
}

impl Sdk {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: None,
            path: None,
        }
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }
}

/// 一次导入产出的不可变工程模型快照。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectModelSnapshot {
    #[serde(default)]
    pub modules: Vec<Module>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub sdk: Option<Sdk>,
}

impl ProjectModelSnapshot {
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty() && self.libraries.is_empty() && self.sdk.is_none()
    }

    pub fn module(&self, id: &str) -> Option<&Module> {
        self.modules.iter().find(|module| module.id == id)
    }

    /// 工程模型投影出的构建目标列表（当前 Module ↔ Target 一一对应）。
    pub fn targets(&self) -> Vec<BuildTarget> {
        BuildTarget::list(self)
    }

    pub fn file_index(&self) -> crate::project_model::ProjectFileIndex {
        crate::project_model::ProjectFileIndex::build(self)
    }
}

/// 构建目标：由工程模型模块投影，供 Targets 面板/构建动作/外部系统共享。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildTarget {
    pub id: String,
    pub name: String,
    #[serde(default = "default_module_kind")]
    pub kind: ModuleKind,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

impl BuildTarget {
    pub fn list(snapshot: &ProjectModelSnapshot) -> Vec<Self> {
        snapshot
            .modules
            .iter()
            .map(|module| Self {
                id: module.id.clone(),
                name: module.name.clone(),
                kind: module.kind,
                dependencies: module
                    .dependencies
                    .iter()
                    .filter_map(|entry| match entry {
                        OrderEntry::Module { id, .. } => Some(id.clone()),
                        OrderEntry::Library { .. } | OrderEntry::Sdk => None,
                    })
                    .collect(),
            })
            .collect()
    }
}

/// 工程模型编辑/持久化错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectModelError {
    Invalid(String),
    DuplicateModule(String),
    ModuleNotFound(String),
    ContentRootNotFound { module: String, root: PathBuf },
    DuplicateLibrary(String),
    DuplicateToolchain(String),
    UnknownToolchain(String),
}

impl fmt::Display for ProjectModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "工程模型无效: {message}"),
            Self::DuplicateModule(id) => write!(f, "模块 `{id}` 已存在"),
            Self::ModuleNotFound(id) => write!(f, "未知模块 `{id}`"),
            Self::ContentRootNotFound { module, root } => {
                write!(f, "模块 `{module}` 没有内容根 {}", root.display())
            }
            Self::DuplicateLibrary(id) => write!(f, "库 `{id}` 已存在"),
            Self::DuplicateToolchain(id) => write!(f, "工具链 `{id}` 已存在"),
            Self::UnknownToolchain(id) => write!(f, "未知工具链 `{id}`"),
        }
    }
}

impl std::error::Error for ProjectModelError {}

/// 工具链注册表条目（跨构建系统的 SDK/Toolchain 信息）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toolchain {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub path: Option<PathBuf>,
}

impl Toolchain {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: None,
            path: None,
        }
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn from_sdk(id: impl Into<String>, sdk: &Sdk) -> Self {
        let mut toolchain = Self::new(id, sdk.name.clone());
        toolchain.version = sdk.version.clone();
        toolchain.path = sdk.path.clone();
        toolchain
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainRegistry {
    #[serde(default)]
    pub toolchains: Vec<Toolchain>,
    #[serde(default)]
    pub active: Option<String>,
}

impl ToolchainRegistry {
    pub fn get(&self, id: &str) -> Option<&Toolchain> {
        self.toolchains.iter().find(|toolchain| toolchain.id == id)
    }

    pub fn active_toolchain(&self) -> Option<&Toolchain> {
        self.active.as_deref().and_then(|id| self.get(id))
    }

    pub fn register(&mut self, toolchain: Toolchain) -> Result<(), ProjectModelError> {
        if toolchain.id.trim().is_empty() || toolchain.name.trim().is_empty() {
            return Err(ProjectModelError::Invalid(
                "工具链 id 与名称不能为空".to_string(),
            ));
        }
        if self.get(&toolchain.id).is_some() {
            return Err(ProjectModelError::DuplicateToolchain(toolchain.id));
        }
        self.toolchains.push(toolchain);
        Ok(())
    }

    pub fn upsert(&mut self, toolchain: Toolchain) {
        if let Some(existing) = self
            .toolchains
            .iter_mut()
            .find(|existing| existing.id == toolchain.id)
        {
            *existing = toolchain;
        } else {
            self.toolchains.push(toolchain);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.toolchains.len();
        self.toolchains.retain(|toolchain| toolchain.id != id);
        if self.active.as_deref() == Some(id) {
            self.active = self
                .toolchains
                .first()
                .map(|toolchain| toolchain.id.clone());
        }
        self.toolchains.len() != before
    }

    pub fn set_active(&mut self, id: Option<&str>) -> Result<(), ProjectModelError> {
        if let Some(id) = id {
            if self.get(id).is_none() {
                return Err(ProjectModelError::UnknownToolchain(id.to_string()));
            }
            self.active = Some(id.to_string());
        } else {
            self.active = None;
        }
        Ok(())
    }
}

/// 持久化的工作区模型：导入结果 + 编辑后的模型 + 来源/产物/工具链注册表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceModel {
    #[serde(default)]
    pub snapshot: ProjectModelSnapshot,
    #[serde(default)]
    pub origin: Option<String>,
    /// 构建系统产出的中性产物路径表（key 由贡献者定义，平台原样保存透传）。
    #[serde(default)]
    pub artifacts: BTreeMap<String, PathBuf>,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// 构建系统声明的生成目录（持久化，供索引/树/语言运行时消费）。
    #[serde(default)]
    pub generated_dirs: Vec<PathBuf>,
    /// 构建系统声明的排除目录（持久化；索引按此过滤）。
    #[serde(default)]
    pub excluded_dirs: Vec<PathBuf>,
    /// 当前选中的构建目标（Module/BuildTarget id）；`None` 表示全部目标。
    #[serde(default)]
    pub selected_target: Option<String>,
    #[serde(default)]
    pub toolchains: ToolchainRegistry,
}

impl WorkspaceModel {
    pub fn new(snapshot: ProjectModelSnapshot) -> Self {
        Self {
            snapshot,
            ..Self::default()
        }
    }

    pub fn from_snapshot(snapshot: ProjectModelSnapshot) -> Self {
        Self::new(snapshot)
    }

    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }

    pub fn with_artifact(mut self, id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        let id = id.into();
        if !id.trim().is_empty() {
            self.artifacts.insert(id, path.into());
        }
        self
    }

    pub fn with_artifacts(mut self, artifacts: BTreeMap<String, PathBuf>) -> Self {
        self.artifacts = artifacts;
        self
    }

    pub fn artifact(&self, id: &str) -> Option<&Path> {
        self.artifacts.get(id).map(PathBuf::as_path)
    }

    pub fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    pub fn with_generated_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.generated_dirs = dirs;
        self
    }

    pub fn with_excluded_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.excluded_dirs = dirs;
        self
    }

    pub fn with_selected_target(mut self, target: Option<impl Into<String>>) -> Self {
        self.selected_target = target.map(Into::into);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.snapshot.is_empty() && self.toolchains.toolchains.is_empty()
    }

    /// 选中目标必须指向当前快照里的模块；失效时清空。
    pub fn prune_selected_target(&mut self) {
        if let Some(target) = &self.selected_target
            && self.snapshot.module(target).is_none()
        {
            self.selected_target = None;
        }
    }

    pub fn add_module(&mut self, module: Module) -> Result<(), ProjectModelError> {
        if module.id.trim().is_empty() || module.name.trim().is_empty() {
            return Err(ProjectModelError::Invalid(
                "模块 id 与名称不能为空".to_string(),
            ));
        }
        if self.snapshot.module(&module.id).is_some() {
            return Err(ProjectModelError::DuplicateModule(module.id));
        }
        self.snapshot.modules.push(module);
        Ok(())
    }

    pub fn update_module(&mut self, module: Module) -> Result<(), ProjectModelError> {
        if module.id.trim().is_empty() || module.name.trim().is_empty() {
            return Err(ProjectModelError::Invalid(
                "模块 id 与名称不能为空".to_string(),
            ));
        }
        let Some(existing) = self
            .snapshot
            .modules
            .iter_mut()
            .find(|existing| existing.id == module.id)
        else {
            return Err(ProjectModelError::ModuleNotFound(module.id));
        };
        *existing = module;
        Ok(())
    }

    pub fn remove_module(&mut self, id: &str) -> Result<Module, ProjectModelError> {
        let Some(index) = self
            .snapshot
            .modules
            .iter()
            .position(|module| module.id == id)
        else {
            return Err(ProjectModelError::ModuleNotFound(id.to_string()));
        };
        Ok(self.snapshot.modules.remove(index))
    }

    pub fn add_content_root(
        &mut self,
        module_id: &str,
        content_root: ContentRoot,
    ) -> Result<(), ProjectModelError> {
        let module = self
            .snapshot
            .modules
            .iter_mut()
            .find(|module| module.id == module_id)
            .ok_or_else(|| ProjectModelError::ModuleNotFound(module_id.to_string()))?;
        if module
            .content_roots
            .iter()
            .any(|existing| existing.path == content_root.path)
        {
            return Err(ProjectModelError::Invalid(format!(
                "模块 `{module_id}` 内容根重复: {}",
                content_root.path.display()
            )));
        }
        module.content_roots.push(content_root);
        Ok(())
    }

    pub fn add_source_root(
        &mut self,
        module_id: &str,
        content_root: &Path,
        source_root: SourceRoot,
    ) -> Result<(), ProjectModelError> {
        if source_root.path.as_os_str().is_empty() {
            return Err(ProjectModelError::Invalid("源码根路径不能为空".to_string()));
        }
        let module = self
            .snapshot
            .modules
            .iter_mut()
            .find(|module| module.id == module_id)
            .ok_or_else(|| ProjectModelError::ModuleNotFound(module_id.to_string()))?;
        let root = module
            .content_roots
            .iter_mut()
            .find(|root| root.path == content_root)
            .ok_or_else(|| ProjectModelError::ContentRootNotFound {
                module: module_id.to_string(),
                root: content_root.to_path_buf(),
            })?;
        if root
            .source_roots
            .iter()
            .any(|existing| existing.path == source_root.path && existing.kind == source_root.kind)
        {
            return Err(ProjectModelError::Invalid(format!(
                "源码根重复: {}",
                source_root.path.display()
            )));
        }
        root.source_roots.push(source_root);
        Ok(())
    }

    pub fn remove_source_root(
        &mut self,
        module_id: &str,
        content_root: &Path,
        path: &Path,
    ) -> Result<bool, ProjectModelError> {
        let module = self
            .snapshot
            .modules
            .iter_mut()
            .find(|module| module.id == module_id)
            .ok_or_else(|| ProjectModelError::ModuleNotFound(module_id.to_string()))?;
        let root = module
            .content_roots
            .iter_mut()
            .find(|root| root.path == content_root)
            .ok_or_else(|| ProjectModelError::ContentRootNotFound {
                module: module_id.to_string(),
                root: content_root.to_path_buf(),
            })?;
        let before = root.source_roots.len();
        root.source_roots.retain(|source| source.path != path);
        Ok(root.source_roots.len() != before)
    }

    pub fn set_excluded(
        &mut self,
        module_id: &str,
        content_root: &Path,
        excluded: Vec<PathBuf>,
    ) -> Result<(), ProjectModelError> {
        let module = self
            .snapshot
            .modules
            .iter_mut()
            .find(|module| module.id == module_id)
            .ok_or_else(|| ProjectModelError::ModuleNotFound(module_id.to_string()))?;
        let root = module
            .content_roots
            .iter_mut()
            .find(|root| root.path == content_root)
            .ok_or_else(|| ProjectModelError::ContentRootNotFound {
                module: module_id.to_string(),
                root: content_root.to_path_buf(),
            })?;
        root.excluded = excluded;
        Ok(())
    }

    pub fn add_library(&mut self, library: Library) -> Result<(), ProjectModelError> {
        if library.id.trim().is_empty() || library.name.trim().is_empty() {
            return Err(ProjectModelError::Invalid(
                "库 id 与名称不能为空".to_string(),
            ));
        }
        if self
            .snapshot
            .libraries
            .iter()
            .any(|existing| existing.id == library.id)
        {
            return Err(ProjectModelError::DuplicateLibrary(library.id));
        }
        self.snapshot.libraries.push(library);
        Ok(())
    }

    pub fn remove_library(&mut self, id: &str) -> bool {
        let before = self.snapshot.libraries.len();
        self.snapshot.libraries.retain(|library| library.id != id);
        self.snapshot.libraries.len() != before
    }

    pub fn set_sdk(&mut self, sdk: Option<Sdk>) {
        self.snapshot.sdk = sdk;
    }

    pub fn register_toolchain(&mut self, toolchain: Toolchain) -> Result<(), ProjectModelError> {
        self.toolchains.register(toolchain)
    }

    pub fn upsert_toolchain(&mut self, toolchain: Toolchain) {
        self.toolchains.upsert(toolchain);
    }

    pub fn set_active_toolchain(&mut self, id: Option<&str>) -> Result<(), ProjectModelError> {
        self.toolchains.set_active(id)
    }
}
