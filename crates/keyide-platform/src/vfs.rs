//! VFS 虚拟文件系统：本地目录/文本文件读写、文件类型识别与变更事件。

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::bus::{MessageBus, Subscription, Topic};

/// 目录项的类别；目录不在 `FileType` 中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    File,
    Directory,
}

/// 文件的语法/图标分类，由扩展名（忽略大小写）决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
}

impl FileType {
    /// 按扩展名小写判断文件类型；无扩展名或无法解码扩展名时为 `Unknown`。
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

    /// 稳定的字符串标识，供图标/资源映射使用。
    pub const fn id(self) -> &'static str {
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
            Self::Io { path, message } => {
                write!(f, "文件系统 IO 失败 {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for VfsError {}

fn io_error(path: &Path, action: &str, err: &std::io::Error) -> VfsError {
    VfsError::Io {
        path: path.to_path_buf(),
        message: format!("{action}失败: {err}"),
    }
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
}

/// VFS 变更事件；订阅方据此刷新树或编辑器缓存。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsEvent {
    DirectoryRefreshed { path: PathBuf },
    FileWritten { path: PathBuf },
}

/// VFS 事件的全局主题名。
pub const VFS_EVENTS: Topic<VfsEvent> = Topic::new("keyide.vfs.events");

/// 带消息总线的 VFS 服务；克隆共享同一总线与订阅表。
#[derive(Clone)]
pub struct VfsService {
    bus: MessageBus,
    fs: LocalFileSystem,
}

impl VfsService {
    pub fn new(bus: MessageBus) -> Self {
        Self {
            bus,
            fs: LocalFileSystem,
        }
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.bus
    }

    /// 纯读取目录，不发布事件。
    pub fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        self.fs.read_dir(dir)
    }

    /// 读取目录并在成功后发布 `DirectoryRefreshed`。
    pub fn refresh_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        let entries = self.fs.read_dir(dir)?;
        self.bus.publish(
            &VFS_EVENTS,
            &VfsEvent::DirectoryRefreshed {
                path: dir.to_path_buf(),
            },
        );
        Ok(entries)
    }

    pub fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        self.fs.read_text(path)
    }

    /// 写入文本并在成功后发布 `FileWritten`。
    pub fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        self.fs.write_text(path, text)?;
        self.bus.publish(
            &VFS_EVENTS,
            &VfsEvent::FileWritten {
                path: path.to_path_buf(),
            },
        );
        Ok(())
    }

    pub fn subscribe(&self, handler: impl Fn(&VfsEvent) + 'static) -> Subscription {
        self.bus.subscribe(&VFS_EVENTS, handler)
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
            .map(|entry| (entry.name.as_str(), entry.kind, entry.file_type))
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
            vec![VfsEvent::FileWritten { path: path.clone() }]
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
            vec![VfsEvent::DirectoryRefreshed {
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
    fn read_text_goes_through_service() {
        let dir = TestDir::new("service-read");
        let service = VfsService::new(MessageBus::new());
        let path = dir.path.join("a.txt");
        service.write_text(&path, "hello").expect("写入");
        assert_eq!(service.read_text(&path).expect("读取"), "hello");
    }
}
