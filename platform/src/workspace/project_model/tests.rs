use std::path::PathBuf;

use super::*;
use crate::Application;

fn sample_model(root: &std::path::Path) -> ProjectModelSnapshot {
    let app_src = root.join("src/app");
    let lib_src = root.join("src/lib");
    let shared = root.join("src/shared");
    ProjectModelSnapshot {
        modules: vec![
            Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                vec![
                    ContentRoot::new(
                        root.join("src"),
                        vec![SourceRoot::main(&app_src), SourceRoot::test(&shared)],
                    )
                    .with_excluded(vec![root.join("src/generated")]),
                ],
            )
            .with_dependencies(vec![OrderEntry::module("lib")]),
            Module::new(
                "lib",
                "demo_lib",
                ModuleKind::Library,
                vec![ContentRoot::new(&lib_src, vec![SourceRoot::main(&lib_src)])],
            ),
        ],
        libraries: vec![Library::new(
            "fmt",
            "fmt",
            vec![root.join("third_party/fmt/include")],
        )],
        sdk: Some(
            Sdk::new("Sample toolchain")
                .with_version("17")
                .with_path(root.join("toolchain")),
        ),
    }
}

#[test]
fn file_index_maps_paths_to_module_source_root_and_exclusion() {
    let root = PathBuf::from("D:/demo");
    let model = sample_model(&root);
    let index = model.file_index();

    let app_file = root.join("src/app/main.cpp");
    let location = index.locate(&app_file).expect("app 文件应命中模型");
    assert_eq!(location.module_id, "app");
    assert_eq!(location.module_name, "demo_app");
    assert_eq!(location.content_root, root.join("src"));
    assert_eq!(
        location.source_root,
        Some(SourceRoot::main(root.join("src/app")))
    );
    assert!(!location.excluded);

    let shared_file = root.join("src/shared/util.hpp");
    let location = index.locate(&shared_file).expect("shared 源码根");
    assert_eq!(
        location.source_root,
        Some(SourceRoot::test(root.join("src/shared")))
    );

    let excluded = root.join("src/generated/auto.cpp");
    let location = index.locate(&excluded).expect("排除目录仍在内容根内");
    assert!(location.excluded);
    assert!(index.is_excluded(&excluded));
    assert!(index.is_excluded(&root.join("src/generated")));

    // 内容根嵌套时取最长前缀：src/lib 属于 lib 模块。
    let lib_file = root.join("src/lib/geometry.cpp");
    let location = index.locate(&lib_file).expect("lib 文件");
    assert_eq!(location.module_id, "lib");
    assert_eq!(location.content_root, root.join("src/lib"));
    assert_eq!(
        location.source_root,
        Some(SourceRoot::main(root.join("src/lib")))
    );

    assert!(index.locate(&root.join("README.md")).is_none());
    assert!(index.locate(&PathBuf::from("D:/other/file.cpp")).is_none());
}

#[test]
fn snapshot_exposes_modules_libraries_and_sdk() {
    let model = sample_model(&PathBuf::from("D:/demo"));
    assert!(!model.is_empty());
    assert_eq!(model.modules.len(), 2);
    let app = model.module("app").expect("app 模块");
    assert_eq!(app.kind, ModuleKind::Executable);
    assert_eq!(app.dependencies, vec![OrderEntry::module("lib")]);
    assert_eq!(model.libraries[0].name, "fmt");
    assert_eq!(model.sdk.as_ref().unwrap().name, "Sample toolchain");
    assert!(ProjectModelSnapshot::default().is_empty());
    assert_eq!(
        OrderEntry::library("fmt").with_scope(DependencyScope::Test),
        OrderEntry::Library {
            id: "fmt".into(),
            scope: DependencyScope::Test
        }
    );
}

