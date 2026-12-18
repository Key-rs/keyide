//! 内存文件系统：测试/虚拟工程用的 `VirtualFileSystem` 实现。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use super::{FileKind, FileMetadata, FileType, VfsEntry, VfsError, VirtualFileSystem, io_error};

#[derive(Clone)]
struct MemoryEntry {
    kind: FileKind,
    text: String,
    modified: SystemTime,
}

#[derive(Default)]
struct MemoryState {
    entries: BTreeMap<PathBuf, MemoryEntry>,
}

/// 共享同一内存树的文件系统句柄；克隆共享内容。
#[derive(Clone, Default)]
pub struct MemoryFileSystem {
    state: Rc<RefCell<MemoryState>>,
}

impl MemoryFileSystem {
    pub fn new() -> Self {
        Self::default()
    }

    /// 测试构造助手：写入一个（含父目录的）文本文件。
    pub fn with_file(self, path: impl AsRef<Path>, text: impl AsRef<str>) -> Self {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            self.create_dir(parent).expect("创建内存目录");
        }
        self.write_text(path, text.as_ref()).expect("写入内存文件");
        self
    }

    /// 测试构造助手：确保目录链存在。
    pub fn with_dir(self, path: impl AsRef<Path>) -> Self {
        self.create_dir(path.as_ref()).expect("创建内存目录");
        self
    }

    fn is_rootish(path: &Path) -> bool {
        path.as_os_str().is_empty() || path == Path::new("/")
    }

    fn parent_exists(state: &MemoryState, path: &Path) -> bool {
        match path.parent() {
            None => true,
            Some(parent) if Self::is_rootish(parent) => true,
            Some(parent) => matches!(
                state.entries.get(parent),
                Some(entry) if entry.kind == FileKind::Directory
            ),
        }
    }

    fn missing_parent(path: &Path) -> VfsError {
        io_error(
            path,
            "创建",
            &std::io::Error::new(std::io::ErrorKind::NotFound, "父目录不存在"),
        )
    }

    fn normalize_lookup<'a>(state: &'a MemoryState, path: &Path) -> Option<&'a MemoryEntry> {
        if Self::is_rootish(path) {
            return None;
        }
        state.entries.get(path)
    }

    fn move_subtree(state: &mut MemoryState, from: &Path, to: &Path) {
        let keys: Vec<PathBuf> = state
            .entries
            .keys()
            .filter(|key| key.as_path() == from || key.starts_with(from))
            .cloned()
            .collect();
        let mut moved = Vec::with_capacity(keys.len());
        for key in keys {
            if let Some(entry) = state.entries.remove(&key) {
                let relative = key.strip_prefix(from).unwrap_or_else(|_| Path::new(""));
                let destination = if relative.as_os_str().is_empty() {
                    to.to_path_buf()
                } else {
                    to.join(relative)
                };
                moved.push((destination, entry));
            }
        }
        for (destination, entry) in moved {
            state.entries.insert(destination, entry);
        }
    }
}

impl VirtualFileSystem for MemoryFileSystem {
    fn read_dir(&self, dir: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        let state = self.state.borrow();
        if !Self::is_rootish(dir) {
            match state.entries.get(dir) {
                Some(entry) if entry.kind == FileKind::Directory => {}
                Some(_) => {
                    return Err(VfsError::NotDirectory {
                        path: dir.to_path_buf(),
                    });
                }
                None => {
                    return Err(VfsError::NotFound {
                        path: dir.to_path_buf(),
                    });
                }
            }
        }
        let mut entries: Vec<VfsEntry> = state
            .entries
            .iter()
            .filter(|(path, _)| path.parent() == Some(dir))
            .map(|(path, entry)| VfsEntry {
                path: path.clone(),
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                kind: entry.kind,
                file_type: if entry.kind == FileKind::File {
                    FileType::from_path(path)
                } else {
                    FileType::Unknown
                },
            })
            .collect();
        entries.sort_by_cached_key(|entry| {
            let group = match entry.kind {
                FileKind::Directory => 0u8,
                FileKind::File => 1u8,
            };
            (group, entry.name.to_lowercase(), entry.name.clone())
        });
        Ok(entries)
    }

    fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        let state = self.state.borrow();
        let entry = Self::normalize_lookup(&state, path).ok_or_else(|| VfsError::NotFound {
            path: path.to_path_buf(),
        })?;
        if entry.kind != FileKind::File || entry.text.contains('\0') {
            return Err(VfsError::NotText {
                path: path.to_path_buf(),
            });
        }
        Ok(entry.text.clone())
    }

    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        let mut state = self.state.borrow_mut();
        if let Some(entry) = state.entries.get(path)
            && entry.kind == FileKind::Directory
        {
            return Err(io_error(
                path,
                "写入",
                &std::io::Error::new(std::io::ErrorKind::IsADirectory, "目标是目录"),
            ));
        }
        if !Self::parent_exists(&state, path) {
            return Err(Self::missing_parent(path));
        }
        state.entries.insert(
            path.to_path_buf(),
            MemoryEntry {
                kind: FileKind::File,
                text: text.to_owned(),
                modified: SystemTime::now(),
            },
        );
        Ok(())
    }

    fn is_dir(&self, path: &Path) -> bool {
        if Self::is_rootish(path) {
            return true;
        }
        let state = self.state.borrow();
        matches!(
            state.entries.get(path),
            Some(entry) if entry.kind == FileKind::Directory
        )
    }

    fn is_file(&self, path: &Path) -> bool {
        if Self::is_rootish(path) {
            return false;
        }
        let state = self.state.borrow();
        matches!(
            state.entries.get(path),
            Some(entry) if entry.kind == FileKind::File
        )
    }

    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        if Self::is_rootish(path) {
            return Ok(FileMetadata::for_directory(None, false));
        }
        let state = self.state.borrow();
        let entry = state.entries.get(path).ok_or_else(|| VfsError::NotFound {
            path: path.to_path_buf(),
        })?;
        match entry.kind {
            FileKind::Directory => Ok(FileMetadata::for_directory(Some(entry.modified), false)),
            FileKind::File => Ok(FileMetadata::for_file(
                path,
                entry.text.len() as u64,
                Some(entry.modified),
                false,
            )),
        }
    }

    fn create_dir(&self, path: &Path) -> Result<(), VfsError> {
        if Self::is_rootish(path) {
            return Ok(());
        }
        let mut state = self.state.borrow_mut();
        if let Some(entry) = state.entries.get(path) {
            return if entry.kind == FileKind::Directory {
                Ok(())
            } else {
                Err(VfsError::AlreadyExists {
                    path: path.to_path_buf(),
                })
            };
        }
        let mut chain: Vec<&Path> = path
            .ancestors()
            .filter(|ancestor| !ancestor.as_os_str().is_empty() && *ancestor != Path::new("/"))
            .collect();
        chain.reverse();
        for ancestor in chain {
            if let Some(entry) = state.entries.get(ancestor) {
                if entry.kind != FileKind::Directory {
                    return Err(VfsError::AlreadyExists {
                        path: ancestor.to_path_buf(),
                    });
                }
                continue;
            }
            state.entries.insert(
                ancestor.to_path_buf(),
                MemoryEntry {
                    kind: FileKind::Directory,
                    text: String::new(),
                    modified: SystemTime::now(),
                },
            );
        }
        Ok(())
    }

    fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        let mut state = self.state.borrow_mut();
        if state.entries.contains_key(path) || Self::is_rootish(path) {
            return Err(VfsError::AlreadyExists {
                path: path.to_path_buf(),
            });
        }
        if !Self::parent_exists(&state, path) {
            return Err(Self::missing_parent(path));
        }
        state.entries.insert(
            path.to_path_buf(),
            MemoryEntry {
                kind: FileKind::File,
                text: text.to_owned(),
                modified: SystemTime::now(),
            },
        );
        Ok(())
    }

    fn delete(&self, path: &Path) -> Result<(), VfsError> {
        if Self::is_rootish(path) {
            return Err(VfsError::InvalidOperation {
                path: path.to_path_buf(),
                message: "不能删除根目录".to_owned(),
            });
        }
        let mut state = self.state.borrow_mut();
        let Some(entry) = state.entries.get(path) else {
            return Err(VfsError::NotFound {
                path: path.to_path_buf(),
            });
        };
        if entry.kind == FileKind::Directory {
            state
                .entries
                .retain(|key, _| !(key.as_path() == path || key.starts_with(path)));
        } else {
            state.entries.remove(path);
        }
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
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

    fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        if from == to {
            return Ok(());
        }
        let mut state = self.state.borrow_mut();
        let Some(entry) = state.entries.get(from) else {
            return Err(VfsError::NotFound {
                path: from.to_path_buf(),
            });
        };
        if state.entries.contains_key(to) {
            return Err(VfsError::AlreadyExists {
                path: to.to_path_buf(),
            });
        }
        if entry.kind == FileKind::Directory && to.starts_with(from) {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "不能把目录移动到自身内部".to_owned(),
            });
        }
        if !Self::parent_exists(&state, to) {
            return Err(Self::missing_parent(to));
        }
        Self::move_subtree(&mut state, from, to);
        Ok(())
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        if from == to {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "源路径与目标路径相同".to_owned(),
            });
        }
        let mut state = self.state.borrow_mut();
        let Some(source) = state.entries.get(from).cloned() else {
            return Err(VfsError::NotFound {
                path: from.to_path_buf(),
            });
        };
        if state.entries.contains_key(to) {
            return Err(VfsError::AlreadyExists {
                path: to.to_path_buf(),
            });
        }
        if source.kind == FileKind::Directory && to.starts_with(from) {
            return Err(VfsError::InvalidOperation {
                path: from.to_path_buf(),
                message: "不能把目录复制到自身内部".to_owned(),
            });
        }
        if !Self::parent_exists(&state, to) {
            return Err(Self::missing_parent(to));
        }
        let copies: Vec<(PathBuf, MemoryEntry)> = state
            .entries
            .iter()
            .filter(|(key, _)| key.as_path() == from || key.starts_with(from))
            .map(|(key, entry)| {
                let relative = key.strip_prefix(from).unwrap_or_else(|_| Path::new(""));
                let destination = if relative.as_os_str().is_empty() {
                    to.to_path_buf()
                } else {
                    to.join(relative)
                };
                (
                    destination,
                    MemoryEntry {
                        kind: entry.kind,
                        text: entry.text.clone(),
                        modified: SystemTime::now(),
                    },
                )
            })
            .collect();
        for (destination, entry) in copies {
            state.entries.insert(destination, entry);
        }
        Ok(())
    }
}
