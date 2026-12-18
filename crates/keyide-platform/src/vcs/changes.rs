//! VCS 本地变更列表模型（INF-P1.4a）：变更列表、包含状态、刷新事件与状态缓存。
//!
//! 该模型保持 VCS 中立：提供者只负责返回工作区状态快照，本模块负责把快照合并进
//! 本地变更列表（保留用户取消勾选的包含状态）、维护多个变更列表与活动列表，并向
//! 产品层广播刷新/包含状态/列表变化事件。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use futures::StreamExt as _;
use futures::channel::mpsc;

use super::{VcsChange, VcsChangeList, VcsError};

pub const DEFAULT_CHANGE_LIST_ID: &str = "default";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalChangeList {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub is_default: bool,
    pub changes: Vec<VcsChange>,
}

impl LocalChangeList {
    pub fn default_list(name: impl Into<String>) -> Self {
        Self {
            id: DEFAULT_CHANGE_LIST_ID.to_string(),
            name: name.into(),
            comment: String::new(),
            is_default: true,
            changes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeListEvent {
    Refreshed {
        version: u64,
        branch: Option<String>,
        change_count: usize,
    },
    InclusionChanged {
        version: u64,
        path: PathBuf,
        included: bool,
    },
    ActiveListChanged {
        version: u64,
        list_id: String,
    },
    ListsChanged {
        version: u64,
        active_list_id: String,
    },
}

pub struct ChangeListEventStream {
    receiver: mpsc::UnboundedReceiver<ChangeListEvent>,
}

impl ChangeListEventStream {
    pub async fn next(&mut self) -> Option<ChangeListEvent> {
        self.receiver.next().await
    }
}

pub struct ChangeListManager {
    root: PathBuf,
    branch: Option<String>,
    lists: Vec<LocalChangeList>,
    active_list_id: String,
    included: BTreeSet<PathBuf>,
    version: u64,
    next_list_number: u64,
    streams: RefCell<Vec<mpsc::UnboundedSender<ChangeListEvent>>>,
}

impl ChangeListManager {
    pub fn new(root: impl Into<PathBuf>, default_list_name: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            branch: None,
            lists: vec![LocalChangeList::default_list(default_list_name)],
            active_list_id: DEFAULT_CHANGE_LIST_ID.to_string(),
            included: BTreeSet::new(),
            version: 0,
            next_list_number: 1,
            streams: RefCell::new(Vec::new()),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn lists(&self) -> &[LocalChangeList] {
        &self.lists
    }

    pub fn active_list_id(&self) -> &str {
        &self.active_list_id
    }

    pub fn active_list(&self) -> Option<&LocalChangeList> {
        self.lists
            .iter()
            .find(|list| list.id == self.active_list_id)
    }

    /// 活动变更列表中的文件（默认列表即全部本地更改）。
    pub fn changes(&self) -> &[VcsChange] {
        self.active_list()
            .map(|list| list.changes.as_slice())
            .unwrap_or(&[])
    }

    pub fn all_changes(&self) -> Vec<VcsChange> {
        self.lists
            .iter()
            .flat_map(|list| list.changes.iter().cloned())
            .collect()
    }

    pub fn is_included(&self, path: &Path) -> bool {
        self.contains_path(path) && self.included.contains(path)
    }

    pub fn included_paths(&self) -> Vec<PathBuf> {
        self.lists
            .iter()
            .flat_map(|list| list.changes.iter())
            .filter(|change| self.included.contains(&change.path))
            .map(|change| change.path.clone())
            .collect()
    }

    pub fn included_changes(&self) -> Vec<VcsChange> {
        self.lists
            .iter()
            .flat_map(|list| list.changes.iter())
            .filter(|change| self.included.contains(&change.path))
            .cloned()
            .collect()
    }

    pub fn event_stream(&self) -> ChangeListEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.streams.borrow_mut().push(sender);
        ChangeListEventStream { receiver }
    }

    pub fn set_included(&mut self, path: &Path, included: bool) -> bool {
        if !self.contains_path(path) {
            return false;
        }
        let changed = if included {
            self.included.insert(path.to_path_buf())
        } else {
            self.included.remove(path)
        };
        if !changed {
            return false;
        }
        self.version = self.version.wrapping_add(1);
        self.emit(ChangeListEvent::InclusionChanged {
            version: self.version,
            path: path.to_path_buf(),
            included,
        });
        true
    }

    pub fn toggle_included(&mut self, path: &Path) -> Option<bool> {
        if !self.contains_path(path) {
            return None;
        }
        let next = !self.included.contains(path);
        self.set_included(path, next);
        Some(next)
    }

    pub fn set_all_included(&mut self, included: bool) -> usize {
        let paths: Vec<PathBuf> = self
            .lists
            .iter()
            .flat_map(|list| list.changes.iter())
            .map(|change| change.path.clone())
            .collect();
        let mut changed = 0;
        for path in paths {
            if self.set_included(&path, included) {
                changed += 1;
            }
        }
        changed
    }

    /// 用提供者返回的状态快照更新变更列表：保留现有列表归属与取消勾选状态，
    /// 新出现的变更自动加入默认列表并默认勾选，消失的变更被移除。
    pub fn apply_status(&mut self, snapshot: VcsChangeList) {
        self.root = snapshot.root;
        self.branch = snapshot.branch;
        let old_paths: BTreeSet<PathBuf> = self
            .lists
            .iter()
            .flat_map(|list| list.changes.iter())
            .map(|change| change.path.clone())
            .collect();
        let new_map: BTreeMap<PathBuf, VcsChange> = snapshot
            .changes
            .iter()
            .cloned()
            .map(|change| (change.path.clone(), change))
            .collect();
        let mut placed = BTreeSet::new();
        for list in &mut self.lists {
            list.changes.retain_mut(|change| {
                let Some(updated) = new_map.get(&change.path) else {
                    return false;
                };
                change.status = updated.status;
                placed.insert(change.path.clone());
                true
            });
        }
        let default_index = self
            .lists
            .iter()
            .position(|list| list.is_default)
            .unwrap_or(0);
        for change in snapshot.changes {
            if placed.contains(&change.path) {
                continue;
            }
            placed.insert(change.path.clone());
            if !old_paths.contains(&change.path) {
                self.included.insert(change.path.clone());
            }
            self.lists[default_index].changes.push(change);
        }
        self.included.retain(|path| new_map.contains_key(path));
        self.version = self.version.wrapping_add(1);
        let change_count = self.lists.iter().map(|list| list.changes.len()).sum();
        self.emit(ChangeListEvent::Refreshed {
            version: self.version,
            branch: self.branch.clone(),
            change_count,
        });
    }

    pub fn create_list(
        &mut self,
        name: impl Into<String>,
        make_active: bool,
    ) -> Result<String, VcsError> {
        let name = name.into();
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(VcsError::Failed("变更列表名称不能为空".to_string()));
        }
        if self.lists.iter().any(|list| list.name == name) {
            return Err(VcsError::Failed(format!("已存在同名变更列表：{name}")));
        }
        let id = format!("list-{}", self.next_list_number);
        self.next_list_number += 1;
        self.lists.push(LocalChangeList {
            id: id.clone(),
            name,
            comment: String::new(),
            is_default: false,
            changes: Vec::new(),
        });
        self.version = self.version.wrapping_add(1);
        if make_active {
            self.active_list_id = id.clone();
            self.emit(ChangeListEvent::ListsChanged {
                version: self.version,
                active_list_id: self.active_list_id.clone(),
            });
            self.emit(ChangeListEvent::ActiveListChanged {
                version: self.version,
                list_id: id.clone(),
            });
        } else {
            self.emit(ChangeListEvent::ListsChanged {
                version: self.version,
                active_list_id: self.active_list_id.clone(),
            });
        }
        Ok(id)
    }

    pub fn rename_list(&mut self, id: &str, name: impl Into<String>) -> Result<(), VcsError> {
        let name = name.into();
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(VcsError::Failed("变更列表名称不能为空".to_string()));
        }
        if self
            .lists
            .iter()
            .any(|list| list.id != id && list.name == name)
        {
            return Err(VcsError::Failed(format!("已存在同名变更列表：{name}")));
        }
        let Some(list) = self.lists.iter_mut().find(|list| list.id == id) else {
            return Err(VcsError::Failed("变更列表不存在".to_string()));
        };
        list.name = name;
        self.version = self.version.wrapping_add(1);
        self.emit(ChangeListEvent::ListsChanged {
            version: self.version,
            active_list_id: self.active_list_id.clone(),
        });
        Ok(())
    }

    pub fn remove_list(&mut self, id: &str) -> Result<(), VcsError> {
        let Some(index) = self.lists.iter().position(|list| list.id == id) else {
            return Err(VcsError::Failed("变更列表不存在".to_string()));
        };
        if self.lists[index].is_default {
            return Err(VcsError::Failed("默认变更列表不能删除".to_string()));
        }
        let was_active = self.active_list_id == id;
        let removed = self.lists.remove(index);
        let default_index = self
            .lists
            .iter()
            .position(|list| list.is_default)
            .unwrap_or(0);
        self.lists[default_index].changes.extend(removed.changes);
        if was_active {
            self.active_list_id = self.lists[default_index].id.clone();
        }
        self.version = self.version.wrapping_add(1);
        self.emit(ChangeListEvent::ListsChanged {
            version: self.version,
            active_list_id: self.active_list_id.clone(),
        });
        if was_active {
            self.emit(ChangeListEvent::ActiveListChanged {
                version: self.version,
                list_id: self.active_list_id.clone(),
            });
        }
        Ok(())
    }

    pub fn set_active_list(&mut self, id: &str) -> bool {
        if self.active_list_id == id || !self.lists.iter().any(|list| list.id == id) {
            return false;
        }
        self.active_list_id = id.to_string();
        self.version = self.version.wrapping_add(1);
        self.emit(ChangeListEvent::ActiveListChanged {
            version: self.version,
            list_id: id.to_string(),
        });
        true
    }

    pub fn move_to_list(&mut self, paths: &[PathBuf], list_id: &str) -> usize {
        if !self.lists.iter().any(|list| list.id == list_id) {
            return 0;
        }
        let mut moved = Vec::new();
        for list in &mut self.lists {
            let mut kept = Vec::with_capacity(list.changes.len());
            for change in list.changes.drain(..) {
                if paths.contains(&change.path) {
                    moved.push(change);
                } else {
                    kept.push(change);
                }
            }
            list.changes = kept;
        }
        let Some(target) = self.lists.iter_mut().find(|list| list.id == list_id) else {
            return 0;
        };
        let count = moved.len();
        target.changes.extend(moved);
        if count > 0 {
            self.version = self.version.wrapping_add(1);
            self.emit(ChangeListEvent::ListsChanged {
                version: self.version,
                active_list_id: self.active_list_id.clone(),
            });
        }
        count
    }

    fn contains_path(&self, path: &Path) -> bool {
        self.lists
            .iter()
            .any(|list| list.changes.iter().any(|change| change.path == path))
    }

    fn emit(&self, event: ChangeListEvent) {
        let mut streams = self.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }
}
