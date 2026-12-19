//! 产品侧索引运行时：工程打开时启动后台索引，监听索引失效事件并防抖触发增量/全量同步。
//!
//! 平台 `IndexService` 只负责索引状态、后台任务与缓存；本运行时是它的真实产品消费者：
//! VFS / ProjectModel / Settings 的变更会以 `IndexEvent::Invalidated` 到达，这里合并成
//! 一次 `flush`，避免每次文件事件都立刻重建或阻塞 UI。

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::index::{IndexEvent, IndexService};
use keyide_platform::runtime::Runtime;

/// 失效事件合并窗口：窗口内多次 VFS 事件只触发一次同步。
pub const INDEX_SYNC_DEBOUNCE: Duration = Duration::from_millis(120);

pub struct IndexRuntime {
    root: Option<PathBuf>,
    service: Option<IndexService>,
    runtime: Option<Runtime>,
    events_task: Option<Task<()>>,
    debounce_task: Option<Task<()>>,
}

impl IndexRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            service: None,
            runtime: None,
            events_task: None,
            debounce_task: None,
        }
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn service(&self) -> Option<&IndexService> {
        self.service.as_ref()
    }

    /// 工程打开/切换：取消旧工程任务与防抖窗口，订阅新工程索引事件并启动索引。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.debounce_task = None;
        self.events_task = None;
        if let Some(old) = self.service.take() {
            old.cancel();
        }
        self.root = root;
        let service = project.index().clone();
        self.service = Some(service.clone());
        if self.root.is_none() {
            self.runtime = None;
            cx.notify();
            return;
        }
        let runtime = project
            .application()
            .runtime()
            .unwrap_or_else(|| keyide_ui::runtime::runtime(cx));
        self.runtime = Some(runtime.clone());
        service.start(&runtime);
        let mut events = service.event_stream();
        self.events_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |runtime, cx| runtime.on_index_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn on_index_event(&mut self, event: IndexEvent, cx: &mut Context<Self>) {
        if matches!(event, IndexEvent::Invalidated { .. }) {
            self.schedule_flush(cx);
            cx.notify();
        }
    }

    fn schedule_flush(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let Some(runtime) = self.runtime.clone() else {
            return;
        };
        self.debounce_task = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(INDEX_SYNC_DEBOUNCE).await;
            let _ = weak.update(cx, |_runtime, _cx| {
                service.flush(&runtime);
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};
    use std::time::Duration;

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "keyide-index-runtime-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("建测试目录");
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(root: &std::path::Path, relative: &str, text: &str) -> PathBuf {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("建父目录");
        }
        std::fs::write(&path, text).expect("写文件");
        path
    }

    #[gpui_kit::test]
    fn opening_a_folder_starts_index_and_debounced_sync_tracks_vfs_changes(
        cx: &mut TestAppContext,
    ) {
        let dir = TestDir::new("folder");
        let root = dir.path.join("project");
        std::fs::create_dir_all(&root).expect("建工程根");
        let main = write_file(&root, "src/main.rs", "fn main() {}\n");
        write_file(&root, "notes.txt", "hello index\n");
        let config = dir.path.join("config");

        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| {
            let project = crate::kernel::project(cx).expect("工程").clone();
            let index = crate::workspace_session::index(cx).expect("索引运行时");
            assert!(index.read(cx).service().is_some(), "运行时持有工程索引服务");
            assert!(index.read(cx).root().is_some());
            project
        });
        assert!(
            project.index().status().is_busy(),
            "工程打开后索引在后台启动"
        );
        cx.run_until_parked();
        let index = project.index();
        assert_eq!(index.status(), keyide_platform::index::IndexStatus::Ready);
        assert!(index.cache().cache_path().is_file(), "全量构建写出磁盘缓存");
        assert_eq!(index.file_count(), 2);
        assert!(
            index
                .search_symbols("main", 5)
                .iter()
                .any(|symbol| symbol.path == main)
        );

        // VFS 修改文件 → Invalidated 事件 → 防抖后后台增量同步。
        project
            .vfs()
            .write_text(&main, "fn renamed_main() {}\n")
            .expect("改写主文件");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(
            index
                .search_symbols("renamed_main", 5)
                .iter()
                .any(|symbol| symbol.path == main)
        );

        // 新建文件同样进入索引。
        let extra = root.join("src/extra.rs");
        project
            .vfs()
            .create_file(&extra, "fn extra_symbol() {}\n")
            .expect("创建新文件");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(index.file(&extra).is_some());
        assert!(
            index
                .search_symbols("extra_symbol", 5)
                .iter()
                .any(|symbol| symbol.path == extra)
        );

        // 外部修改后显式刷新目录：全量失效重新扫描后能看到新符号。
        write_file(&root, "notes.txt", "external worlds\n");
        project.vfs().refresh_dir(&root).expect("刷新目录");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert_eq!(index.status(), keyide_platform::index::IndexStatus::Ready);
    }

    #[gpui_kit::test]
    fn switching_projects_cancels_old_index_and_indexes_the_new_root(cx: &mut TestAppContext) {
        let dir = TestDir::new("switch");
        let root_a = dir.path.join("a");
        let root_b = dir.path.join("b");
        std::fs::create_dir_all(&root_a).expect("建 A");
        std::fs::create_dir_all(&root_b).expect("建 B");
        write_file(&root_a, "a.rs", "fn alpha_symbol() {}\n");
        write_file(&root_b, "b.rs", "fn beta_symbol() {}\n");
        let config = dir.path.join("config");
        let app = keyide_platform::Application::new(&config);
        crate::language_pack::install_registries(&app);
        let project_a = app.open_folder(&root_a).expect("打开 A");
        let project_b = app.open_folder(&root_b).expect("打开 B");
        let runtime = cx.update(|cx| cx.new(IndexRuntime::new));

        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(
                    project_a.root().map(std::path::Path::to_path_buf),
                    &project_a,
                    cx,
                );
            });
        });
        cx.run_until_parked();
        assert_eq!(
            project_a.index().origin(),
            Some(keyide_platform::index::IndexOrigin::Disk)
        );
        assert!(
            project_a
                .index()
                .search_symbols("alpha_symbol", 5)
                .iter()
                .any(|symbol| symbol.path.ends_with("a.rs"))
        );

        // 切换工程：旧服务取消，运行时换成新工程索引并重新后台构建。
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(
                    project_b.root().map(std::path::Path::to_path_buf),
                    &project_b,
                    cx,
                );
            });
        });
        assert!(project_b.index().status().is_busy());
        cx.run_until_parked();
        assert_eq!(
            project_b.index().origin(),
            Some(keyide_platform::index::IndexOrigin::Disk)
        );
        let active = cx.update(|cx| runtime.read(cx).service().cloned().expect("当前索引服务"));
        assert_eq!(active.root(), project_b.root());
        assert!(
            active
                .search_symbols("beta_symbol", 5)
                .iter()
                .any(|symbol| symbol.path.ends_with("b.rs"))
        );
        assert!(active.search_symbols("alpha_symbol", 5).is_empty());
    }

    #[gpui_kit::test]
    fn model_edits_drive_tree_index_and_language_consistently(cx: &mut TestAppContext) {
        use keyide_platform::project_model::{
            ContentRoot, Module, ModuleKind, ProjectModelSnapshot, SourceRoot, WorkspaceModel,
        };

        let dir = TestDir::new("model-consistency");
        let root = dir.path.join("project");
        write_file(&root, "src/main.cpp", "int main() { return 0; }\n");
        let generated = write_file(&root, "src/generated/auto.cpp", "int auto_gen;\n");
        let main_file = root.join("src/main.cpp");
        let config = dir.path.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        assert!(
            project.index().file(&generated).is_some(),
            "模型排除前生成文件在索引内"
        );

        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                vec![
                    ContentRoot::new(root.join("src"), vec![SourceRoot::main(root.join("src"))])
                        .with_excluded([root.join("src/generated")]),
                ],
            )],
            ..Default::default()
        })
        .with_artifact(
            crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID,
            root.join("build/compile_commands.json"),
        );
        project.model().replace_workspace(workspace);
        cx.run_until_parked();

        let tree = cx.update(|cx| crate::workspace_session::tree(cx).expect("树状态"));
        cx.update(|cx| {
            tree.update(cx, |tree, cx| {
                tree.toggle_dir(&root.join("src"), project.vfs(), cx);
            });
        });
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
            assert!(rows.iter().any(|row| row.module.as_deref() == Some("app")));
            assert!(labels.contains(&"main.cpp"), "{labels:?}");
            assert!(
                !labels.contains(&"generated") && !labels.contains(&"auto.cpp"),
                "模型排除目录不应出现在树中: {labels:?}"
            );
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(
                language.read(cx).compile_commands_dir(),
                Some(root.join("build").as_path()),
                "模型事件应驱动语言运行时编译数据库目录"
            );
        });

        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(
            project.index().file(&generated).is_none(),
            "模型排除目录应使索引重建后移除生成文件"
        );
        assert!(project.index().file(&main_file).is_some());
    }
}
