//! 文件树运行时薄出口（F-8.2 起实现位于 `keyide_ui::api::runtime::file_tree`）。

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::file_tree::*;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;
    use keyide_platform::file_types::FileType;
    use keyide_platform::readiness::ReadinessKind;
    use keyide_platform::vfs::FileKind;
    use std::path::PathBuf;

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
        crate::language_pack::install_registries(&app);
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
            assert_eq!(rows[2].file_type, FileType::new("markdown"));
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
    fn vfs_events_refresh_cached_dirs_and_workspace_exclusions_hide_entries(
        cx: &mut TestAppContext,
    ) {
        use keyide_platform::project_model::{
            ContentRoot, Module, ModuleKind, ProjectModelSnapshot, SourceRoot, WorkspaceModel,
        };

        let root = temp_root("vfs-events");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::create_dir_all(root.join("ignored")).expect("建 ignored");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
        std::fs::write(root.join("ignored/hidden.rs"), "fn hidden() {}\n").expect("写 hidden.rs");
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
                tree.toggle_dir(&root.join("src"), &vfs, cx);
                assert!(tree.visible_rows().iter().any(|row| row.label == "main.rs"));
            });
        });

        // VFS 创建/删除文件经事件流自动刷新已缓存目录。
        project
            .vfs()
            .create_file(&root.join("src/new.rs"), "fn new_file() {}\n")
            .expect("创建 new.rs");
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .any(|row| row.label == "new.rs"),
                "VFS 创建事件应刷新已展开目录"
            );
        });
        project
            .vfs()
            .delete(&root.join("src/new.rs"))
            .expect("删除 new.rs");
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                !tree
                    .read(cx)
                    .visible_rows()
                    .iter()
                    .any(|row| row.label == "new.rs"),
                "VFS 删除事件应移除树行"
            );
        });

        // 模型事件带来的排除目录（WorkspaceModel.excluded_dirs）隐藏对应树项。
        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                vec![ContentRoot::new(
                    root.clone(),
                    vec![SourceRoot::main(root.clone())],
                )],
            )],
            ..Default::default()
        })
        .with_excluded_dirs(vec![root.join("ignored")]);
        cx.update(|cx| {
            tree.update(cx, |tree, cx| tree.set_workspace_model(&workspace, cx));
        });
        cx.read(|cx| {
            let rows = tree.read(cx).visible_rows();
            let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
            assert!(labels.contains(&"demo_app"), "{labels:?}");
            assert!(labels.contains(&"src"), "{labels:?}");
            assert!(
                !labels.contains(&"ignored") && !labels.contains(&"hidden.rs"),
                "工作区排除目录不应出现在树中: {labels:?}"
            );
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
