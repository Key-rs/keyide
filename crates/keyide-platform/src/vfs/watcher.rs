//! 节流扫描式 VFS watcher：周期重扫监视根并 diff 出 Created/Deleted/Changed 事件。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use super::{FileKind, VfsError, VfsEvent, VfsService};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fingerprint {
    kind: FileKind,
    size: u64,
    modified: Option<SystemTime>,
}

type Snapshot = BTreeMap<PathBuf, Fingerprint>;

/// 扫描式 watcher：`watch` 建立快照，`poll` 按 `min_interval` 节流重扫并发布统一 VFS 事件。
#[derive(Clone)]
pub struct VfsWatcher {
    vfs: VfsService,
    roots: Rc<RefCell<BTreeMap<PathBuf, Snapshot>>>,
    last_scan: Rc<RefCell<Option<Instant>>>,
    min_interval: Duration,
}

impl VfsWatcher {
    pub fn new(vfs: VfsService) -> Self {
        Self {
            vfs,
            roots: Rc::new(RefCell::new(BTreeMap::new())),
            last_scan: Rc::new(RefCell::new(None)),
            min_interval: Duration::ZERO,
        }
    }

    pub fn with_throttle(vfs: VfsService, min_interval: Duration) -> Self {
        let mut watcher = Self::new(vfs);
        watcher.min_interval = min_interval;
        watcher
    }

    pub fn watched_roots(&self) -> Vec<PathBuf> {
        self.roots.borrow().keys().cloned().collect()
    }

    /// 记录目录树当前快照；之后 `poll` 与这份快照对比。
    pub fn watch(&self, root: &Path) -> Result<(), VfsError> {
        let snapshot = self.snapshot(root)?;
        self.roots.borrow_mut().insert(root.to_path_buf(), snapshot);
        Ok(())
    }

    pub fn unwatch(&self, root: &Path) {
        self.roots.borrow_mut().remove(root);
    }

    /// 节流扫描：距上次成功扫描不足 `min_interval` 时返回空表且不重扫。
    pub fn poll(&self) -> Result<Vec<VfsEvent>, VfsError> {
        if let Some(last) = *self.last_scan.borrow()
            && last.elapsed() < self.min_interval
        {
            return Ok(Vec::new());
        }
        self.scan()
    }

    /// 忽略节流间隔立即扫描。
    pub fn poll_force(&self) -> Result<Vec<VfsEvent>, VfsError> {
        self.scan()
    }

    fn scan(&self) -> Result<Vec<VfsEvent>, VfsError> {
        let roots: Vec<PathBuf> = self.roots.borrow().keys().cloned().collect();
        let mut all_events = Vec::new();
        for root in roots {
            let previous = self.roots.borrow().get(&root).cloned().unwrap_or_default();
            let next = self.snapshot(&root)?;
            let events = diff_snapshots(&previous, &next);
            self.roots.borrow_mut().insert(root, next);
            for event in events {
                self.vfs.emit(event.clone());
                all_events.push(event);
            }
        }
        *self.last_scan.borrow_mut() = Some(Instant::now());
        Ok(all_events)
    }

    fn snapshot(&self, root: &Path) -> Result<Snapshot, VfsError> {
        let mut out = Snapshot::new();
        match self.vfs.read_dir(root) {
            Ok(entries) => {
                for entry in entries {
                    self.collect_entry(&entry.path, entry.kind, &mut out)?;
                }
            }
            Err(VfsError::NotFound { .. }) => return Ok(out),
            Err(err) => return Err(err),
        }
        Ok(out)
    }

