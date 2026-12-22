//! 真实文件树状态（P2）：根目录扫描走 `TaskService` + 工程级 `Readiness`，子目录按需懒加载。
//!
//! 纯状态与 VFS 调用在 `FileTreeState`；`dock/tree.rs` 只把 `visible_rows()` 按 IDEA `Tree`
//! 令牌摆到画面上。扫描完成回调运行在前台（`TaskService::spawn_with_completion`），释放
//! `ReadinessGuard` 并通知观察者重绘。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, Task};
use keyide_platform::application::Project;
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::project_model::{ProjectModel, ProjectModelSnapshot, WorkspaceModel};
use keyide_platform::readiness::ReadinessKind;
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};
use keyide_platform::vfs::{FileKind, FileType, LocalFileSystem, VfsEntry, VfsEvent, VfsService};

use crate::runtime::TaskServiceGpuiExt as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeBranch {
    Leaf,
    Collapsed,
    Expanded,
}

#[derive(Clone, Debug)]
pub struct TreeRow {
    pub path: PathBuf,
    pub label: String,
    pub kind: FileKind,
    pub file_type: FileType,
    pub depth: u32,
    pub branch: TreeBranch,
    pub selected: bool,
    pub path_hint: Option<String>,
    /// 模型分组行携带的 Module id；普通文件/目录行为 `None`。
    pub module: Option<String>,
}

struct FolderScan {
    entries: Vec<VfsEntry>,
}

pub struct FileTreeState {
    project: Option<Project>,
    root: Option<PathBuf>,
    children: HashMap<PathBuf, Vec<VfsEntry>>,
    expanded: HashSet<PathBuf>,
    expanded_modules: HashSet<String>,
    model: ProjectModelSnapshot,
    workspace_excluded: Vec<PathBuf>,
    vfs: Option<VfsService>,
    file_types: FileTypeRegistry,
    selected: Option<PathBuf>,
    load_error: Option<String>,
    _scan_task: Option<TaskHandle<FolderScan>>,
    _model_task: Option<Task<()>>,
    _vfs_task: Option<Task<()>>,
}

