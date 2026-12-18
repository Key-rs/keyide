//! VFS 虚拟文件系统：可替换后端、文件身份/元数据、文件操作、变更事件、指针与节流扫描。

mod memory;
mod watcher;

pub use memory::MemoryFileSystem;
pub use watcher::VfsWatcher;

use std::cell::RefCell;
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::SystemTime;

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::bus::{MessageBus, Subscription, Topic};
use crate::file_types::FileTypeRegistry;

/// 目录项的类别；目录不在 `FileType` 中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    File,
    Directory,
}

/// 文件类型：内置类型 + 插件通过 `FileTypeRegistry` 注册的自定义类型。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", from = "String")]
pub enum FileType {
    Rust,
    C,
    Cpp,
    Header,
    Text,
    Json,
    Markdown,
    Toml,
    Yaml,
    Xml,
    Shell,
    Unknown,
    /// 插件注册的非内置文件类型，值为 `FileTypeId` 字符串。
    Custom(String),
}

impl FileType {
    /// 按扩展名小写判断内置文件类型；`FileTypeRegistry` 可扩展/覆盖完整规则。
    pub fn from_path(path: &Path) -> Self {
        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            return Self::Unknown;
        };
        match extension.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "c" => Self::C,
            "cpp" | "cc" | "cxx" => Self::Cpp,
            "h" | "hpp" | "hh" | "hxx" => Self::Header,
            "txt" => Self::Text,
            "json" => Self::Json,
            "md" | "markdown" => Self::Markdown,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "xml" => Self::Xml,
            "sh" | "bash" | "zsh" | "ps1" => Self::Shell,
            _ => Self::Unknown,
        }
    }

    /// 从稳定类型 id 还原内置类型；非内置 id 进入 `Custom`。
    pub fn from_id(id: &str) -> Self {
        match id {
            "rust" => Self::Rust,
            "c" => Self::C,
            "cpp" => Self::Cpp,
            "header" => Self::Header,
            "text" => Self::Text,
            "json" => Self::Json,
            "markdown" => Self::Markdown,
            "toml" => Self::Toml,
            "yaml" => Self::Yaml,
            "xml" => Self::Xml,
            "shell" => Self::Shell,
            "unknown" => Self::Unknown,
            other => Self::Custom(other.to_owned()),
        }
    }

    pub fn from_id_owned(id: String) -> Self {
        Self::from_id(&id)
    }

    /// 稳定的字符串标识，供图标/资源映射与注册表映射使用。
    pub fn id(&self) -> &str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Header => "header",
            Self::Text => "text",
            Self::Json => "json",
            Self::Markdown => "markdown",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Xml => "xml",
            Self::Shell => "shell",
            Self::Unknown => "unknown",
            Self::Custom(id) => id.as_str(),
        }
    }
}

/// 目录项快照；`file_type` 对目录固定为 `Unknown`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VfsEntry {
    pub path: PathBuf,
    pub name: String,
    pub kind: FileKind,
    pub file_type: FileType,
}

/// VFS 操作失败的分类；所有错误都带触发操作的路径。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsError {
    NotFound { path: PathBuf },
    NotDirectory { path: PathBuf },
    NotText { path: PathBuf },
    AlreadyExists { path: PathBuf },
    InvalidOperation { path: PathBuf, message: String },
    Io { path: PathBuf, message: String },
}

impl fmt::Display for VfsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { path } => write!(f, "路径不存在: {}", path.display()),
            Self::NotDirectory { path } => write!(f, "不是目录: {}", path.display()),
            Self::NotText { path } => {
                write!(f, "不是可编辑的 UTF-8 文本文件: {}", path.display())
            }
            Self::AlreadyExists { path } => write!(f, "路径已存在: {}", path.display()),
            Self::InvalidOperation { path, message } => {
                write!(f, "非法文件操作 {}: {message}", path.display())
            }
            Self::Io { path, message } => {
                write!(f, "文件系统 IO 失败 {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for VfsError {}

pub(crate) fn io_error(path: &Path, action: &str, err: &std::io::Error) -> VfsError {
    VfsError::Io {
        path: path.to_path_buf(),
        message: format!("{action}失败: {err}"),
    }
}

/// 文件元数据快照；目录 `size` 固定为 0、`file_type` 固定为 `Unknown`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetadata {
    pub kind: FileKind,
    pub file_type: FileType,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub readonly: bool,
}

impl From<String> for FileType {
    fn from(value: String) -> Self {
        Self::from_id_owned(value)
    }
}

impl From<FileType> for String {
    fn from(value: FileType) -> Self {
        value.id().to_owned()
    }
}

impl FileMetadata {
    pub fn for_file(path: &Path, size: u64, modified: Option<SystemTime>, readonly: bool) -> Self {
        Self {
            kind: FileKind::File,
            file_type: FileType::from_path(path),
            size,
            modified,
            readonly,
        }
    }

    pub fn for_directory(modified: Option<SystemTime>, readonly: bool) -> Self {
        Self {
            kind: FileKind::Directory,
            file_type: FileType::Unknown,
            size: 0,
            modified,
            readonly,
        }
    }
}

/// 虚拟文件身份与元数据：路径是 VFS 身份，跨重命名由 `VirtualFilePointer` 跟踪。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualFile {
    path: PathBuf,
    name: String,
    metadata: FileMetadata,
}

