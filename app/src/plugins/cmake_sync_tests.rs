//! CMake 插件与平台外部系统同步服务的根包集成测试（需要 gpui-kit 测试运行时）。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use keyide_platform::Application;
use keyide_platform::external_system::{
    ExternalProjectSystem, ImportError, ImportOptions, SyncStatus,
};
use keyide_plugin_cmake::CMakeSystem;

fn temp_project(tag: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-cmake-sync-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    std::fs::create_dir_all(root.join("include")).expect("建 include");
    std::fs::create_dir_all(root.join("src/lib")).expect("建 src/lib");
    std::fs::create_dir_all(root.join("src/app")).expect("建 src/app");
    (base, root)
}

fn write_demo_cmake(root: &std::path::Path) {
    std::fs::write(
        root.join("CMakeLists.txt"),
        r#"cmake_minimum_required(VERSION 3.16)
project( demo )
set(LIB_DIR src/lib)
add_library(math STATIC ${LIB_DIR}/math.cpp ${LIB_DIR}/math.hpp)
target_include_directories(math PUBLIC include)
add_executable(demo_app "src/app/main.cpp")
target_sources(demo_app PRIVATE src/app/extra.cpp)
target_link_libraries(demo_app PRIVATE math)
add_subdirectory(src/app)
"#,
    )
    .expect("写 CMakeLists");
    std::fs::write(root.join("src/app/CMakeLists.txt"), "# app\n").expect("写子目录 CMakeLists");
}

#[gpui_kit::test]
fn cmake_sync_service_retries_configure_failure_and_applies_directories(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (base, root) = temp_project("sync-service");
    write_demo_cmake(&root);
    let app = Application::new(base.join("config"));
    let project = app.open_folder(&root).expect("打开工程");
    let service = project.external_sync();
    let attempts = Arc::new(AtomicUsize::new(0));
    let runner_attempts = attempts.clone();
    let system: Arc<dyn ExternalProjectSystem> = Arc::new(CMakeSystem::with_runner(Arc::new(
        move |request, cancel, _tool| {
            if cancel.is_cancelled() {
                return Err(ImportError::Cancelled);
            }
            let attempt = runner_attempts.fetch_add(1, Ordering::SeqCst);
            if attempt == 0 {
                return Err(ImportError::Failed("configure exploded".into()));
            }
            let build_dir = request.build_dir();
            std::fs::create_dir_all(&build_dir)
                .map_err(|err| ImportError::Failed(err.to_string()))?;
            std::fs::write(
                build_dir.join("compile_commands.json"),
                "[{\"directory\":\".\",\"command\":\"c++ -c src/app/main.cpp\",\"file\":\"src/app/main.cpp\"}]\n",
            )
            .map_err(|err| ImportError::Failed(err.to_string()))?;
            std::fs::write(
                build_dir.join("CMakeCache.txt"),
                "CMAKE_CXX_COMPILER:FILEPATH=D:/toolchain/bin/clang++.exe\n",
            )
            .map_err(|err| ImportError::Failed(err.to_string()))?;
            Ok(())
        },
    )));

    cx.update(|cx| {
        assert!(
            service
                .start_with(
                    &keyide_ui::api::runtime::runtime(cx),
                    system.clone(),
                    ImportOptions::default(),
                )
                .is_err()
        );
    });
    cx.run_until_parked();
    assert_eq!(attempts.load(Ordering::SeqCst), 0);

    project.set_trusted(true).unwrap();
    cx.update(|cx| {
        service
            .start_with(
                &keyide_ui::api::runtime::runtime(cx),
                system.clone(),
                ImportOptions::default(),
            )
            .expect("启动 CMake 同步");
    });
    cx.run_until_parked();
    let failed = service.state();
    assert_eq!(failed.status, SyncStatus::Failed);
    assert_eq!(failed.attempt, 1);
    assert_eq!(failed.diagnostics[0].code, "cmake.failed");
    assert_eq!(failed.diagnostics[0].message, "configure exploded");
    assert!(
        failed
            .error
            .as_deref()
            .is_some_and(|message| message.contains("configure exploded"))
    );
    assert_eq!(failed.progress.stage.as_deref(), Some("同步失败"));
    assert!(project.readiness().is_ready());
    assert!(service.can_retry());

    cx.update(|cx| {
        service
            .retry(&keyide_ui::api::runtime::runtime(cx))
            .expect("重试 CMake 同步");
    });
    cx.run_until_parked();
    let done = service.state();
    assert_eq!(done.status, SyncStatus::Succeeded);
    assert_eq!(done.attempt, 2);
    assert_eq!(done.progress.stage.as_deref(), Some("同步完成"));
    assert_eq!(done.generated_dirs, vec![root.join("build")]);
    assert_eq!(done.excluded_dirs, vec![root.join("build")]);
    assert_eq!(
        done.artifacts
            .get(crate::product_conventions::COMPILE_COMMANDS_ARTIFACT_ID),
        Some(&root.join("build/compile_commands.json"))
    );
    let workspace = project.model().workspace();
    assert_eq!(workspace.origin.as_deref(), Some("CMake"));
    assert_eq!(workspace.snapshot.modules.len(), 2);
    assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
    assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
    assert_eq!(
        workspace.artifact(crate::product_conventions::COMPILE_COMMANDS_ARTIFACT_ID),
        Some(root.join("build/compile_commands.json").as_path())
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    std::fs::remove_dir_all(base).ok();
}