impl FileTreeState {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            project: None,
            root: None,
            children: HashMap::new(),
            expanded: HashSet::new(),
            expanded_modules: HashSet::new(),
            model: ProjectModelSnapshot::default(),
            workspace_excluded: Vec::new(),
            vfs: None,
            file_types: FileTypeRegistry::new(),
            selected: None,
            load_error: None,
            _scan_task: None,
            _model_task: None,
            _vfs_task: None,
        }
    }

    fn project(&self, cx: &App) -> Option<Project> {
        self.project
            .clone()
            .or_else(|| crate::host::host_project(cx))
    }

    /// 当前工程根；未打开文件夹时为 `None`。
    #[allow(dead_code)] // P2 状态查询入口（测试/后续切片）
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)] // P2 错误展示入口（测试/后续切片）
    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// 切换工程根目录：清空缓存，根节点默认展开并选中，后台扫描根目录条目。
    pub fn open_folder(&mut self, root: &Path, project: &Project, cx: &mut Context<Self>) {
        self.project = Some(project.clone());
        self.children.clear();
        self.expanded.clear();
        self.expanded_modules.clear();
        let workspace = project.model().workspace();
        self.model = workspace.snapshot.clone();
        self.workspace_excluded = workspace.excluded_dirs.clone();
        self.vfs = Some(project.vfs().clone());
        self.file_types = project.vfs().file_types();
        self.load_error = None;
        self._scan_task = None;
        self._model_task = None;
        self._vfs_task = None;
        self.root = Some(root.to_path_buf());
        self.expanded.insert(root.to_path_buf());
        self.selected = Some(root.to_path_buf());
        if let Some(model) = project.services().get::<ProjectModel>() {
            let mut events = model.event_stream();
            self._model_task = Some(cx.spawn(async move |weak, cx| {
                while events.next().await.is_some() {
                    if weak
                        .update(cx, |state, cx| {
                            if let Some(project) = state.project(cx) {
                                let workspace = project.model().workspace();
                                state.set_workspace_model(&workspace, cx);
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        let mut vfs_events = project.vfs().event_stream();
        self._vfs_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = vfs_events.next().await {
                if weak
                    .update(cx, |state, cx| state.on_vfs_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));

        let guard = project.readiness().begin(ReadinessKind::Importing);
        let tasks = project.tasks();
        let weak = cx.weak_entity();
        let work_root = root.to_path_buf();
        let callback_root = root.to_path_buf();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            "扫描文件夹",
            move |cancel, progress| async move {
                progress.set_stage("扫描文件夹");
                cancel.check()?;
                let entries = LocalFileSystem
                    .read_dir(&work_root)
                    .map_err(|err| TaskError::Failed(err.to_string()))?;
                progress.set_progress(1, Some(1));
                Ok(FolderScan { entries })
            },
            move |app, result, outcome| {
                drop(guard);
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |state: &mut FileTreeState, cx| {
                    match result {
                        Some(scan) => {
                            let mut entries = scan.entries.clone();
                            for entry in &mut entries {
                                if entry.kind == FileKind::File {
                                    entry.file_type = state.file_types.file_type(&entry.path);
                                }
                            }
                            state.children.insert(callback_root.clone(), entries);
                            state.load_error = None;
                        }
                        None => {
                            if let Some(message) = failure {
                                state.load_error = Some(message);
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._scan_task = Some(handle);
        cx.notify();
    }

    /// 设置工程模型：模型非空时 Project 树改为 Module/内容根分组，空模型退回文件夹树。
    pub fn set_project_model(&mut self, model: ProjectModelSnapshot, cx: &mut Context<Self>) {
        self.set_workspace_model_parts(model, Vec::new(), cx);
    }

    /// 用完整 WorkspaceModel 更新树（快照 + 排除目录；空模型退回文件夹树）。
    pub fn set_workspace_model(&mut self, workspace: &WorkspaceModel, cx: &mut Context<Self>) {
        self.set_workspace_model_parts(
            workspace.snapshot.clone(),
            workspace.excluded_dirs.clone(),
            cx,
        );
    }

    fn set_workspace_model_parts(
        &mut self,
        model: ProjectModelSnapshot,
        excluded: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if self.model == model && self.workspace_excluded == excluded {
            return;
        }
        let previous_ids: HashSet<String> = self
            .model
            .modules
            .iter()
            .map(|module| module.id.clone())
            .collect();
        let mut expanded = self.expanded_modules.clone();
        expanded.retain(|id| model.modules.iter().any(|module| &module.id == id));
        for module in &model.modules {
            if !previous_ids.contains(&module.id) {
                expanded.insert(module.id.clone());
            }
        }
        self.expanded_modules = expanded;
        self.model = model;
        self.workspace_excluded = excluded;
        cx.notify();
    }

    pub fn toggle_module(&mut self, module_id: &str, cx: &mut Context<Self>) {
        if !self.expanded_modules.remove(module_id) {
            self.expanded_modules.insert(module_id.to_string());
        }
        cx.notify();
    }

    pub fn visible_rows(&self) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        let Some(root) = &self.root else {
            return rows;
        };
        let label = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        let expanded = self.expanded.contains(root);
        rows.push(TreeRow {
            path: root.clone(),
            label,
            kind: FileKind::Directory,
            file_type: FileType::unknown(),
            depth: 0,
            branch: if expanded {
                TreeBranch::Expanded
            } else {
                TreeBranch::Collapsed
            },
            selected: self.selected.as_deref() == Some(root.as_path()),
            path_hint: Some(root.to_string_lossy().into_owned()),
            module: None,
        });
        if !expanded {
            return rows;
        }
        if self.model.modules.is_empty() {
            if let Some(entries) = self.children.get(root) {
                self.push_children(entries, 1, &mut rows);
            }
            return rows;
        }
        let mut modules: Vec<_> = self.model.modules.iter().collect();
        modules.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        for module in modules {
            let module_expanded = self.expanded_modules.contains(&module.id);
            let first_root = module
                .content_roots
                .first()
                .map(|content| content.path.clone())
                .unwrap_or_else(|| root.clone());
            rows.push(TreeRow {
                path: first_root,
                label: module.name.clone(),
                kind: FileKind::Directory,
                file_type: FileType::unknown(),
                depth: 1,
                branch: if module_expanded {
                    TreeBranch::Expanded
                } else {
                    TreeBranch::Collapsed
                },
                selected: false,
                path_hint: None,
                module: Some(module.id.clone()),
            });
            if !module_expanded {
                continue;
            }
            let mut content_roots: Vec<&std::path::Path> = module
                .content_roots
                .iter()
                .map(|content| content.path.as_path())
                .collect();
            content_roots.sort();
            content_roots.dedup();
            for content_path in content_roots {
                let dir_expanded = self.expanded.contains(content_path);
                rows.push(TreeRow {
                    path: content_path.to_path_buf(),
                    label: relative_label(root, content_path),
                    kind: FileKind::Directory,
                    file_type: FileType::unknown(),
                    depth: 2,
                    branch: if dir_expanded {
                        TreeBranch::Expanded
                    } else {
                        TreeBranch::Collapsed
                    },
                    selected: self.selected.as_deref() == Some(content_path),
                    path_hint: None,
                    module: None,
                });
                if dir_expanded && let Some(entries) = self.children.get(content_path) {
                    self.push_children(entries, 3, &mut rows);
                }
            }
        }
        rows
    }

    fn push_children(&self, entries: &[VfsEntry], depth: u32, rows: &mut Vec<TreeRow>) {
        for entry in entries {
            if self.is_excluded(&entry.path) {
                continue;
            }
            let is_dir = entry.kind == FileKind::Directory;
            let expanded = is_dir && self.expanded.contains(&entry.path);
            rows.push(TreeRow {
                path: entry.path.clone(),
                label: entry.name.clone(),
                kind: entry.kind,
                depth,
                branch: if !is_dir {
                    TreeBranch::Leaf
                } else if expanded {
                    TreeBranch::Expanded
                } else {
                    TreeBranch::Collapsed
                },
                selected: self.selected.as_deref() == Some(entry.path.as_path()),
                path_hint: None,
                module: None,
                file_type: entry.file_type.clone(),
            });
            if expanded && let Some(children) = self.children.get(&entry.path) {
                self.push_children(children, depth + 1, rows);
            }
        }
    }

    fn is_excluded(&self, path: &Path) -> bool {
        if self
            .workspace_excluded
            .iter()
            .any(|excluded| path.starts_with(excluded))
        {
            return true;
        }
        self.model.modules.iter().any(|module| {
            module.content_roots.iter().any(|root| {
                root.excluded
                    .iter()
                    .any(|excluded| path.starts_with(excluded))
            })
        })
    }

    fn on_vfs_event(&mut self, event: VfsEvent, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let mut changed = false;
        match event {
            VfsEvent::Created { path, .. } => {
                if path.starts_with(&root)
                    && let Some(parent) = path.parent()
                {
                    changed |= self.reload_cached_dir(parent);
                }
            }
            VfsEvent::Deleted { path, .. } => {
                if path.starts_with(&root) {
                    let prefix = path.clone();
                    let before = self.children.len();
                    self.children.retain(|key, _| !key.starts_with(&prefix));
                    self.expanded.retain(|key| !key.starts_with(&prefix));
                    changed |= self.children.len() != before;
                    if let Some(parent) = path.parent() {
                        changed |= self.reload_cached_dir(parent);
                    }
                }
            }
            VfsEvent::Renamed { from, to } => {
                if from.starts_with(&root) || to.starts_with(&root) {
                    if from.starts_with(&root) {
                        let prefix = from.clone();
                        let before = self.children.len();
                        self.children.retain(|key, _| !key.starts_with(&prefix));
                        self.expanded.retain(|key| !key.starts_with(&prefix));
                        changed |= self.children.len() != before;
                    }
                    if let Some(parent) = from.parent()
                        && parent.starts_with(&root)
                    {
                        changed |= self.reload_cached_dir(parent);
                    }
                    if let Some(parent) = to.parent()
                        && parent.starts_with(&root)
                    {
                        changed |= self.reload_cached_dir(parent);
                    }
                }
            }
            VfsEvent::Refreshed { path } => {
                if path.starts_with(&root) {
                    changed |= self.reload_cached_dir(&path);
                }
            }
            VfsEvent::Changed { .. } => {}
        }
        if changed {
            cx.notify();
        }
    }

    /// 重新读取已缓存目录（用纯 `read_dir` 避免再次触发 Refreshed 事件）。
    fn reload_cached_dir(&mut self, dir: &Path) -> bool {
        if !self.children.contains_key(dir) {
            return false;
        }
        let Some(vfs) = self.vfs.clone() else {
            return false;
        };
        match vfs.read_dir(dir) {
            Ok(entries) => {
                self.children.insert(dir.to_path_buf(), entries);
            }
            Err(_) => {
                self.children.remove(dir);
            }
        }
        true
    }

    pub fn select(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(path) {
            self.selected = Some(path.to_path_buf());
            if let Some(project) = self.project(cx)
                && let Err(err) = crate::settings::schema::save_selected_path(&project, Some(path))
            {
                crate::host::log_warn(cx, format!("保存文件树选中项失败: {err}"));
            }
            cx.notify();
        }
    }

    #[allow(dead_code)] // 选中项查询入口（测试/后续会话 UI）。
    pub fn selected_path(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// 恢复工程会话里保存的选中项；只接受仍位于当前工程根下的路径。
    pub fn restore_session(&mut self, project: &Project, cx: &mut Context<Self>) {
        match crate::settings::schema::load_selected_path(project) {
            Ok(Some(path)) => {
                let inside_root = self
                    .root
                    .as_deref()
                    .is_none_or(|root| path.starts_with(root));
                if inside_root && self.selected.as_deref() != Some(path.as_path()) {
                    self.selected = Some(path);
                    cx.notify();
                }
            }
            Ok(None) => {}
            Err(err) => crate::host::log_warn(cx, format!("读取文件树选中项失败: {err}")),
        }
    }

    #[allow(dead_code)] // P2 展开态查询入口（测试/后续切片）
    pub fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.contains(path)
    }

    /// 展开/折叠目录；展开时按需从 VFS 读取直接子项（同步本地读）。
    pub fn toggle_dir(&mut self, path: &Path, vfs: &VfsService, cx: &mut Context<Self>) {
        if self.expanded.remove(path) {
            cx.notify();
            return;
        }
        if !self.children.contains_key(path) {
            match vfs.refresh_dir(path) {
                Ok(entries) => {
                    self.children.insert(path.to_path_buf(), entries);
                    self.load_error = None;
                }
                Err(err) => {
                    self.load_error = Some(err.to_string());
                    cx.notify();
                    return;
                }
            }
        }
        self.expanded.insert(path.to_path_buf());
        cx.notify();
    }

    /// 重新读取已缓存的目录（手动刷新入口；未缓存目录只更新 expanded 状态不变）。
    #[allow(dead_code)] // P2 手动刷新 API，面板暂未接刷新按钮
    pub fn refresh_dir(&mut self, path: &Path, vfs: &VfsService, cx: &mut Context<Self>) {
        match vfs.refresh_dir(path) {
            Ok(entries) => {
                self.children.insert(path.to_path_buf(), entries);
                self.load_error = None;
            }
            Err(err) => self.load_error = Some(err.to_string()),
        }
        cx.notify();
    }

    /// 测试/状态读取：某目录已缓存的子项数。
    #[doc(hidden)]
    pub fn cached_child_count(&self, path: &Path) -> usize {
        self.children.get(path).map_or(0, Vec::len)
    }
}

fn relative_label(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    if relative.as_os_str().is_empty() {
        return ".".to_string();
    }
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

impl crate::runtime::window_services::WindowService for FileTreeState {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if let Some(root) = root.as_deref() {
            self.open_folder(root, project, cx);
        }
    }
}
