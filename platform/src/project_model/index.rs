//! `ProjectFileIndex`：按路径反查 Module、内容根、源码根与排除状态。

use std::path::{Path, PathBuf};

use super::types::{ContentRoot, ProjectModelSnapshot, SourceRoot};

/// 路径在工程模型中的归属结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLocation {
    pub module_id: String,
    pub module_name: String,
    pub content_root: PathBuf,
    pub source_root: Option<SourceRoot>,
    pub excluded: bool,
}

#[derive(Clone, Debug)]
struct IndexedContentRoot {
    module_id: String,
    module_name: String,
    root: ContentRoot,
}

/// 由模型快照构建的只读文件索引；内容根按最长前缀匹配。
#[derive(Clone, Debug, Default)]
pub struct ProjectFileIndex {
    roots: Vec<IndexedContentRoot>,
}

impl ProjectFileIndex {
    pub fn build(snapshot: &ProjectModelSnapshot) -> Self {
        let mut roots = Vec::new();
        for module in &snapshot.modules {
            for content_root in &module.content_roots {
                roots.push(IndexedContentRoot {
                    module_id: module.id.clone(),
                    module_name: module.name.clone(),
                    root: content_root.clone(),
                });
            }
        }
        Self { roots }
    }

    pub fn locate(&self, path: &Path) -> Option<FileLocation> {
        let mut best: Option<&IndexedContentRoot> = None;
        let mut best_len = 0usize;
        for entry in &self.roots {
            if path.starts_with(&entry.root.path) {
                let len = path_key_len(&entry.root.path);
                if best.is_none() || len > best_len {
                    best = Some(entry);
                    best_len = len;
                }
            }
        }
        let entry = best?;
        let excluded = entry
            .root
            .excluded
            .iter()
            .any(|excluded| path.starts_with(excluded));
        let source_root = entry
            .root
            .source_roots
            .iter()
            .filter(|source| path.starts_with(&source.path))
            .max_by_key(|source| path_key_len(&source.path))
            .cloned();
        Some(FileLocation {
            module_id: entry.module_id.clone(),
            module_name: entry.module_name.clone(),
            content_root: entry.root.path.clone(),
            source_root,
            excluded,
        })
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        self.locate(path).is_some_and(|location| location.excluded)
    }
}

fn path_key_len(path: &Path) -> usize {
    path.as_os_str().len()
}