impl VirtualFile {
    pub fn new(path: impl Into<PathBuf>, metadata: FileMetadata) -> Self {
        let path = path.into();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Self {
            path,
            name,
            metadata,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn metadata(&self) -> &FileMetadata {
        &self.metadata
    }

    pub fn is_directory(&self) -> bool {
        self.metadata.kind == FileKind::Directory
    }

    pub fn is_file(&self) -> bool {
        self.metadata.kind == FileKind::File
    }
}

/// 可替换的文件系统后端抽象；`VfsService` 通过 trait object 调用它。
pub trait VirtualFileSystem {
    fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError>;
    fn read_text(&self, path: &Path) -> Result<String, VfsError>;
    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError>;
    fn is_dir(&self, path: &Path) -> bool;
    fn is_file(&self, path: &Path) -> bool;
    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError>;
    fn create_dir(&self, path: &Path) -> Result<(), VfsError>;
    fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError>;
    fn delete(&self, path: &Path) -> Result<(), VfsError>;
    fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError>;
    fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError>;
    fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError>;
}

/// 直接访问本机文件系统的 ZST 实现。
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalFileSystem;

impl LocalFileSystem {
    pub fn new() -> Self {
        Self
    }

    /// 列出目录项（含隐藏项）：目录在前、文件在后；同类按名称忽略大小写升序，再按原名升序。
    pub fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        let metadata = match std::fs::metadata(dir) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: dir.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(dir, "读取目录信息", &err)),
        };
        if !metadata.is_dir() {
            return Err(VfsError::NotDirectory {
                path: dir.to_path_buf(),
            });
        }

        let raw_entries = std::fs::read_dir(dir).map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                VfsError::NotFound {
                    path: dir.to_path_buf(),
                }
            } else {
                io_error(dir, "读取目录", &err)
            }
        })?;

        let mut entries = Vec::new();
        for raw_entry in raw_entries {
            let raw_entry = raw_entry.map_err(|err| io_error(dir, "读取目录项", &err))?;
            let path = raw_entry.path();
            let name = raw_entry.file_name().to_string_lossy().into_owned();
            // P2 用 DirEntry 自带的类型（symlink 不跟随，按 File 处理）。
            let raw_type = raw_entry
                .file_type()
                .map_err(|err| io_error(&path, "读取文件类型", &err))?;
            let (kind, file_type) = if raw_type.is_dir() {
                (FileKind::Directory, FileType::Unknown)
            } else {
                (FileKind::File, FileType::from_path(&path))
            };
            entries.push(VfsEntry {
                path,
                name,
                kind,
                file_type,
            });
        }

        entries.sort_by_cached_key(|entry| {
            let group = match entry.kind {
                FileKind::Directory => 0u8,
                FileKind::File => 1u8,
            };
            (group, entry.name.to_lowercase(), entry.name.clone())
        });
        Ok(entries)
    }

    /// 读取 UTF-8 文本；含 NUL 字节或非法 UTF-8 一律返回 `NotText`。
    pub fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: path.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(path, "读取", &err)),
        };
        if bytes.contains(&0) {
            return Err(VfsError::NotText {
                path: path.to_path_buf(),
            });
        }
        String::from_utf8(bytes).map_err(|_| VfsError::NotText {
            path: path.to_path_buf(),
        })
    }

    /// 直接覆盖写入文本；父目录不存在等一律按原路径报 `Io`。
    pub fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        std::fs::write(path, text.as_bytes()).map_err(|err| io_error(path, "写入", &err))
    }

    /// 路径存在且是目录（跟随 symlink）。
    pub fn is_dir(&self, path: &Path) -> bool {
        std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
    }

    /// 路径存在且是文件（跟随 symlink）。
    pub fn is_file(&self, path: &Path) -> bool {
        std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
    }

    pub fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: path.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(path, "读取元数据", &err)),
        };
        let modified = metadata.modified().ok();
        let readonly = metadata.permissions().readonly();
        if metadata.is_dir() {
            Ok(FileMetadata::for_directory(modified, readonly))
        } else {
            Ok(FileMetadata::for_file(
                path,
                metadata.len(),
                modified,
                readonly,
            ))
        }
    }

    pub fn create_dir(&self, path: &Path) -> Result<(), VfsError> {
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => return Ok(()),
            Ok(_) => {
                return Err(VfsError::AlreadyExists {
                    path: path.to_path_buf(),
                });
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(io_error(path, "读取目录信息", &err)),
        }
        std::fs::create_dir_all(path).map_err(|err| io_error(path, "创建目录", &err))
    }

    pub fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        match std::fs::metadata(path) {
            Ok(_) => {
                return Err(VfsError::AlreadyExists {
                    path: path.to_path_buf(),
                });
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(io_error(path, "读取文件信息", &err)),
        }
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|err| io_error(path, "创建文件", &err))?;
        file.write_all(text.as_bytes())
            .map_err(|err| io_error(path, "写入新文件", &err))
    }

    pub fn delete(&self, path: &Path) -> Result<(), VfsError> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: path.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(path, "读取待删除路径", &err)),
        };
        if metadata.is_dir() {
            std::fs::remove_dir_all(path).map_err(|err| io_error(path, "删除目录", &err))
        } else {
            std::fs::remove_file(path).map_err(|err| io_error(path, "删除文件", &err))
        }
    }

    pub fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        if from == to {
            return Ok(());
        }
        if from.parent() != to.parent() {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "rename 只允许同目录重命名；跨目录请使用 move_path".to_owned(),
            });
        }
        self.move_path(from, to)
    }

    pub fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        if from == to {
            return Ok(());
        }
        let metadata = match std::fs::metadata(from) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: from.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(from, "读取待移动路径", &err)),
        };
        if std::fs::metadata(to).is_ok() {
            return Err(VfsError::AlreadyExists {
                path: to.to_path_buf(),
            });
        }
        if metadata.is_dir() && to.starts_with(from) {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "不能把目录移动到自身内部".to_owned(),
            });
        }
        std::fs::rename(from, to).map_err(|err| io_error(from, "移动", &err))
    }

    pub fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        if from == to {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "源路径与目标路径相同".to_owned(),
            });
        }
        let metadata = match std::fs::metadata(from) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Err(VfsError::NotFound {
                    path: from.to_path_buf(),
                });
            }
            Err(err) => return Err(io_error(from, "读取待复制路径", &err)),
        };
        if std::fs::metadata(to).is_ok() {
            return Err(VfsError::AlreadyExists {
                path: to.to_path_buf(),
            });
        }
        if metadata.is_dir() && to.starts_with(from) {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "不能把目录复制到自身内部".to_owned(),
            });
        }
        copy_local_path(from, to)
    }
}

