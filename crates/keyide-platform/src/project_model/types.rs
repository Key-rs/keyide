//! 工程模型数据对象：Module / 内容根 / 源码根 / 依赖 / Library / SDK。
//!
//! 这些类型是外部构建系统导入与 Project View 的中性契约，不依赖 GPUI 或任何构建系统。

use std::path::PathBuf;

/// 模块（IDE 的编译/依赖单位；CMake 导入时一个 target 映射为一个 Module）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModuleKind {
    Executable,
    Library,
    Unknown,
}

/// 源码根分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceRootKind {
    Main,
    Test,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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
}

/// 模块的内容根：包含源码根与排除目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentRoot {
    pub path: PathBuf,
    pub source_roots: Vec<SourceRoot>,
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DependencyScope {
    #[default]
    Compile,
    Runtime,
    Test,
    Provided,
}

/// 模块依赖项：其它模块、库或 SDK。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub kind: ModuleKind,
    pub content_roots: Vec<ContentRoot>,
    pub dependencies: Vec<OrderEntry>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub id: String,
    pub name: String,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sdk {
    pub name: String,
    pub version: Option<String>,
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectModelSnapshot {
    pub modules: Vec<Module>,
    pub libraries: Vec<Library>,
    pub sdk: Option<Sdk>,
}

impl ProjectModelSnapshot {
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty() && self.libraries.is_empty() && self.sdk.is_none()
    }

    pub fn module(&self, id: &str) -> Option<&Module> {
        self.modules.iter().find(|module| module.id == id)
    }

    pub fn file_index(&self) -> crate::project_model::ProjectFileIndex {
        crate::project_model::ProjectFileIndex::build(self)
    }
}
