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
            Sdk::new("CMake toolchain")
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
    assert_eq!(model.sdk.as_ref().unwrap().name, "CMake toolchain");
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
