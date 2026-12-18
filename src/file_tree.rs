//! 真实文件树状态（P2）：根目录扫描走 `TaskService` + 工程级 `Readiness`，子目录按需懒加载。
//!
//! 纯状态与 VFS 调用在 `FileTreeState`；`dock/tree.rs` 只把 `visible_rows()` 按 CLion `Tree`
//! 令牌摆到画面上。扫描完成回调运行在前台（`TaskService::spawn_with_completion`），释放
//! `ReadinessGuard` 并通知观察者重绘。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::project_model::{ProjectModel, ProjectModelSnapshot};
use keyide_platform::readiness::ReadinessKind;
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};
use keyide_platform::vfs::{FileKind, FileType, LocalFileSystem, VfsEntry, VfsService};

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
    root: Option<PathBuf>,
    children: HashMap<PathBuf, Vec<VfsEntry>>,
    expanded: HashSet<PathBuf>,
    expanded_modules: HashSet<String>,
    model: ProjectModelSnapshot,
    selected: Option<PathBuf>,
    load_error: Option<String>,
    _scan_task: Option<TaskHandle<FolderScan>>,
    _model_task: Option<Task<()>>,
}

impl FileTreeState {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            children: HashMap::new(),
            expanded: HashSet::new(),
            expanded_modules: HashSet::new(),
            model: ProjectModelSnapshot::default(),
            selected: None,
            load_error: None,
            _scan_task: None,
            _model_task: None,
        }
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
        self.children.clear();
        self.expanded.clear();
        self.expanded_modules.clear();
        self.model = project.model().snapshot();
        self.load_error = None;
        self._scan_task = None;
        self._model_task = None;
        self.root = Some(root.to_path_buf());
        self.expanded.insert(root.to_path_buf());
        self.selected = Some(root.to_path_buf());
        if let Some(model) = project.services().get::<ProjectModel>() {
            let mut events = model.event_stream();
            self._model_task = Some(cx.spawn(async move |weak, cx| {
                while events.next().await.is_some() {
                    if weak
                        .update(cx, |state, cx| {
                            if let Some(project) = crate::kernel::project(cx) {
                                let snapshot = project.model().snapshot();
                                state.set_project_model(snapshot, cx);
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }

        let guard = project.readiness().begin(ReadinessKind::Importing);
        let tasks = project.tasks();
        let weak = cx.weak_entity();
        let work_root = root.to_path_buf();
        let callback_root = root.to_path_buf();
        let handle = tasks.spawn_with_completion(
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
                let classified = result.map(|scan| {
                    let mut entries = scan.entries.clone();
                    if let Some(registry) =
                        crate::kernel::application(app).and_then(|application| {
                            application
                                .services()
                                .get::<keyide_platform::file_types::FileTypeRegistry>()
                        })
                    {
                        for entry in &mut entries {
                            if entry.kind == FileKind::File {
                                entry.file_type = registry.file_type(&entry.path);
                            }
                        }
                    }
                    entries
                });
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |state: &mut FileTreeState, cx| {
                    match classified {
                        Some(entries) => {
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
        if self.model == model {
            return;
        }
        self.expanded_modules = model
            .modules
            .iter()
            .map(|module| module.id.clone())
            .collect();
        self.model = model;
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
            file_type: FileType::Unknown,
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
                file_type: FileType::Unknown,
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
                    file_type: FileType::Unknown,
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

    pub fn select(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(path) {
            self.selected = Some(path.to_path_buf());
            if let Some(project) = crate::kernel::project(cx)
                && let Err(err) = crate::settings_schema::save_selected_path(project, Some(path))
            {
                crate::debug_log::warn(format!("保存文件树选中项失败: {err}"));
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
        match crate::settings_schema::load_selected_path(project) {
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
            Err(err) => crate::debug_log::warn(format!("读取文件树选中项失败: {err}")),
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
    #[cfg(test)]
    fn cached_child_count(&self, path: &Path) -> usize {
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-file-tree-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[gpui_kit::test]
    fn opening_a_folder_scans_in_background_and_releases_readiness(cx: &mut TestAppContext) {
        let root = temp_root("scan");
        std::fs::create_dir_all(root.join("src")).expect("建子目录");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写文件");
        std::fs::write(root.join("README.md"), "# demo\n").expect("写文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");

        let tree = cx.update(|cx| {
            let tree = cx.new(FileTreeState::new);
            tree.update(cx, |tree, cx| tree.open_folder(&root, &project, cx));
            (tree, project)
        });
        let (tree, project) = tree;
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Importing,
            "扫描期间工程应为 Importing"
        );
        cx.run_until_parked();
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Ready,
            "扫描完成回调必须释放 ReadinessGuard"
        );
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            assert_eq!(rows.len(), 3, "根行 + src + README.md：{rows:?}");
            assert_eq!(rows[0].label, root.file_name().unwrap().to_string_lossy());
            assert_eq!(rows[0].branch, TreeBranch::Expanded);
            assert_eq!(
                rows[0].path_hint.as_deref(),
                Some(root.to_string_lossy().as_ref())
            );
            assert_eq!(rows[1].label, "src");
            assert_eq!(rows[1].kind, FileKind::Directory);
            assert_eq!(rows[1].branch, TreeBranch::Collapsed);
            assert_eq!(rows[2].label, "README.md");
            assert_eq!(rows[2].file_type, FileType::Markdown);
            assert_eq!(rows[2].branch, TreeBranch::Leaf);
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn expanding_and_collapsing_directories_loads_children_lazily(cx: &mut TestAppContext) {
        let root = temp_root("expand");
        std::fs::create_dir_all(root.join("src")).expect("建子目录");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let tree = cx.update(|cx| {
            let tree = cx.new(FileTreeState::new);
            tree.update(cx, |tree, cx| tree.open_folder(&root, &project, cx));
            tree
        });
        cx.run_until_parked();
        cx.update(|cx| {
            tree.update(cx, |tree, cx| {
                assert_eq!(tree.cached_child_count(&root.join("src")), 0);
                tree.toggle_dir(&root.join("src"), &vfs, cx);
                assert_eq!(tree.cached_child_count(&root.join("src")), 1);
                let rows = tree.visible_rows();
                assert!(
                    rows.iter()
                        .any(|row| row.label == "main.rs" && row.depth == 2)
                );
                tree.select(&root.join("src/main.rs"), cx);
                let rows = tree.visible_rows();
                assert!(
                    rows.iter()
                        .any(|row| row.label == "main.rs" && row.selected)
                );
                tree.toggle_dir(&root.join("src"), &vfs, cx);
                assert!(!tree.visible_rows().iter().any(|row| row.label == "main.rs"));
            });
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn project_model_groups_the_tree_by_module_and_content_root(cx: &mut TestAppContext) {
        use keyide_platform::project_model::{
            ContentRoot, Module, ModuleKind, ProjectModelSnapshot, SourceRoot,
        };

        let root = temp_root("model");
        std::fs::create_dir_all(root.join("src/app")).expect("建 src/app");
        std::fs::create_dir_all(root.join("src/lib")).expect("建 src/lib");
        std::fs::write(root.join("src/app/main.cpp"), "int main() {}\n").expect("写 main.cpp");
        std::fs::write(
            root.join("src/lib/math.cpp"),
            "int add(int a, int b) { return a + b; }\n",
        )
        .expect("写 math.cpp");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let tree = cx.update(|cx| {
            let tree = cx.new(FileTreeState::new);
            tree.update(cx, |tree, cx| tree.open_folder(&root, &project, cx));
            tree
        });
        cx.run_until_parked();

        let model = ProjectModelSnapshot {
            modules: vec![
                Module::new(
                    "demo_app",
                    "demo_app",
                    ModuleKind::Executable,
                    vec![ContentRoot::new(
                        root.join("src/app"),
                        vec![SourceRoot::main(root.join("src/app"))],
                    )],
                ),
                Module::new(
                    "math",
                    "math",
                    ModuleKind::Library,
                    vec![ContentRoot::new(
                        root.join("src/lib"),
                        vec![SourceRoot::main(root.join("src/lib"))],
                    )],
                ),
            ],
            ..Default::default()
        };
        cx.update(|cx| {
            tree.update(cx, |tree, cx| tree.set_project_model(model.clone(), cx));
            let rows = tree.read(cx).visible_rows();
            let labels: Vec<_> = rows.iter().map(|row| row.label.as_str()).collect();
            assert_eq!(
                &labels[..4],
                &[
                    root.file_name().unwrap().to_string_lossy().as_ref(),
                    "demo_app",
                    "src/app",
                    "math"
                ]
            );
            assert_eq!(rows[1].module.as_deref(), Some("demo_app"));
            assert_eq!(rows[2].depth, 2);
            assert_eq!(rows[2].branch, TreeBranch::Collapsed);

            let app_dir = root.join("src/app");
            tree.update(cx, |tree, cx| tree.toggle_dir(&app_dir, &vfs, cx));
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.label == "main.cpp" && row.depth == 3),
                "展开内容根后应显示文件: {rows:?}"
            );
            tree.update(cx, |tree, cx| tree.toggle_module("demo_app", cx));
            let rows = tree.read(cx).visible_rows();
            assert!(!rows.iter().any(|row| row.label == "src/app"));
            assert!(rows.iter().any(|row| row.label == "math"));
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn refresh_dir_reloads_children_and_state_accessors_reflect_the_root(cx: &mut TestAppContext) {
        let root = temp_root("refresh");
        std::fs::create_dir_all(root.join("src")).expect("建子目录");
        std::fs::write(root.join("src").join("old.txt"), "old").expect("写旧文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let tree = cx.update(|cx| {
            let tree = cx.new(FileTreeState::new);
            tree.update(cx, |tree, cx| tree.open_folder(&root, &project, cx));
            tree
        });
        cx.run_until_parked();
        cx.update(|cx| {
            tree.update(cx, |tree, cx| {
                assert_eq!(tree.root(), Some(root.as_path()));
                assert!(tree.load_error().is_none());
                let src = root.join("src");
                assert!(!tree.is_expanded(&src));
                tree.toggle_dir(&src, &vfs, cx);
                assert!(tree.is_expanded(&src));
                assert!(tree.visible_rows().iter().any(|row| row.label == "old.txt"));
                std::fs::write(src.join("new.txt"), "new").expect("写新文件");
                tree.refresh_dir(&src, &vfs, cx);
                assert!(
                    tree.visible_rows().iter().any(|row| row.label == "new.txt"),
                    "刷新目录后应看到新文件"
                );
            });
        });
        std::fs::remove_dir_all(&root).ok();
    }
}