fn copy_local_path(from: &Path, to: &Path) -> Result<(), VfsError> {
    let metadata = std::fs::metadata(from).map_err(|err| io_error(from, "读取复制源", &err))?;
    if metadata.is_dir() {
        std::fs::create_dir_all(to).map_err(|err| io_error(to, "创建目标目录", &err))?;
        let entries = std::fs::read_dir(from).map_err(|err| io_error(from, "读取源目录", &err))?;
        for entry in entries {
            let entry = entry.map_err(|err| io_error(from, "读取源目录项", &err))?;
            let child_from = entry.path();
            let child_to = to.join(entry.file_name());
            copy_local_path(&child_from, &child_to)?;
        }
        Ok(())
    } else {
        if let Some(parent) = to.parent()
            && !parent.as_os_str().is_empty()
            && !parent.is_dir()
        {
            return Err(io_error(
                to,
                "复制",
                &std::io::Error::new(ErrorKind::NotFound, "目标父目录不存在"),
            ));
        }
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|err| io_error(to, "复制", &err))
    }
}

impl VirtualFileSystem for LocalFileSystem {
    fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        LocalFileSystem::read_dir(self, dir)
    }

    fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        LocalFileSystem::read_text(self, path)
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        LocalFileSystem::write_text(self, path, text)
    }

    fn is_dir(&self, path: &Path) -> bool {
        LocalFileSystem::is_dir(self, path)
    }

    fn is_file(&self, path: &Path) -> bool {
        LocalFileSystem::is_file(self, path)
    }

    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        LocalFileSystem::metadata(self, path)
    }

    fn create_dir(&self, path: &Path) -> Result<(), VfsError> {
        LocalFileSystem::create_dir(self, path)
    }

    fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        LocalFileSystem::create_file(self, path, text)
    }

    fn delete(&self, path: &Path) -> Result<(), VfsError> {
        LocalFileSystem::delete(self, path)
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem::rename(self, from, to)
    }

    fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem::move_path(self, from, to)
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem::copy(self, from, to)
    }
}

/// VFS 变更事件；订阅方据此刷新树或编辑器缓存。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsEvent {
    Created { path: PathBuf, kind: FileKind },
    Deleted { path: PathBuf, kind: FileKind },
    Changed { path: PathBuf },
    Renamed { from: PathBuf, to: PathBuf },
    Refreshed { path: PathBuf },
}

/// VFS 事件的全局主题名。
pub const VFS_EVENTS: Topic<VfsEvent> = Topic::new("keyide.vfs.events");

/// VFS 事件异步流（产品文件树等运行时消费）。
pub struct VfsEventStream {
    receiver: mpsc::UnboundedReceiver<VfsEvent>,
}