    fn collect_entry(
        &self,
        path: &Path,
        kind: FileKind,
        out: &mut Snapshot,
    ) -> Result<(), VfsError> {
        let metadata = match self.vfs.metadata(path) {
            Ok(metadata) => metadata,
            Err(VfsError::NotFound { .. }) => return Ok(()),
            Err(err) => return Err(err),
        };
        out.insert(
            path.to_path_buf(),
            Fingerprint {
                kind,
                size: metadata.size,
                modified: metadata.modified,
            },
        );
        if kind == FileKind::Directory {
            match self.vfs.read_dir(path) {
                Ok(entries) => {
                    for entry in entries {
                        self.collect_entry(&entry.path, entry.kind, out)?;
                    }
                }
                Err(VfsError::NotFound { .. }) => {}
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }
}

fn diff_snapshots(previous: &Snapshot, next: &Snapshot) -> Vec<VfsEvent> {
    let mut events = Vec::new();
    for (path, old) in previous {
        if !next.contains_key(path) {
            events.push(VfsEvent::Deleted {
                path: path.clone(),
                kind: old.kind,
            });
        }
    }
    for (path, new) in next {
        match previous.get(path) {
            None => events.push(VfsEvent::Created {
                path: path.clone(),
                kind: new.kind,
            }),
            Some(old) if old.kind != new.kind => {
                events.push(VfsEvent::Deleted {
                    path: path.clone(),
                    kind: old.kind,
                });
                events.push(VfsEvent::Created {
                    path: path.clone(),
                    kind: new.kind,
                });
            }
            Some(old)
                if new.kind == FileKind::File
                    && (old.size != new.size || old.modified != new.modified) =>
            {
                events.push(VfsEvent::Changed { path: path.clone() });
            }
            Some(_) => {}
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::MessageBus;
    use crate::vfs::{MemoryFileSystem, VirtualFileSystem};

    fn memory_vfs() -> (VfsService, MemoryFileSystem) {
        let memory = MemoryFileSystem::new();
        let vfs = VfsService::with_file_system(MessageBus::new(), Rc::new(memory.clone()));
        (vfs, memory)
    }

    #[test]
    fn poll_detects_created_changed_and_deleted_files_and_publishes_events() {
        let (vfs, memory) = memory_vfs();
        let root = PathBuf::from("watch-root");
        memory.create_dir(&root).expect("建根");
        memory
            .create_file(&root.join("a.txt"), "one")
            .expect("建文件");
        let watcher = VfsWatcher::new(vfs.clone());
        watcher.watch(&root).expect("开始监视");
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription = vfs.subscribe(move |event| log.borrow_mut().push(event.clone()));

        // 同一内存树外部写：改内容（长度变化）+ 新增 + 删除。
        memory
            .write_text(&root.join("a.txt"), "one-changed")
            .expect("改文件");
        memory
            .create_file(&root.join("b.txt"), "new")
            .expect("新增文件");
        memory.delete(&root.join("a.txt")).expect("删除");
        memory
            .create_file(&root.join("a.txt"), "reborn")
            .expect("重建同名文件");
        // 最后一次状态：a.txt 仍存在且内容不同（size 5 vs 3），b.txt 新增。
        let emitted = watcher.poll().expect("poll");
        assert_eq!(
            emitted,
            vec![
                VfsEvent::Changed {
                    path: root.join("a.txt"),
                },
                VfsEvent::Created {
                    path: root.join("b.txt"),
                    kind: FileKind::File,
                },
            ]
        );
        assert_eq!(*events.borrow(), emitted);
        let clean = watcher.poll().expect("无变化");
        assert!(clean.is_empty());

        memory.delete(&root.join("b.txt")).expect("删除 b");
        let deleted = watcher.poll().expect("检测删除");
        assert_eq!(
            deleted,
            vec![VfsEvent::Deleted {
                path: root.join("b.txt"),
                kind: FileKind::File,
            }]
        );
    }

    #[test]
    fn poll_reports_changed_when_size_or_modified_changes() {
        let (vfs, memory) = memory_vfs();
        let root = PathBuf::from("watch-change");
        memory.create_dir(&root).expect("建根");
        memory
            .create_file(&root.join("a.txt"), "v1")
            .expect("建文件");
        let watcher = VfsWatcher::new(vfs);
        watcher.watch(&root).expect("监视");
        memory
            .write_text(&root.join("a.txt"), "version-2")
            .expect("修改");
        assert_eq!(
            watcher.poll().expect("poll"),
            vec![VfsEvent::Changed {
                path: root.join("a.txt"),
            }]
        );
    }

    #[test]
    fn throttle_limits_poll_until_force_or_interval() {
        let (vfs, memory) = memory_vfs();
        let root = PathBuf::from("watch-throttle");
        memory.create_dir(&root).expect("建根");
        memory.create_file(&root.join("a.txt"), "1").expect("建");
        let watcher = VfsWatcher::with_throttle(vfs, Duration::from_secs(60));
        watcher.watch(&root).expect("监视");
        memory.create_file(&root.join("b.txt"), "2").expect("新增");
        let first = watcher.poll().expect("首次扫描");
        assert_eq!(first.len(), 1);
        memory
            .create_file(&root.join("c.txt"), "3")
            .expect("再新增");
        assert!(watcher.poll().expect("节流窗口内").is_empty());
        assert_eq!(watcher.poll_force().expect("强制扫描").len(), 1);
    }
}
