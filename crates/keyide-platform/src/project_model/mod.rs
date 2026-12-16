//! 平台工程模型（P4）：Module / 内容根 / 源码根 / 依赖 / Library / SDK。
//!
//! `ProjectModel` 是 Project 级服务：持有当前快照，`replace`/`clear` 递增 revision 并在
//! `PROJECT_MODEL_CHANGED` Topic 上广播；外部构建系统（CMake 等）经 `external_system`
//! 产出 `ProjectModelSnapshot` 后写入这里，Project View 与语言运行时间接消费。

mod index;
mod types;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::Path;

use crate::bus::{MessageBus, Topic};

pub use index::{FileLocation, ProjectFileIndex};
pub use types::{
    ContentRoot, DependencyScope, Library, Module, ModuleKind, OrderEntry, ProjectModelSnapshot,
    Sdk, SourceRoot, SourceRootKind,
};

/// 工程模型变更事件（`PROJECT_MODEL_CHANGED` 的载荷）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectModelChange {
    pub revision: u64,
    pub modules: usize,
    pub cleared: bool,
}

pub const PROJECT_MODEL_CHANGED: Topic<ProjectModelChange> = Topic::new("project-model.changed");

struct ModelState {
    snapshot: ProjectModelSnapshot,
    revision: u64,
}

/// Project 级工程模型服务（主线程 `RefCell`，工作副本用不可变快照）。
pub struct ProjectModel {
    state: RefCell<ModelState>,
    bus: MessageBus,
}

impl ProjectModel {
    pub fn new(bus: MessageBus) -> Self {
        Self {
            state: RefCell::new(ModelState {
                snapshot: ProjectModelSnapshot::default(),
                revision: 0,
            }),
            bus,
        }
    }

    pub fn snapshot(&self) -> ProjectModelSnapshot {
        self.state.borrow().snapshot.clone()
    }

    pub fn revision(&self) -> u64 {
        self.state.borrow().revision
    }

    pub fn file_index(&self) -> ProjectFileIndex {
        ProjectFileIndex::build(&self.state.borrow().snapshot)
    }

    pub fn locate(&self, path: &Path) -> Option<FileLocation> {
        self.file_index().locate(path)
    }

    /// 用导入结果替换整个工程模型，并广播变更。
    pub fn replace(&self, snapshot: ProjectModelSnapshot) -> u64 {
        let revision = {
            let mut state = self.state.borrow_mut();
            state.revision += 1;
            state.snapshot = snapshot;
            state.revision
        };
        self.publish(revision, false);
        revision
    }

    /// 清空模型（工程切换/导入失败降级），并广播变更。
    pub fn clear(&self) -> u64 {
        let revision = {
            let mut state = self.state.borrow_mut();
            state.revision += 1;
            state.snapshot = ProjectModelSnapshot::default();
            state.revision
        };
        self.publish(revision, true);
        revision
    }

    fn publish(&self, revision: u64, cleared: bool) {
        let modules = self.state.borrow().snapshot.modules.len();
        self.bus.publish(
            &PROJECT_MODEL_CHANGED,
            &ProjectModelChange {
                revision,
                modules,
                cleared,
            },
        );
    }
}