impl VfsEventStream {
    pub async fn next(&mut self) -> Option<VfsEvent> {
        self.receiver.next().await
    }
}

struct PointerState {
    path: Option<PathBuf>,
}

/// 轻量文件指针：文件被移动/重命名时跟随路径，被删除时失效。
#[derive(Clone)]
pub struct VirtualFilePointer {
    state: Rc<RefCell<PointerState>>,
}

impl VirtualFilePointer {
    fn new(path: PathBuf) -> Self {
        Self {
            state: Rc::new(RefCell::new(PointerState { path: Some(path) })),
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.state.borrow().path.clone()
    }

    pub fn is_valid(&self) -> bool {
        self.state.borrow().path.is_some()
    }

    fn moved(&self, from: &Path, to: &Path) {
        let mut state = self.state.borrow_mut();
        let Some(path) = state.path.as_ref() else {
            return;
        };
        if let Ok(relative) = path.strip_prefix(from) {
            state.path = Some(to.join(relative));
        }
    }

    fn deleted(&self, path: &Path) {
        let mut state = self.state.borrow_mut();
        if state
            .path
            .as_ref()
            .is_some_and(|current| current == path || current.starts_with(path))
        {
            state.path = None;
        }
    }
}

struct VfsServiceInner {
    bus: MessageBus,
    fs: RefCell<Rc<dyn VirtualFileSystem>>,
    file_types: FileTypeRegistry,
    pointers: RefCell<Vec<Weak<RefCell<PointerState>>>>,
    streams: RefCell<Vec<mpsc::UnboundedSender<VfsEvent>>>,
}

/// 带消息总线、可替换文件系统后端与文件类型注册表的 VFS 服务；克隆共享同一状态。
#[derive(Clone)]
pub struct VfsService {
    inner: Rc<VfsServiceInner>,
}

impl VfsService {
    pub fn new(bus: MessageBus) -> Self {
        Self::with_file_system_and_file_types(
            bus,
            Rc::new(LocalFileSystem),
            FileTypeRegistry::builtin(),
        )
    }

    pub fn with_file_system(bus: MessageBus, fs: Rc<dyn VirtualFileSystem>) -> Self {
        Self::with_file_system_and_file_types(bus, fs, FileTypeRegistry::builtin())
    }

    pub fn with_file_types(bus: MessageBus, file_types: FileTypeRegistry) -> Self {
        Self::with_file_system_and_file_types(bus, Rc::new(LocalFileSystem), file_types)
    }

    pub fn with_file_system_and_file_types(
        bus: MessageBus,
        fs: Rc<dyn VirtualFileSystem>,
        file_types: FileTypeRegistry,
    ) -> Self {
        Self {
            inner: Rc::new(VfsServiceInner {
                bus,
                fs: RefCell::new(fs),
                file_types,
                pointers: RefCell::new(Vec::new()),
                streams: RefCell::new(Vec::new()),
            }),
        }
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.inner.bus
    }

    pub fn file_system(&self) -> Rc<dyn VirtualFileSystem> {
        Rc::clone(&self.inner.fs.borrow())
    }

    pub fn file_types(&self) -> FileTypeRegistry {
        self.inner.file_types.clone()
    }

    /// 替换底层文件系统后端（测试/远程文件系统接入点）。
    pub fn set_file_system(&self, fs: Rc<dyn VirtualFileSystem>) {
        *self.inner.fs.borrow_mut() = fs;
    }

    fn classify_entry(&self, entry: &mut VfsEntry) {
        if entry.kind == FileKind::File {
            entry.file_type = self.inner.file_types.file_type(&entry.path);
        }
    }

    fn classify_metadata(&self, path: &Path, metadata: &mut FileMetadata) {
        if metadata.kind == FileKind::File {
            metadata.file_type = self.inner.file_types.file_type(path);
        }
    }

    /// 创建指向路径的指针；重命名/移动会更新路径，删除会使其失效。
    pub fn file_pointer(&self, path: impl Into<PathBuf>) -> VirtualFilePointer {
        let pointer = VirtualFilePointer::new(path.into());
        self.inner
            .pointers
            .borrow_mut()
            .push(Rc::downgrade(&pointer.state));
        pointer
    }

    fn notify_moved(&self, from: &Path, to: &Path) {
        let mut pointers = self.inner.pointers.borrow_mut();
        pointers.retain(|weak| {
            let Some(state) = weak.upgrade() else {
                return false;
            };
            VirtualFilePointer { state }.moved(from, to);
            true
        });
    }

    fn notify_deleted(&self, path: &Path) {
        let mut pointers = self.inner.pointers.borrow_mut();
        pointers.retain(|weak| {
            let Some(state) = weak.upgrade() else {
                return false;
            };
            VirtualFilePointer { state }.deleted(path);
            true
        });
    }

    fn emit(&self, event: VfsEvent) {
        self.inner.bus.publish(&VFS_EVENTS, &event);
        let mut streams = self.inner.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }

