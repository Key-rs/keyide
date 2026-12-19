use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::parser::parse_cmake_project;
use super::*;
use keyide_platform::external_system::{BuildAction, BuildRequest, ImportOptions};
use keyide_platform::project_model::ModuleKind;

fn temp_root(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-cmake-plugin-{}-{tag}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(root.join("include")).expect("建 include");
    std::fs::create_dir_all(root.join("src/lib")).expect("建 src/lib");
    std::fs::create_dir_all(root.join("src/app")).expect("建 src/app");
    root
}

fn write_demo_cmake(root: &std::path::Path) {
    std::fs::write(
        root.join("CMakeLists.txt"),
        r#"cmake_minimum_required(VERSION 3.16)
project( demo )
set(LIB_DIR src/lib)
# 目标：一个库 + 一个可执行文件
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

#[test]
fn parser_reads_targets_sources_includes_and_dependencies() {
    let root = temp_root("parse");
    write_demo_cmake(&root);
    let parsed = parse_cmake_project(&root).expect("解析 CMake 工程");
    assert_eq!(parsed.project_name.as_deref(), Some("demo"));
    assert_eq!(parsed.modules.len(), 2);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);

    let math = parsed
        .modules
        .iter()
        .find(|module| module.name == "math")
        .expect("math 目标");
    assert_eq!(math.kind, ModuleKind::Library);
    let math_roots: Vec<_> = math
        .content_roots
        .iter()
        .map(|content| content.path.clone())
        .collect();
    assert!(math_roots.contains(&root.join("src/lib")), "{math_roots:?}");
    assert!(math_roots.contains(&root.join("include")), "{math_roots:?}");
    assert!(
        math.content_roots
            .iter()
            .all(|content| content.source_roots[0].kind
                == keyide_platform::project_model::SourceRootKind::Main)
    );

    let app = parsed
        .modules
        .iter()
        .find(|module| module.name == "demo_app")
        .expect("demo_app 目标");
    assert_eq!(app.kind, ModuleKind::Executable);
    assert_eq!(
        app.content_roots
            .iter()
            .map(|content| content.path.clone())
            .collect::<Vec<_>>(),
        vec![root.join("src/app")]
    );
    assert_eq!(
        app.dependencies,
        vec![keyide_platform::project_model::OrderEntry::module("math")]
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn configure_args_export_compile_commands_and_append_extra_args() {
    let request = ImportRequest::new(
        PathBuf::from("D:/demo"),
        ImportOptions {
            build_dir: Some(PathBuf::from("out/debug")),
            extra_args: vec!["-G".into(), "Ninja".into()],
            env: Vec::new(),
        },
    );
    let build_dir = request.build_dir();
    assert_eq!(build_dir, PathBuf::from("D:/demo").join("out/debug"));
    assert_eq!(
        configure_args(&request, &build_dir),
        vec![
            "-S".to_string(),
            "D:/demo".to_string(),
            "-B".to_string(),
            build_dir.to_string_lossy().into_owned(),
            "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".to_string(),
            "-G".to_string(),
            "Ninja".to_string(),
        ]
    );
}

#[test]
fn build_command_maps_actions_targets_and_env_to_cmake_build_args() {
    let system = CMakeSystem::with_tool("cmake-custom");
    let root = PathBuf::from("D:/demo");
    let build_dir = root.join("out/debug").to_string_lossy().into_owned();
    let options = ImportOptions {
        build_dir: Some(PathBuf::from("out/debug")),
        extra_args: vec!["-G".into(), "Ninja".into()],
        env: vec![("CC".into(), "clang".into())],
    };

    let build = system
        .build_command(&BuildRequest::new(
            root.clone(),
            options.clone(),
            BuildAction::Build,
            Some("demo_app".into()),
        ))
        .expect("build 命令");
    assert_eq!(build.program, "cmake-custom");
    assert_eq!(
        build.args,
        vec![
            "--build".to_string(),
            build_dir.clone(),
            "--target".to_string(),
            "demo_app".to_string()
        ]
    );
    assert_eq!(build.env, vec![("CC".to_string(), "clang".to_string())]);
    assert_eq!(build.working_directory, Some(root.clone()));
    assert!(build.display_line().contains("--build"));

    let rebuild = system
        .build_command(&BuildRequest::new(
            root.clone(),
            options.clone(),
            BuildAction::Rebuild,
            Some("demo_app".into()),
        ))
        .expect("rebuild 命令");
    assert_eq!(
        rebuild.args,
        vec![
            "--build".to_string(),
            build_dir.clone(),
            "--clean-first".to_string(),
            "--target".to_string(),
            "demo_app".to_string()
        ]
    );

    let clean = system
        .build_command(&BuildRequest::new(
            root.clone(),
            options,
            BuildAction::Clean,
            Some("ignored_target".into()),
        ))
        .expect("clean 命令");
    assert_eq!(
        clean.args,
        vec![
            "--build".to_string(),
            build_dir,
            "--target".to_string(),
            "clean".to_string()
        ],
        "clean 固定清理整个构建目录"
    );
    assert!(system.supports_build());
}

#[test]
fn fake_cmake_runner_yields_compile_commands_and_sdk_from_cache() {
    let root = temp_root("fake-runner");
    write_demo_cmake(&root);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let system = CMakeSystem::with_runner(Arc::new(move |request, cancel, tool| {
        assert!(!cancel.is_cancelled());
        let build_dir = request.build_dir();
        recorded
            .lock()
            .unwrap()
            .push((build_dir.clone(), tool.to_string()));
        std::fs::create_dir_all(&build_dir).expect("建 build dir");
        std::fs::write(
            build_dir.join("compile_commands.json"),
            "[{\"directory\":\".\",\"command\":\"c++ -c main.cpp\",\"file\":\"main.cpp\"}]\n",
        )
        .expect("写 compile_commands");
        std::fs::write(
            build_dir.join("CMakeCache.txt"),
            "CMAKE_CXX_COMPILER:FILEPATH=D:/toolchain/bin/clang++.exe\n",
        )
        .expect("写 CMakeCache");
        Ok(())
    }));

    let options = ImportOptions {
        build_dir: Some(PathBuf::from("out/debug")),
        extra_args: vec!["-DCMAKE_BUILD_TYPE=Debug".into()],
        env: Vec::new(),
    };
    let request = ImportRequest::new(&root, options);
    let cancel = CancelToken::new();
    let result = system.import(&request, &cancel).expect("导入成功");
    assert_eq!(result.system_id, "cmake");
    assert_eq!(result.model.modules.len(), 2);
    assert_eq!(
        result
            .artifact(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID)
            .map(Path::to_path_buf),
        Some(root.join("out/debug").join("compile_commands.json"))
    );
    assert_eq!(
        result.model.sdk.as_ref().and_then(|sdk| sdk.path.clone()),
        Some(PathBuf::from("D:/toolchain/bin/clang++.exe"))
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.generated_dirs, vec![root.join("out/debug")]);
    assert_eq!(result.excluded_dirs, vec![root.join("out/debug")]);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![(root.join("out/debug"), "cmake".to_string())]
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn import_with_progress_reports_stages_and_missing_tool_diagnostic() {
    let root = temp_root("progress");
    write_demo_cmake(&root);
    let progress = keyide_platform::tasks::ProgressReporter::new();
    let system = CMakeSystem::with_tool("keyide-missing-cmake-tool-for-test");
    let request = ImportRequest::new(&root, ImportOptions::default());
    let result = system
        .import_with_progress(&request, &CancelToken::new(), &progress)
        .expect("缺工具仍降级成功");
    let snapshot = progress.snapshot();
    assert_eq!(snapshot.done, 4);
    assert_eq!(snapshot.total, Some(4));
    assert_eq!(snapshot.stage.as_deref(), Some("生成工程模型"));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "cmake.tool-missing"),
        "{:?}",
        result.diagnostics
    );
    assert_eq!(result.generated_dirs, vec![root.join("build")]);
    assert_eq!(result.excluded_dirs, vec![root.join("build")]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn missing_cmake_tool_degrades_to_parsed_model_with_warning() {
    let root = temp_root("missing-tool");
    write_demo_cmake(&root);
    let system = CMakeSystem::with_tool("keyide-missing-cmake-tool-for-test");
    let request = ImportRequest::new(&root, ImportOptions::default());
    let result = system
        .import(&request, &CancelToken::new())
        .expect("缺少 cmake 时仍返回解析模型");
    assert_eq!(result.model.modules.len(), 2);
    assert_eq!(
        result.artifact(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID),
        None
    );
    assert!(
        result.warnings.iter().any(|w| w.contains("未找到")),
        "{:?}",
        result.warnings
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn configure_failure_and_cancellation_are_reported() {
    let root = temp_root("failure");
    write_demo_cmake(&root);
    let system =
        CMakeSystem::with_runner(Arc::new(|_, _, _| Err(ImportError::Failed("boom".into()))));
    let request = ImportRequest::new(&root, ImportOptions::default());
    assert_eq!(
        system.import(&request, &CancelToken::new()),
        Err(ImportError::Failed("boom".into()))
    );

    let cancel = CancelToken::new();
    cancel.cancel();
    assert_eq!(
        system.import(&request, &cancel),
        Err(ImportError::Cancelled)
    );
    assert!(!system.can_import(&root.join("missing")));
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn cmake_sync_service_retries_configure_failure_and_applies_directories(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use keyide_platform::Application;
    use keyide_platform::external_system::{ExternalProjectSystem, SyncStatus};

    let root = temp_root("sync-service");
    write_demo_cmake(&root);
    let app = Application::new(root.join("config"));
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
        service
            .start_with(
                &keyide_ui::runtime::runtime(cx),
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
            .retry(&keyide_ui::runtime::runtime(cx))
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
            .get(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID),
        Some(&root.join("build/compile_commands.json"))
    );
    let workspace = project.model().workspace();
    assert_eq!(workspace.origin.as_deref(), Some("CMake"));
    assert_eq!(workspace.snapshot.modules.len(), 2);
    assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
    assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
    assert_eq!(
        workspace.artifact(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID),
        Some(root.join("build/compile_commands.json").as_path())
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    std::fs::remove_dir_all(&root).ok();
}