#[test]
fn project_model_service_replaces_clears_and_publishes_changes() {
    let root = std::env::temp_dir().join(format!("keyide-model-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).ok();
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开临时文件夹");
    let model = project
        .services()
        .get::<ProjectModel>()
        .expect("ProjectModel 应注册为 Project 级服务");
    assert_eq!(model.revision(), 0);

    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = changes.clone();
    let _subscription = project
        .message_bus()
        .subscribe(&PROJECT_MODEL_CHANGED, move |change| {
            log.borrow_mut().push(change.clone());
        });

    let snapshot = sample_model(&root);
    assert_eq!(model.replace(snapshot.clone()), 1);
    assert_eq!(model.snapshot(), snapshot);
    assert_eq!(model.snapshot().modules.len(), 2);
    let location = model
        .locate(&root.join("src/lib/geometry.cpp"))
        .expect("通过服务反查");
    assert_eq!(location.module_id, "lib");

    assert_eq!(model.clear(), 2);
    assert!(model.snapshot().is_empty());
    assert_eq!(
        *changes.borrow(),
        vec![
            ProjectModelChange {
                revision: 1,
                modules: 2,
                cleared: false,
            },
            ProjectModelChange {
                revision: 2,
                modules: 0,
                cleared: true,
            },
        ]
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn workspace_model_round_trips_and_supports_structured_edits() {
    let root = PathBuf::from("D:/demo");
    let mut workspace = WorkspaceModel::new(sample_model(&root))
        .with_origin("custom-build")
        .with_artifact("build-db", root.join("build/build-db.json"))
        .with_warnings(vec!["warning".into()])
        .with_generated_dirs(vec![root.join("build/generated")])
        .with_excluded_dirs(vec![root.join("build")])
        .with_selected_target(Some("app"));
    workspace
        .register_toolchain(Toolchain::from_sdk(
            "custom-build",
            workspace.snapshot.sdk.as_ref().unwrap(),
        ))
        .expect("注册工具链");
    workspace
        .set_active_toolchain(Some("custom-build"))
        .expect("选择活动工具链");
    workspace
        .add_source_root(
            "app",
            &root.join("src"),
            SourceRoot::generated(root.join("build/generated")),
        )
        .expect("添加生成源码根");
    workspace
        .add_library(Library::new(
            "zlib",
            "zlib",
            vec![root.join("third_party/zlib")],
        ))
        .expect("添加库");
    assert!(matches!(
        workspace.add_source_root(
            "app",
            &root.join("src"),
            SourceRoot::generated(root.join("build/generated"))
        ),
        Err(ProjectModelError::Invalid(message)) if message.contains("源码根重复")
    ));
    assert!(matches!(
        workspace.add_module(Module::new("lib", "重复", ModuleKind::Library, Vec::new())),
        Err(ProjectModelError::DuplicateModule(_))
    ));

    let json = serde_json::to_string(&workspace).expect("序列化 WorkspaceModel");
    let parsed: WorkspaceModel = serde_json::from_str(&json).expect("反序列化 WorkspaceModel");
    assert_eq!(parsed, workspace);
    assert_eq!(
        parsed
            .toolchains
            .active_toolchain()
            .map(|toolchain| toolchain.id.as_str()),
        Some("custom-build")
    );
    assert_eq!(parsed.snapshot.libraries.len(), 2);
    assert_eq!(parsed.selected_target.as_deref(), Some("app"));
    assert!(
        parsed.snapshot.module("app").unwrap().content_roots[0]
            .source_roots
            .iter()
            .any(|source| source.kind == SourceRootKind::Generated)
    );

    assert!(workspace.remove_library("zlib"));
    assert!(workspace.remove_library("fmt"));
    assert!(matches!(
        workspace.remove_source_root("app", &root.join("missing"), &root.join("build/generated")),
        Err(ProjectModelError::ContentRootNotFound { .. })
    ));
}

#[test]
fn targets_and_selected_target_persist_without_model_change_events() {
    let root = std::env::temp_dir().join(format!(
        "keyide-workspace-targets-{}-select",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("创建工程目录");
    let config = root.join("config");
    let app = Application::new(&config);
    let project = app.open_folder(&root).expect("打开工程");
    let model = project.model();
    let mut events = model.event_stream();
    model
        .add_module(
            Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                vec![ContentRoot::new(root.join("src"), Vec::new())],
            )
            .with_dependencies(vec![OrderEntry::module("lib")]),
        )
        .expect("添加 app");
    model
        .add_module(Module::new(
            "lib",
            "demo_lib",
            ModuleKind::Library,
            vec![ContentRoot::new(root.join("lib"), Vec::new())],
        ))
        .expect("添加 lib");
    futures::executor::block_on(events.next()).expect("第一个模块事件");
    futures::executor::block_on(events.next()).expect("第二个模块事件");
    let revision = model.revision();
    let targets = model.targets();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].id, "app");
    assert_eq!(targets[0].kind, ModuleKind::Executable);
    assert_eq!(targets[0].dependencies, vec!["lib".to_string()]);
    assert_eq!(targets[1].id, "lib");
    assert_eq!(model.set_selected_target(Some("app".into())), Ok(()));
    assert_eq!(model.selected_target().as_deref(), Some("app"));
    assert_eq!(model.revision(), revision, "选择目标不递增模型 revision");
    assert!(futures::executor::block_on(async {
        use futures::FutureExt as _;
        events.next().now_or_never().is_none()
    }));
    assert_eq!(
        model.set_selected_target(Some("missing".into())),
        Err(ProjectModelError::ModuleNotFound("missing".into()))
    );

    let reopened = Application::new(&config)
        .open_folder(&root)
        .expect("重开工程");
    assert_eq!(reopened.model().selected_target().as_deref(), Some("app"));
    reopened.model().remove_module("app").expect("移除 app");
    assert_eq!(
        reopened.model().selected_target(),
        None,
        "移除选中目标对应模块后自动清空"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_model_persists_edits_and_emits_events_across_reopen() {
    let root = std::env::temp_dir().join(format!(
        "keyide-workspace-model-{}-persist",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("创建工程目录");
    let config = root.join("config");
    let app = Application::new(&config);
    let project = app.open_folder(&root).expect("打开工程");
    let model = project.model();
    let mut events = model.event_stream();

    let module = Module::new(
        "app",
        "demo_app",
        ModuleKind::Executable,
        vec![ContentRoot::new(
            root.join("src"),
            vec![SourceRoot::main(root.join("src"))],
        )],
    );
    let revision = model.add_module(module).expect("添加模块");
    assert_eq!(revision, 1);
    let change = futures::executor::block_on(events.next()).expect("模型事件");
    assert_eq!(change.modules, 1);
    assert!(!change.cleared);
    model
        .add_source_root(
            "app",
            &root.join("src"),
            SourceRoot::generated(root.join("build/generated")),
        )
        .expect("添加源码根");
    model
        .set_excluded("app", &root.join("src"), vec![root.join("src/generated")])
        .expect("设置排除目录");
    model
        .add_library(Library::new(
            "fmt",
            "fmt",
            vec![root.join("third_party/fmt")],
        ))
        .expect("添加库");
    model
        .set_sdk(Some(
            Sdk::new("GCC")
                .with_version("15")
                .with_path(root.join("gcc")),
        ))
        .expect("设置 SDK");
    model
        .register_toolchain(Toolchain::new("gcc", "GCC").with_version("15"))
        .expect("注册工具链");
    model
        .set_active_toolchain(Some("gcc"))
        .expect("选择活动工具链");
    let mut workspace = WorkspaceModel::new(model.snapshot())
        .with_origin("custom-build")
        .with_artifact("build-db", root.join("build/build-db.json"))
        .with_warnings(vec!["restored warning".into()]);
    workspace.toolchains = model.workspace().toolchains;
    model.replace_workspace(workspace);

    let reopened = Application::new(&config)
        .open_folder(&root)
        .expect("重开工程");
    let restored = reopened.model().workspace();
    assert_eq!(restored.origin.as_deref(), Some("custom-build"));
    assert_eq!(restored.snapshot.modules.len(), 1);
    assert_eq!(
        restored.snapshot.modules[0].content_roots[0].excluded,
        vec![root.join("src/generated")]
    );
    assert_eq!(restored.snapshot.libraries.len(), 1);
    assert_eq!(restored.snapshot.sdk.as_ref().unwrap().name, "GCC");
    assert_eq!(
        restored
            .toolchains
            .active_toolchain()
            .map(|toolchain| toolchain.id.as_str()),
        Some("gcc")
    );
    assert_eq!(
        restored.artifact("build-db"),
        Some(root.join("build/build-db.json").as_path())
    );
    assert_eq!(restored.warnings, vec!["restored warning".to_string()]);
    assert_eq!(
        reopened
            .model()
            .locate(&root.join("src/main.cpp"))
            .unwrap()
            .module_id,
        "app"
    );

    reopened.model().clear();
    let reopened_again = Application::new(&config)
        .open_folder(&root)
        .expect("再次重开");
    assert!(reopened_again.model().snapshot().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