    /// 纯读取目录，不发布事件；文件类型经 `FileTypeRegistry` 分类。
    pub fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        let mut entries = self.file_system().read_dir(dir)?;
        for entry in &mut entries {
            self.classify_entry(entry);
        }
        Ok(entries)
    }

    /// 读取目录并在成功后发布 `Refreshed`。
    pub fn refresh_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        let mut entries = self.file_system().read_dir(dir)?;
        for entry in &mut entries {
            self.classify_entry(entry);
        }
        self.emit(VfsEvent::Refreshed {
            path: dir.to_path_buf(),
        });
        Ok(entries)
    }

    pub fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        self.file_system().read_text(path)
    }

    /// 写入文本并在成功后发布 `Changed`。
    pub fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        self.file_system().write_text(path, text)?;
        self.emit(VfsEvent::Changed {
            path: path.to_path_buf(),
        });
        Ok(())
    }

    pub fn stat(&self, path: &Path) -> Result<VirtualFile, VfsError> {
        let mut metadata = self.file_system().metadata(path)?;
        self.classify_metadata(path, &mut metadata);
        Ok(VirtualFile::new(path, metadata))
    }

    pub fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        let mut metadata = self.file_system().metadata(path)?;
        self.classify_metadata(path, &mut metadata);
        Ok(metadata)
    }

    pub fn create_dir(&self, path: &Path) -> Result<(), VfsError> {
        self.file_system().create_dir(path)?;
        self.emit(VfsEvent::Created {
            path: path.to_path_buf(),
            kind: FileKind::Directory,
        });
        Ok(())
    }

    pub fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        self.file_system().create_file(path, text)?;
        self.emit(VfsEvent::Created {
            path: path.to_path_buf(),
            kind: FileKind::File,
        });
        Ok(())
    }

    pub fn delete(&self, path: &Path) -> Result<(), VfsError> {
        let kind = self.file_system().metadata(path)?.kind;
        self.file_system().delete(path)?;
        self.notify_deleted(path);
        self.emit(VfsEvent::Deleted {
            path: path.to_path_buf(),
            kind,
        });
        Ok(())
    }

    pub fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        self.file_system().rename(from, to)?;
        self.notify_moved(from, to);
        self.emit(VfsEvent::Renamed {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        });
        Ok(())
    }

    pub fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        self.file_system().move_path(from, to)?;
        self.notify_moved(from, to);
        self.emit(VfsEvent::Renamed {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        });
        Ok(())
    }

    pub fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        let kind = self.file_system().metadata(from)?.kind;
        self.file_system().copy(from, to)?;
        self.emit(VfsEvent::Created {
            path: to.to_path_buf(),
            kind,
        });
        Ok(())
    }

    pub fn subscribe(&self, handler: impl Fn(&VfsEvent) + 'static) -> Subscription {
        self.inner.bus.subscribe(&VFS_EVENTS, handler)
    }

    /// 订阅 VFS 变更事件流（异步消费，供产品树/运行时刷新 UI）。
    pub fn event_stream(&self) -> VfsEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        VfsEventStream { receiver }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    /// 每个测试独占一个临时目录，Drop 时清理。
    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "keyide-platform-vfs-{}-{name}-{id}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("创建测试目录");
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            match std::fs::remove_dir_all(&self.path) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => eprintln!("清理测试目录 {} 失败: {err}", self.path.display()),
            }
        }
    }

    #[test]
    fn local_file_system_is_a_zero_sized_send_sync_value() {
        fn assert_traits<T: Send + Sync + Copy + Clone + Default>() {}
        assert_traits::<LocalFileSystem>();
        assert_eq!(std::mem::size_of::<LocalFileSystem>(), 0);
        let copied = LocalFileSystem;
        let _moved = copied;
    }

    #[test]
    fn file_types_map_from_lowercased_extension() {
        let cases = [
            ("main.rs", FileType::Rust),
            ("MAIN.RS", FileType::Rust),
            ("lib.c", FileType::C),
            ("a.cpp", FileType::Cpp),
            ("a.cc", FileType::Cpp),
            ("a.cxx", FileType::Cpp),
            ("a.h", FileType::Header),
            ("a.hpp", FileType::Header),
            ("a.hh", FileType::Header),
            ("a.hxx", FileType::Header),
            ("notes.txt", FileType::Text),
            ("a.TXT", FileType::Text),
            ("data.json", FileType::Json),
            ("README.md", FileType::Markdown),
            ("doc.markdown", FileType::Markdown),
            ("Cargo.toml", FileType::Toml),
            ("ci.yaml", FileType::Yaml),
            ("ci.yml", FileType::Yaml),
            ("pom.xml", FileType::Xml),
            ("run.sh", FileType::Shell),
            ("run.bash", FileType::Shell),
            ("run.zsh", FileType::Shell),
            ("run.ps1", FileType::Shell),
            ("Makefile", FileType::Unknown),
            ("archive.tar.gz", FileType::Unknown),
            ("no_extension", FileType::Unknown),
        ];
        for (name, expected) in cases {
            assert_eq!(
                FileType::from_path(Path::new(name)),
                expected,
                "扩展名映射不符: {name}"
            );
        }
        assert_eq!(FileType::Rust.id(), "rust");
        assert_eq!(FileType::Unknown.id(), "unknown");
    }

    #[test]
    fn read_dir_sorts_directories_first_then_case_insensitive_names() {
        let dir = TestDir::new("sort");
        for name in ["zeta_dir", "Alpha_Dir"] {
            std::fs::create_dir(dir.path.join(name)).expect("创建子目录");
        }
        for name in ["gamma.md", "beta.rs", "Alpha.txt", ".hidden"] {
            std::fs::write(dir.path.join(name), "x").expect("创建文件");
        }

        let entries = LocalFileSystem.read_dir(&dir.path).expect("读取目录");
        let summary: Vec<(&str, FileKind, FileType)> = entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.kind, entry.file_type.clone()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Alpha_Dir", FileKind::Directory, FileType::Unknown),
                ("zeta_dir", FileKind::Directory, FileType::Unknown),
                (".hidden", FileKind::File, FileType::Unknown),
                ("Alpha.txt", FileKind::File, FileType::Text),
                ("beta.rs", FileKind::File, FileType::Rust),
                ("gamma.md", FileKind::File, FileType::Markdown),
            ]
        );
        for entry in &entries {
            assert_eq!(entry.path, dir.path.join(&entry.name));
        }
    }

    #[test]
    fn read_dir_reports_missing_path_and_non_directory() {
        let dir = TestDir::new("dir-errors");
        let missing = dir.path.join("does-not-exist");
        match LocalFileSystem.read_dir(&missing) {
            Err(VfsError::NotFound { path }) => assert_eq!(path, missing),
            other => panic!("缺失目录应报 NotFound，实际是 {other:?}"),
        }

        let file = dir.path.join("plain.txt");
        std::fs::write(&file, "text").expect("创建文件");
        match LocalFileSystem.read_dir(&file) {
            Err(VfsError::NotDirectory { path }) => assert_eq!(path, file),
            other => panic!("文件路径应报 NotDirectory，实际是 {other:?}"),
        }
    }

    #[test]
    fn write_text_and_read_text_roundtrip() {
        let dir = TestDir::new("roundtrip");
        let path = dir.path.join("note.md");
        let text = "# 标题\n\nhello VFS\n";

        LocalFileSystem.write_text(&path, text).expect("写入文本");
        assert_eq!(std::fs::read_to_string(&path).expect("磁盘内容"), text);
        assert_eq!(LocalFileSystem.read_text(&path).expect("读取文本"), text);
        assert!(LocalFileSystem.is_dir(&dir.path));
        assert!(!LocalFileSystem.is_dir(&path));
        assert!(!LocalFileSystem.is_dir(&dir.path.join("missing")));
    }

    #[test]
    fn read_text_rejects_nul_bytes_and_invalid_utf8() {
        let dir = TestDir::new("not-text");
        let nul_path = dir.path.join("binary.dat");
        std::fs::write(&nul_path, b"abc\0def").expect("写入含 NUL 字节文件");
        match LocalFileSystem.read_text(&nul_path) {
            Err(VfsError::NotText { path }) => assert_eq!(path, nul_path),
            other => panic!("含 NUL 应报 NotText，实际是 {other:?}"),
        }

        let invalid_path = dir.path.join("invalid.txt");
        std::fs::write(&invalid_path, [0xffu8, 0xfe, 0x00, 0x41]).expect("写入非法 UTF-8");
        match LocalFileSystem.read_text(&invalid_path) {
            Err(VfsError::NotText { path }) => assert_eq!(path, invalid_path),
            other => panic!("非法 UTF-8 应报 NotText，实际是 {other:?}"),
        }
    }

    #[test]
    fn read_text_reports_missing_file_and_io_errors_carry_path() {
        let dir = TestDir::new("read-errors");
        let missing = dir.path.join("missing.txt");
        match LocalFileSystem.read_text(&missing) {
            Err(VfsError::NotFound { path }) => assert_eq!(path, missing),
            other => panic!("缺失文件应报 NotFound，实际是 {other:?}"),
        }

        let blocked = dir.path.join("no-such-parent").join("child.txt");
        match LocalFileSystem.write_text(&blocked, "x") {
            Err(VfsError::Io { path, message }) => {
                assert_eq!(path, blocked);
                assert!(!message.is_empty());
            }
            other => panic!("父目录缺失应报 Io，实际是 {other:?}"),
        }
    }

    #[test]
    fn vfs_error_display_includes_path_and_reason() {
        let path = PathBuf::from("demo").join("a.txt");
        let not_found = VfsError::NotFound { path: path.clone() };
        assert!(not_found.to_string().contains("a.txt"));

        let io = VfsError::Io {
            path: path.clone(),
            message: String::from("写入失败: disk full"),
        };
        let rendered = io.to_string();
        assert!(rendered.contains("a.txt"));
        assert!(rendered.contains("disk full"));
    }

    #[test]
    fn write_text_publishes_file_written_event() {
        let dir = TestDir::new("write-event");
        let service = VfsService::new(MessageBus::new());
        let events = Rc::new(RefCell::new(Vec::new()));
        let events_in_handler = Rc::clone(&events);
        let _subscription = service.subscribe(move |event| {
            events_in_handler.borrow_mut().push(event.clone());
        });

        let path = dir.path.join("main.rs");
        service.write_text(&path, "fn main() {}\n").expect("写入");
        assert_eq!(
            *events.borrow(),
            vec![VfsEvent::Changed { path: path.clone() }]
        );

        // 写入失败不应发布事件。
        let blocked = dir.path.join("missing-dir").join("x.txt");
        assert!(matches!(
            service.write_text(&blocked, "x"),
            Err(VfsError::Io { .. })
        ));
        assert_eq!(events.borrow().len(), 1);
    }

    #[test]
    fn refresh_dir_publishes_event_while_read_dir_is_silent() {
        let dir = TestDir::new("refresh-event");
        let service = VfsService::new(MessageBus::new());
        let events = Rc::new(RefCell::new(Vec::new()));
        let events_in_handler = Rc::clone(&events);
        let subscription = service.subscribe(move |event| {
            events_in_handler.borrow_mut().push(event.clone());
        });

        std::fs::write(dir.path.join("lib.rs"), "pub fn x() {}").expect("创建文件");

        let entries = service.read_dir(&dir.path).expect("纯读取");
        assert_eq!(entries.len(), 1);
        assert!(events.borrow().is_empty());

        let entries = service.refresh_dir(&dir.path).expect("刷新目录");
        assert_eq!(entries.len(), 1);
        assert_eq!(
            *events.borrow(),
            vec![VfsEvent::Refreshed {
                path: dir.path.clone()
            }]
        );

        // 刷新失败不发布事件。
        let missing = dir.path.join("missing");
        assert!(matches!(
            service.refresh_dir(&missing),
            Err(VfsError::NotFound { .. })
        ));
        assert_eq!(events.borrow().len(), 1);

        // 订阅句柄 drop 后退订。
        drop(subscription);
        service.refresh_dir(&dir.path).expect("再次刷新");
        assert_eq!(events.borrow().len(), 1);

        // message_bus() 暴露的是服务使用的同一条总线。
        let via_bus = Rc::new(RefCell::new(0usize));
        let via_bus_in_handler = Rc::clone(&via_bus);
        let _bus_sub = service.message_bus().subscribe(&VFS_EVENTS, move |_| {
            *via_bus_in_handler.borrow_mut() += 1;
        });
        let entries = service.refresh_dir(&dir.path).expect("第三次刷新");
        assert_eq!(entries.len(), 1);
        assert_eq!(*via_bus.borrow(), 1);
    }

    #[test]
    fn event_stream_receives_vfs_events_in_order() {
        let dir = TestDir::new("event-stream");
        let service = VfsService::new(MessageBus::new());
        let mut stream = service.event_stream();
        let path = dir.path.join("a.txt");
        service.create_file(&path, "alpha").expect("创建文件");
        service.write_text(&path, "beta").expect("写入文件");
        let first = futures::executor::block_on(stream.next()).expect("创建事件");
        let second = futures::executor::block_on(stream.next()).expect("修改事件");
        assert_eq!(
            first,
            VfsEvent::Created {
                path: path.clone(),
                kind: FileKind::File,
            }
        );
        assert_eq!(second, VfsEvent::Changed { path });
    }

    #[test]
    fn read_text_goes_through_service() {
        let dir = TestDir::new("service-read");
        let service = VfsService::new(MessageBus::new());
        let path = dir.path.join("a.txt");
        service.write_text(&path, "hello").expect("写入");
        assert_eq!(service.read_text(&path).expect("读取"), "hello");
    }

    #[test]
    fn local_service_operations_publish_events_and_track_pointers() {
        let dir = TestDir::new("local-ops");
        let root = dir.path.clone();
        let service = VfsService::new(MessageBus::new());
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription = service.subscribe(move |event| log.borrow_mut().push(event.clone()));

        let source = root.join("source.txt");
        service.create_file(&source, "alpha").expect("创建文件");
        assert_eq!(
            events.borrow().last(),
            Some(&VfsEvent::Created {
                path: source.clone(),
                kind: FileKind::File,
            })
        );
        let stat = service.stat(&source).expect("stat");
        assert_eq!(stat.name(), "source.txt");
        assert_eq!(stat.metadata().kind, FileKind::File);
        assert_eq!(stat.metadata().file_type, FileType::Text);
        assert_eq!(stat.metadata().size, 5);
        assert!(matches!(
            service.create_file(&source, "again"),
            Err(VfsError::AlreadyExists { .. })
        ));

        let pointer = service.file_pointer(&source);
        assert_eq!(pointer.path().as_deref(), Some(source.as_path()));
        let renamed = root.join("renamed.txt");
        service.rename(&source, &renamed).expect("重命名");
        assert_eq!(pointer.path().as_deref(), Some(renamed.as_path()));
        assert_eq!(
            events.borrow().last(),
            Some(&VfsEvent::Renamed {
                from: source.clone(),
                to: renamed.clone(),
            })
        );

        let nested = root.join("nested");
        service.create_dir(&nested).expect("创建目录");
        assert_eq!(
            events.borrow().last(),
            Some(&VfsEvent::Created {
                path: nested.clone(),
                kind: FileKind::Directory,
            })
        );
        let moved = nested.join("moved.txt");
        service.move_path(&renamed, &moved).expect("跨目录移动");
        assert_eq!(pointer.path().as_deref(), Some(moved.as_path()));
        assert_eq!(service.read_text(&moved).expect("读移动后"), "alpha");

        let copied_dir = root.join("nested-copy");
        service.copy(&nested, &copied_dir).expect("复制目录");
        assert_eq!(
            service
                .read_text(&copied_dir.join("moved.txt"))
                .expect("读复制文件"),
            "alpha"
        );
        assert!(matches!(
            service.copy(&nested, &copied_dir),
            Err(VfsError::AlreadyExists { .. })
        ));

        let other = root.join("other");
        service.create_dir(&other).expect("建 other");
        let bad_rename = other.join("x.txt");
        assert!(matches!(
            service.rename(&moved, &bad_rename),
            Err(VfsError::InvalidOperation { .. })
        ));
        let inside = nested.join("inside");
        assert!(matches!(
            service.move_path(&nested, &inside),
            Err(VfsError::InvalidOperation { .. })
        ));

        service.delete(&nested).expect("递归删除目录");
        assert!(!pointer.is_valid());
        assert_eq!(pointer.path(), None);
        assert_eq!(
            events.borrow().last(),
            Some(&VfsEvent::Deleted {
                path: nested.clone(),
                kind: FileKind::Directory,
            })
        );
    }

    #[test]
    fn vfs_service_classifies_entries_and_metadata_using_file_type_registry() {
        use crate::file_types::{FileTypeDescriptor, FileTypeRegistry};

        let memory = MemoryFileSystem::new();
        let file_types = FileTypeRegistry::builtin();
        file_types
            .register(
                FileTypeDescriptor::new("zig", "Zig")
                    .with_extension("zig")
                    .with_icon("zig"),
            )
            .expect("注册");
        let service = VfsService::with_file_system_and_file_types(
            MessageBus::new(),
            Rc::new(memory),
            file_types,
        );
        let root = Path::new("proj");
        service.create_dir(root).expect("建目录");
        let file = root.join("main.zig");
        service
            .create_file(&file, "const x = 1;\n")
            .expect("建文件");
        let entries = service.read_dir(root).expect("列目录");
        assert_eq!(entries[0].file_type, FileType::Custom("zig".to_owned()));
        assert_eq!(
            service.stat(&file).expect("stat").metadata().file_type,
            FileType::Custom("zig".to_owned())
        );
        assert_eq!(
            service.metadata(&file).expect("metadata").file_type,
            FileType::Custom("zig".to_owned())
        );
    }

    #[test]
    fn memory_backend_can_replace_default_backend_and_share_state() {
        let memory = MemoryFileSystem::new();
        let service = VfsService::new(MessageBus::new());
        service.set_file_system(Rc::new(memory.clone()));
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription = service.subscribe(move |event| log.borrow_mut().push(event.clone()));

        let root = Path::new("proj");
        service.create_dir(root).expect("建工程");
        let main = root.join("main.rs");
        service
            .create_file(&main, "fn main() {}\n")
            .expect("建文件");
        service
            .write_text(&main, "fn main() { 1 }\n")
            .expect("改文件");
        assert_eq!(service.read_text(&main).expect("读取"), "fn main() { 1 }\n");
        assert_eq!(
            service.stat(&main).expect("stat").metadata().file_type,
            FileType::Rust
        );
        let copy = root.join("copy.rs");
        service.copy(&main, &copy).expect("复制");
        service
            .rename(&copy, &root.join("renamed.rs"))
            .expect("改名");
        let entries = service.read_dir(root).expect("列目录");
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["main.rs", "renamed.rs"]);
        assert_eq!(
            events.borrow().last(),
            Some(&VfsEvent::Renamed {
                from: copy,
                to: root.join("renamed.rs"),
            })
        );
        assert!(memory.is_file(&root.join("renamed.rs")));
        service.delete(root).expect("删除目录");
        assert!(service.read_dir(root).is_err());
    }
}
