//! 语言服务运行时薄出口（F-8.2/F-9 起通用实现位于 `keyide_ui::api::runtime::language`）。

use std::path::Path;

use keyide_platform::language::LanguageServerConfig;
#[cfg(test)]
use keyide_platform::language::{LanguageDescriptor, LanguageService, WorkspaceFolder};

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::language::*;

/// 产品编译数据库服务器参数策略：仅 C/C++ 族语言追加 clangd 参数。
#[allow(dead_code)]
pub fn apply_compile_commands_dir(
    config: &mut LanguageServerConfig,
    language_id: &str,
    dir: Option<&Path>,
) {
    if !matches!(language_id, "c" | "cpp") {
        return;
    }
    let Some(dir) = dir else {
        return;
    };
    if config
        .args
        .iter()
        .any(|arg| arg.starts_with("--compile-commands-dir="))
    {
        return;
    }
    config
        .args
        .push(format!("--compile-commands-dir={}", dir.display()));
}

/// 产品语言运行时选项（语言包约定集中在此，不进入通用层）。
pub fn product_options() -> LanguageRuntimeOptions {
    keyide_product_idea::language::product_options()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Context;
    use gpui_kit::{
        AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px,
        size,
    };
    use keyide_platform::language::{
        LanguageEvent, LanguageServerConfig, LanguageState, LineColumn, RestartPolicy, TextRange,
    };
    use keyide_platform::vfs::FileType;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-language-runtime-{}-{tag}",
            std::process::id()
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建临时根");
        root
    }

    #[test]
    fn compile_commands_dir_is_only_added_for_c_family_servers() {
        let dir = PathBuf::from("D:/demo/build");
        let mut cpp = LanguageServerConfig::new("clangd");
        apply_compile_commands_dir(&mut cpp, "cpp", Some(&dir));
        assert_eq!(
            cpp.args,
            vec!["--compile-commands-dir=D:/demo/build".to_string()]
        );
        apply_compile_commands_dir(&mut cpp, "cpp", Some(&dir));
        assert_eq!(cpp.args.len(), 1, "重复设置不应追加第二个参数");

        let mut rust = LanguageServerConfig::new("rust-analyzer");
        apply_compile_commands_dir(&mut rust, "rust", Some(&dir));
        assert!(rust.args.is_empty());

        let mut c = LanguageServerConfig::new("clangd");
        apply_compile_commands_dir(&mut c, "c", Some(&dir));
        assert_eq!(
            c.args,
            vec!["--compile-commands-dir=D:/demo/build".to_string()]
        );
        apply_compile_commands_dir(&mut c, "c", None);
        assert_eq!(c.args.len(), 1);
    }

    #[gpui_kit::test]
    fn missing_server_command_backs_off_then_degrades_and_restart_resets(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("missing");
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.set_restart_policy(RestartPolicy::new(
                    Duration::from_millis(50),
                    Duration::from_millis(50),
                    2,
                ));
                runtime.set_root(Some(root.clone()), cx)
            });
        });
        assert_eq!(
            cx.read(|cx| runtime.read(cx).root().map(PathBuf::from)),
            Some(root.clone())
        );

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_syntax("rust")
            .with_server(LanguageServerConfig::new("keyide-missing-lsp-server"));
        let first = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        match first {
            Err(reason) => assert!(reason.contains("keyide-missing-lsp-server")),
            Ok(_) => panic!("缺失服务器命令应返回 Err"),
        }
        assert!(
            cx.update(|cx| crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .readiness()
                .is_ready()),
            "spawn 失败后 Indexing guard 必须释放回 Ready"
        );
        assert!(cx.read(|cx| runtime.read(cx).server_state("rust").is_none()));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("失败健康快照");
        assert_eq!(health.failures, 1);
        assert_eq!(health.next_retry_ms, Some(50));
        assert!(
            health
                .last_error
                .as_deref()
                .is_some_and(|r| r.contains("keyide-missing-lsp-server"))
        );
        assert!(health.logs.iter().any(|line| line.contains("启动失败")));
        assert!(
            health
                .logs
                .iter()
                .any(|line| line.contains("50 ms 后自动重试"))
        );

        // 同一语言后续文件静默降级（不再重复 Err/通知），等待退避重试。
        let second = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(second, Ok(None)));

        // 第一次退避后重试仍失败，进入第二次退避。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("退避健康快照");
        assert_eq!(health.failures, 2);
        assert_eq!(health.retries, 2);
        assert_eq!(health.next_retry_ms, Some(50));

        // 第二次退避后重试失败，达到 max_retries=2 后不再调度。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("耗尽健康快照");
        assert_eq!(health.failures, 3);
        assert_eq!(health.next_retry_ms, None);
        assert!(health.logs.iter().any(|line| line.contains("停止重试")));

        // 显式重启会重置失败计数/退避并立即再次尝试（首次失败重新上报 Err）。
        let restarted =
            cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.restart_language("rust", cx)));
        match restarted {
            Err(reason) => assert!(reason.contains("keyide-missing-lsp-server")),
            Ok(_) => panic!("重启缺失命令应返回 Err"),
        }
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("重启健康快照");
        assert_eq!(health.failures, 1);
        assert_eq!(health.next_retry_ms, Some(50));

        // 既没有 server 配置也没有内置服务的语言永远返回 Ok(None)；
        // 纯文本现在由内置 Grazi 服务提供诊断，因此这里使用未注册语言。
        let plain =
            LanguageDescriptor::new("keyide-no-service", "Plain Text", [FileType::new("text")]);
        let plain_result =
            cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&plain, cx)));
        assert!(matches!(plain_result, Ok(None)));
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn rust_server_requires_an_active_rust_project_facet(cx: &mut TestAppContext) {
        use keyide_platform::language::LanguageDescriptor;
        use keyide_platform::vfs::FileType;

        for has_manifest in [false, true] {
            let base = temp_root(if has_manifest {
                "rust-facet-manifest"
            } else {
                "rust-facet-plain"
            });
            let root = base.join("project");
            let config = base.join("config");
            std::fs::create_dir_all(root.join("src")).expect("建工程目录");
            std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
            if has_manifest {
                std::fs::write(
                    root.join("Cargo.toml"),
                    "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
                )
                .expect("写 Cargo.toml");
            }
            cx.update(|cx| {
                crate::app::launch_in(
                    cx,
                    crate::app::Startup::Restore {
                        cli_folder: Some(root.clone()),
                        env_folder: None,
                    },
                    config,
                    &[],
                )
            });
            cx.run_until_parked();
            let project = cx.update(|cx| {
                crate::workspace_runtime::active_project(cx)
                    .expect("工程")
                    .clone()
            });
            assert_eq!(
                project.facets().has_kind("rust"),
                has_manifest,
                "只有存在 Cargo 标记时才激活 Rust Facet"
            );
            let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
            let runtime = cx.update(|cx| {
                cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
            });
            cx.update(|cx| {
                runtime.update(cx, |runtime, cx| {
                    runtime.open_project(Some(root.clone()), &project, cx);
                });
            });
            let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
                .with_syntax("rust")
                .with_server(
                    LanguageServerConfig::new("keyide-missing-rust-lsp").requiring_facet("rust"),
                );
            let restricted = cx.update(|cx| {
                runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx))
            });
            assert!(matches!(restricted, Ok(None)));
            cx.update(|_| project.set_trusted(true).unwrap());

            let result = cx.update(|cx| {
                runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx))
            });
            if has_manifest {
                assert!(
                    result.is_err(),
                    "Rust Facet 激活后才应尝试启动 rust-analyzer"
                );
                assert!(
                    cx.read(|cx| runtime.read(cx).server_health("rust"))
                        .is_some(),
                    "启动尝试应留下健康快照"
                );
            } else {
                assert!(
                    matches!(result, Ok(None)),
                    "未激活 Rust Facet 时不得启动服务器，实际返回 Err 或服务"
                );
                assert!(
                    cx.read(|cx| runtime.read(cx).server_health("rust"))
                        .is_none(),
                    "未激活 Rust Facet 时不应创建服务器槽位"
                );
            }
            std::fs::remove_dir_all(&base).ok();
        }
    }

    #[gpui_kit::test]
    fn removing_rust_marker_stops_facet_gated_server(cx: &mut TestAppContext) {
        use keyide_platform::language::{LanguageDescriptor, LanguageService};
        use keyide_platform::vfs::FileType;

        struct DummyService;
        impl LanguageService for DummyService {}

        let base = temp_root("rust-facet-stop");
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(root.join("src")).expect("建工程目录");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .expect("写 Cargo.toml");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_syntax("rust")
            .with_server(
                LanguageServerConfig::new("keyide-missing-rust-lsp").requiring_facet("rust"),
            );
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust",
                    Arc::new(DummyService),
                );
            });
        });
        cx.read(|cx| {
            assert_eq!(
                runtime.read(cx).server_state("rust"),
                Some(LanguageState::Starting)
            );
        });

        project
            .vfs()
            .delete(&root.join("Cargo.toml"))
            .expect("删除 Cargo.toml");
        cx.run_until_parked();
        assert!(
            !project.facets().has_kind("rust"),
            "VFS 删除标记后应重新识别工程 Facet"
        );
        cx.read(|cx| {
            assert!(
                runtime.read(cx).server_state("rust").is_none(),
                "工程特性停用后服务器槽位必须停止并移除"
            );
        });

        project
            .vfs()
            .create_file(
                &root.join("Cargo.toml"),
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
            )
            .expect("恢复 Cargo.toml");
        cx.run_until_parked();
        assert!(project.facets().has_kind("rust"));
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert!(
                runtime.server_health("rust").is_some(),
                "Facet 恢复后应重新评估服务器启动"
            );
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn server_settings_override_command_layers_and_disable_launch(cx: &mut TestAppContext) {
        let base = temp_root("config-override");
        let root = base.join("project");
        std::fs::create_dir_all(&root).expect("建工程目录");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.set_root(Some(root.clone()), cx)));

        use keyide_platform::language::{LanguageServerOverride, LanguageServerSettings};
        use keyide_platform::settings::SettingScope;
        use std::collections::BTreeMap;
        let app_settings = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    command: Some("keyide-app-missing".into()),
                    args: Some(vec!["--app".into()]),
                    env: BTreeMap::from([("APP_ENV".into(), "1".into())]),
                    enabled: Some(true),
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Application,
            &app_settings,
        )
        .expect("保存应用层");
        let project_settings = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    args: Some(vec!["--project".into()]),
                    env: BTreeMap::from([("PROJECT_ENV".into(), "yes".into())]),
                    ..Default::default()
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Project,
            &project_settings,
        )
        .expect("保存工程层");

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("rust-analyzer"));
        let result = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(result, Err(ref reason) if reason.contains("keyide-app-missing")));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("健康快照");
        assert_eq!(health.command, "keyide-app-missing");
        assert_eq!(health.args, vec!["--project".to_string()]);
        assert!(
            health
                .env
                .contains(&("APP_ENV".to_string(), "1".to_string()))
        );
        assert!(
            health
                .env
                .contains(&("PROJECT_ENV".to_string(), "yes".to_string()))
        );

        // 工程级禁用后下次解析不再启动，健康状态标记已禁用。
        let disabled = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    enabled: Some(false),
                    ..Default::default()
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Project,
            &disabled,
        )
        .expect("保存禁用");
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx)));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("禁用健康快照");
        assert!(!health.enabled);
        assert!(matches!(health.state, LanguageState::Stopped));
        assert!(cx.read(|cx| runtime.read(cx).server_state("rust").is_none()));
        let ensured = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(ensured, Ok(None)));
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn workspace_symbols_enter_the_project_symbol_index_when_server_becomes_running(
        cx: &mut TestAppContext,
    ) {
        use keyide_platform::language::{LanguageCapabilities, LanguageFuture, WorkspaceSymbol};
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct FakeSymbolService {
            symbols: Vec<WorkspaceSymbol>,
            capabilities: LanguageCapabilities,
            calls: Arc<AtomicUsize>,
        }

        impl LanguageService for FakeSymbolService {
            fn capabilities(&self) -> LanguageCapabilities {
                self.capabilities
            }

            fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                assert_eq!(query, "");
                let symbols = self.symbols.clone();
                Box::pin(async move { Ok(symbols) })
            }
        }

        let base = temp_root("workspace-symbols");
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建工程目录");
        let source = root.join("src/generated.rs");
        std::fs::write(&source, "// generated symbols only from LSP\n").expect("写源文件");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let canonical_root = project.root().expect("工程根").to_path_buf();
        let source_path = canonical_root.join("src/generated.rs");
        let outside = base.join("outside.rs");
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });

        let calls = Arc::new(AtomicUsize::new(0));
        let service: Arc<dyn LanguageService> = Arc::new(FakeSymbolService {
            capabilities: LanguageCapabilities {
                workspace_symbols: true,
                ..LanguageCapabilities::default()
            },
            calls: Arc::clone(&calls),
            symbols: vec![
                WorkspaceSymbol {
                    name: "LspOnlySymbol".into(),
                    detail: Some("lsp-crate".into()),
                    kind: keyide_platform::language::OutlineKind::Function,
                    location: keyide_platform::language::Location {
                        path: source_path.clone(),
                        range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 12)),
                    },
                },
                WorkspaceSymbol {
                    name: "OutsideRootSymbol".into(),
                    detail: None,
                    kind: keyide_platform::language::OutlineKind::Struct,
                    location: keyide_platform::language::Location {
                        path: outside,
                        range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 5)),
                    },
                },
            ],
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", service);
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let symbols = project.index().search_symbols("LspOnlySymbol", 10);
        assert_eq!(symbols.len(), 1, "LSP workspace symbol 应进入符号索引");
        assert_eq!(symbols[0].path, source_path);
        assert_eq!(symbols[0].detail.as_deref(), Some("lsp-crate"));
        let search_hits = project.search().search_symbols(
            "LspOnlySymbol",
            &keyide_platform::search::SearchScope::Project,
            10,
        );
        assert_eq!(search_hits.len(), 1, "统一搜索 API 应检索到 LSP 符号");
        assert_eq!(search_hits[0].selection_range.start, LineColumn::new(0, 0));
        assert!(
            project
                .index()
                .symbols_for(&source_path)
                .iter()
                .any(|symbol| symbol.name == "LspOnlySymbol")
        );
        assert!(
            project.index().search_symbols("OutsideRoot", 10).is_empty(),
            "工程根外路径必须过滤"
        );

        // 能力未声明时不请求 workspace/symbol。
        let plain_calls = Arc::new(AtomicUsize::new(0));
        let plain: Arc<dyn LanguageService> = Arc::new(FakeSymbolService {
            capabilities: LanguageCapabilities::default(),
            calls: Arc::clone(&plain_calls),
            symbols: Vec::new(),
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("text", plain);
                runtime.on_event(
                    "text",
                    "text",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        assert_eq!(plain_calls.load(Ordering::SeqCst), 0);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn model_events_update_compile_commands_and_restart_c_family_servers(cx: &mut TestAppContext) {
        use keyide_platform::project_model::{
            Module, ModuleKind, ProjectModelSnapshot, WorkspaceModel,
        };

        struct DummyService;
        impl LanguageService for DummyService {}

        let base = temp_root("model-events");
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        cx.read(|cx| assert_eq!(runtime.read(cx).compile_commands_dir(), None));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server("cpp", Arc::new(DummyService));
            });
        });

        let model = project.model();
        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                Vec::new(),
            )],
            ..Default::default()
        })
        .with_artifact(
            crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID,
            root.join("build/compile_commands.json"),
        );
        model.replace_workspace(workspace);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.compile_commands_dir(),
                Some(root.join("build").as_path()),
                "模型事件应更新编译数据库目录"
            );
            assert!(
                runtime.server_state("cpp").is_none(),
                "编译数据库变化应丢弃旧 c/cpp 服务器槽位"
            );
        });

        let mut next = model.workspace();
        next.artifacts.insert(
            crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID.to_string(),
            root.join("out/compile_commands.json"),
        );
        model.replace_workspace(next);
        cx.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                runtime.read(cx).compile_commands_dir(),
                Some(root.join("out").as_path())
            );
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn model_events_update_multi_root_workspace_folders_for_running_services(
        cx: &mut TestAppContext,
    ) {
        use keyide_platform::language::WorkspaceFolder as PlatformWorkspaceFolder;
        use keyide_platform::project_model::{
            ContentRoot, Module, ModuleKind, ProjectModelSnapshot, WorkspaceModel,
        };
        use std::sync::Mutex;

        struct RecordingService {
            updates: Arc<Mutex<Vec<Vec<PlatformWorkspaceFolder>>>>,
        }
        impl LanguageService for RecordingService {
            fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
                self.updates.lock().unwrap().push(folders.to_vec());
            }
            fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
                self.updates
                    .lock()
                    .unwrap()
                    .last()
                    .cloned()
                    .unwrap_or_default()
            }
        }

        let base = temp_root("multi-root");
        let root = base.join("project");
        let extra = base.join("shared");
        std::fs::create_dir_all(root.join("src")).expect("建 root/src");
        std::fs::create_dir_all(extra.join("include")).expect("建 extra/include");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        let updates = Arc::new(Mutex::new(Vec::new()));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server(
                    "rust",
                    Arc::new(RecordingService {
                        updates: Arc::clone(&updates),
                    }),
                );
            });
        });

        let model = project.model();
        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo",
                ModuleKind::Executable,
                vec![ContentRoot::new(root.clone(), Vec::new())],
            )],
            ..Default::default()
        });
        model.replace_workspace(workspace);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(runtime.workspace_folders().len(), 1);
            assert_eq!(runtime.workspace_folders()[0].path, root);
        });
        assert!(updates.lock().unwrap().is_empty(), "单根未变化时不应广播");

        let mut next = model.workspace();
        next.snapshot.modules[0]
            .content_roots
            .push(ContentRoot::new(extra.clone(), Vec::new()));
        model.replace_workspace(next);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            let folders = runtime.workspace_folders();
            assert_eq!(folders.len(), 2, "应同时包含工程根与额外内容根");
            assert!(folders.iter().any(|folder| folder.path == root));
            assert!(folders.iter().any(|folder| folder.path == extra));
        });
        let recorded = updates.lock().unwrap();
        assert_eq!(recorded.last().expect("收到多根更新").len(), 2);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn multiple_servers_for_one_language_merge_into_composite_service(cx: &mut TestAppContext) {
        use keyide_platform::language::{Hover, LanguageCapabilities, LineColumn, WorkspaceFolder};

        struct PrimaryService;
        impl LanguageService for PrimaryService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities::default()
            }
        }
        struct ExtraService;
        impl LanguageService for ExtraService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    hover: true,
                    workspace_folders: true,
                    ..Default::default()
                }
            }
            fn hover(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> keyide_platform::language::LanguageFuture<Option<Hover>> {
                Box::pin(async move {
                    Ok(Some(Hover {
                        contents: "from extra server".into(),
                        range: None,
                    }))
                })
            }
            fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
                vec![WorkspaceFolder::new("extra-root")]
            }
        }

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let root = temp_root("multi-server");
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.set_root(Some(root.clone()), cx)));

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("rust-analyzer"))
            .with_extra_server(LanguageServerConfig::new("rust-aux").with_id("rust-aux"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust",
                    Arc::new(PrimaryService),
                );
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust-aux",
                    Arc::new(ExtraService),
                );
            });
        });
        let service = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)))
            .expect("组合服务")
            .expect("存在服务");
        assert!(service.capabilities().hover);
        assert!(service.capabilities().workspace_folders);
        assert_eq!(
            service.workspace_folders(),
            vec![WorkspaceFolder::new("extra-root")]
        );
        // 能力未声明时组合服务返回 Unsupported 的请求路由由平台组合服务测试覆盖。
        assert!(!service.capabilities().completion);
        let _ = (PrimaryService, ExtraService, LineColumn::new(0, 0));
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn crashing_server_schedules_backoff_and_retains_logs(cx: &mut TestAppContext) {
        struct FakeService;
        impl LanguageService for FakeService {}

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let root = temp_root("crash-backoff");
        let runtime = cx.update(|cx| {
            cx.new(|cx| LanguageRuntime::new_with_options(product_options(), editor, true, cx))
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.set_restart_policy(RestartPolicy::new(
                    Duration::from_millis(50),
                    Duration::from_millis(50),
                    1,
                ));
                runtime.set_root(Some(root.clone()), cx);
            });
        });
        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("keyide-missing-lsp-server"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust",
                    Arc::new(FakeService),
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Log("stderr: indexing".into()),
                    cx,
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Failed("boom".into())),
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.server_state("rust"),
                Some(LanguageState::Failed("boom".into()))
            );
            let health = runtime.server_health("rust").expect("健康快照");
            assert_eq!(health.failures, 1);
            assert_eq!(health.next_retry_ms, Some(50));
            assert_eq!(health.last_error.as_deref(), Some("boom"));
            assert!(health.logs.iter().any(|line| line == "stderr: indexing"));
            assert!(
                health
                    .logs
                    .iter()
                    .any(|line| line.contains("运行失败: boom"))
            );
            assert!(
                health
                    .logs
                    .iter()
                    .any(|line| line.contains("50 ms 后自动重试"))
            );
        });

        // 退避后自动重试（缺失命令再次失败），达到 max_retries=1 后停止。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert!(runtime.server_state("rust").is_none());
            let health = runtime.server_health("rust").expect("重试后健康快照");
            assert_eq!(health.failures, 2);
            assert_eq!(health.next_retry_ms, None);
            assert!(health.logs.iter().any(|line| line.contains("停止重试")));
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn running_server_pulls_diagnostics_for_open_tabs(cx: &mut TestAppContext) {
        use keyide_platform::language::{
            Diagnostic as PlatformDiagnostic, DiagnosticSeverity, LanguageCapabilities,
        };

        struct PullService;
        impl LanguageService for PullService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    pull_diagnostics: true,
                    ..Default::default()
                }
            }

            fn pull_diagnostics(
                &self,
                _path: &std::path::Path,
            ) -> keyide_platform::language::LanguageFuture<Vec<PlatformDiagnostic>> {
                Box::pin(async move {
                    Ok(vec![PlatformDiagnostic {
                        range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 7)),
                        severity: DiagnosticSeverity::Warning,
                        message: "pulled while running".into(),
                        source: Some("fake".into()),
                        code: None,
                    }])
                })
            }
        }

        cx.update(crate::app::init);
        let editor_entity =
            cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("pull-running");
        let file = root.join("main.rs");
        std::fs::write(&file, "fn main() {}\n").expect("写 main.rs");
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor_entity.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        let runtime = cx.update(|cx| crate::workspace_session::language(cx).expect("语言运行时"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullService));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = editor_entity.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(diagnostics.len(), 1);
            let first = diagnostics.range(0..usize::MAX).next().expect("第一条诊断");
            assert_eq!(first.message.as_ref(), "pulled while running");
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn diagnostics_events_reach_the_open_editor_tab_and_logs_are_retained(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("events");
        let file = root.join("main.rs");
        std::fs::write(&file, "fn main() {}\n").expect("写 main.rs");
        let app = keyide_platform::Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");

        let runtime = cx.update(|cx| {
            cx.new(|cx| {
                LanguageRuntime::new_with_options(product_options(), editor.clone(), true, cx)
            })
        });
        let diagnostics = vec![keyide_platform::language::Diagnostic {
            range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 7)),
            severity: keyide_platform::language::DiagnosticSeverity::Error,
            message: "bad".into(),
            source: Some("fake".into()),
            code: None,
        }];
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullServiceForLog));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Diagnostics {
                        path: file.clone(),
                        version: Some(1),
                        diagnostics,
                    },
                    cx,
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Log("stderr: indexing".into()),
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let diagnostics = editor.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(diagnostics.len(), 1, "LSP 诊断事件应写进对应标签");
            let logs = runtime.read(cx).server_logs("rust");
            assert!(logs.iter().any(|line| line == "stderr: indexing"));
        });
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn lsp_diagnostics_merge_with_psi_and_clear_on_server_stop(cx: &mut TestAppContext) {
        use keyide_platform::language::{Diagnostic as PlatformDiagnostic, DiagnosticSeverity};

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("lsp-psi-merge");
        let file = root.join("main.rs");
        let source = "fn main( {\n    let x = 1;\n}\n// line four\n// line five\n// line six\n";
        std::fs::write(&file, source).expect("写 broken Rust");
        let app = keyide_platform::Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        let psi_diagnostics = cx.read(|cx| editor.read(cx).diagnostics_for_path(&file));
        assert!(!psi_diagnostics.is_empty(), "PSI 语法诊断应即时产生");
        assert!(
            psi_diagnostics
                .iter()
                .all(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi"))
        );
        let colliding_range = psi_diagnostics[0].range;
        let lsp_diagnostic = PlatformDiagnostic {
            range: colliding_range,
            severity: DiagnosticSeverity::Error,
            message: "lsp merged".into(),
            source: Some("fake-lsp".into()),
            code: Some("E0001".into()),
        };

        let runtime = cx.update(|cx| {
            cx.new(|cx| {
                LanguageRuntime::new_with_options(product_options(), editor.clone(), true, cx)
            })
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullServiceForLog));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Diagnostics {
                        path: file.clone(),
                        version: Some(1),
                        diagnostics: vec![lsp_diagnostic],
                    },
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let merged = editor.read(cx).diagnostics_for_path(&file);
            assert_eq!(merged.len(), psi_diagnostics.len());
            assert!(merged.iter().any(|diagnostic| {
                diagnostic.message == "lsp merged"
                    && diagnostic.source.as_deref() == Some("fake-lsp")
            }));
            assert!(!merged.iter().any(|diagnostic| {
                diagnostic.range == colliding_range
                    && diagnostic.source.as_deref() == Some("keyide.psi")
            }));
            let editor_diags = editor.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("编辑器诊断集");
            assert_eq!(editor_diags.len(), merged.len());
        });

        // 服务器停止后清空 LSP 诊断，但 PSI 语法诊断保留可见。
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.stop_server("rust", "test stop", cx);
            });
        });
        cx.read(|cx| {
            assert_eq!(editor.read(cx).diagnostics_for_path(&file), psi_diagnostics);
        });
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn json_schema_mapping_validates_opened_document_and_reloads_settings(cx: &mut TestAppContext) {
        assert_schema_mapping_updates_diagnostics(
            cx,
            "json",
            "{\"name\": 1}\n",
            "{\"name\": \"alice\"}\n",
        );
    }

    #[gpui_kit::test]
    fn yaml_schema_mapping_validates_opened_document_and_reloads_settings(cx: &mut TestAppContext) {
        assert_schema_mapping_updates_diagnostics(
            cx,
            "yml",
            "# config\nname: 1\n",
            "# config\nname: alice\n",
        );
    }

    fn assert_schema_mapping_updates_diagnostics(
        cx: &mut TestAppContext,
        extension: &str,
        invalid: &str,
        valid: &str,
    ) {
        use keyide_platform::serde_json::json;
        use keyide_platform::settings::SettingScope;
        use std::time::Duration;

        let root = temp_root(&format!("{extension}-schema-runtime"));
        let config = root.join("config");
        std::fs::create_dir_all(root.join("schemas")).expect("schema dir");
        std::fs::create_dir_all(root.join("data")).expect("data dir");
        std::fs::write(
            root.join("schemas").join("user.json"),
            r#"{"type":"object","required":["name"],"properties":{"name":{"type":"string"}}}"#,
        )
        .expect("schema");
        std::fs::write(
            root.join("schemas").join("strict-user.json"),
            r#"{"type":"object","required":["name","age"],"properties":{"name":{"type":"string"},"age":{"type":"integer"}}}"#,
        )
        .expect("strict schema");
        let relative = format!("data/user.{extension}");
        let document = root.join(&relative);
        std::fs::write(&document, invalid).expect("document");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| crate::workspace_runtime::active_project(cx).expect("工程"));
        let key = keyide_platform::product_settings_key_prefix!("language.json-schema.mappings");
        let initial = json!([{
            "name": "User",
            "schema_path": "schemas/user.json",
            "schema_version": "SCHEMA_7",
            "application_defined": false,
            "patterns": [{"path": relative, "kind": "File"}]
        }]);
        let application = project.application().clone();
        // 模拟应用启动注册：schema::register_schema 已在 init 中注册该键。
        assert!(application.settings_service().is_registered(key));
        project
            .settings_service()
            .set_raw(key, SettingScope::Project, initial)
            .expect("写入 JSON Schema 映射");
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let runtime = cx.update(|cx| crate::workspace_session::language(cx).expect("语言运行时"));
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&document, &project.vfs(), window, cx)
                    .expect("打开待校验文件");
            });
        })
        .expect("窗口更新");
        let schema_diagnostics = |cx: &gpui_kit::App| {
            editor
                .read(cx)
                .diagnostics_for_path(&document)
                .into_iter()
                .filter(|diagnostic| {
                    diagnostic.source.as_deref()
                        == Some(keyide_platform::language::JSON_SCHEMA_DIAGNOSTIC_SOURCE)
                })
                .collect::<Vec<_>>()
        };
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = schema_diagnostics(cx);
            assert_eq!(diagnostics.len(), 1, "实际诊断: {diagnostics:?}");
            assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
            assert!(diagnostics[0].message.contains("string"));
            if extension == "yml" {
                assert_eq!(diagnostics[0].range.start, LineColumn::new(1, 6));
            }
        });

        // 编辑文档后 pull diagnostics 自动刷新。
        project
            .documents()
            .set_text(&document, valid)
            .expect("写回文档");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(schema_diagnostics(cx).is_empty(), "文档修改后应重新校验");
        });

        // Apply 新映射后 reload_settings 重装内置服务并刷新打开文档。
        let strict = json!([{
            "name": "StrictUser",
            "schema_path": "schemas/strict-user.json",
            "schema_version": "SCHEMA_7",
            "application_defined": false,
            "patterns": [{"path": relative, "kind": "File"}]
        }]);
        project
            .settings_service()
            .set_raw(key, SettingScope::Project, strict)
            .expect("更新映射");
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx));
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = schema_diagnostics(cx);
            let messages: Vec<&str> = diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect();
            assert!(
                diagnostics.iter().any(|diagnostic| {
                    diagnostic.code.as_deref() == Some("required")
                        && diagnostic.message.contains("age")
                }),
                "实际诊断: {messages:?}"
            );
        });

        // 未注册/非法映射不产生诊断，关闭服务后快照清空。
        let empty = json!([]);
        project
            .settings_service()
            .set_raw(key, SettingScope::Project, empty)
            .expect("清空映射");
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx));
        });
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(schema_diagnostics(cx).is_empty());
        });
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn grazi_builtin_reports_markdown_lints_and_reloads_settings(cx: &mut TestAppContext) {
        use keyide_platform::serde_json::json;
        use keyide_platform::settings::SettingScope;

        let root = temp_root("grazi-runtime");
        let config = root.join("config");
        let document = root.join("notes.md");
        std::fs::write(&document, "This is an test.\n").expect("markdown document");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
        });
        let project = cx.update(|cx| crate::workspace_runtime::active_project(cx).expect("工程"));
        let context_key =
            keyide_platform::product_settings_key_prefix!("editor.grazi.checking_context");
        let suppressed_key =
            keyide_platform::product_settings_key_prefix!("editor.grazi.suppressed");
        assert!(project.settings_service().is_registered(context_key));
        assert!(project.settings_service().is_registered(suppressed_key));
        assert!(project.settings_service().is_registered(
            keyide_platform::product_settings_key_prefix!("editor.spelling.application_words")
        ));
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let runtime = cx.update(|cx| crate::workspace_session::language(cx).expect("语言运行时"));
        let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&document, &project.vfs(), window, cx)
                    .expect("打开 Markdown");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = editor.read(cx).diagnostics_for_path(&document);
            assert!(!diagnostics.is_empty(), "Grazi 应报告英文语法问题");
            assert!(diagnostics.iter().all(|diagnostic| {
                diagnostic.source.as_deref()
                    == Some(keyide_platform::language::GRAZI_DIAGNOSTIC_SOURCE)
            }));
        });

        // 关闭注释/文档检查后 reload 清空诊断（Markdown 归入文档/文本检查）。
        project
            .settings_service()
            .set_raw(
                context_key,
                SettingScope::Application,
                json!({
                    "check_in_commit_messages": true,
                    "check_in_string_literals": false,
                    "check_in_comments": false,
                    "check_in_documentation": false,
                    "disabled_languages": [],
                    "enabled_languages": []
                }),
            )
            .expect("关闭 Grazi 检查");
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx));
        });
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(editor.read(cx).diagnostics_for_path(&document).is_empty());
        });

        // 恢复检查并添加例外短语后，诊断被真实抑制。
        project
            .settings_service()
            .set_raw(
                context_key,
                SettingScope::Application,
                json!({
                    "check_in_commit_messages": true,
                    "check_in_string_literals": false,
                    "check_in_comments": true,
                    "check_in_documentation": true,
                    "disabled_languages": [],
                    "enabled_languages": []
                }),
            )
            .expect("恢复 Grazi 检查");
        project
            .settings_service()
            .set_raw(
                suppressed_key,
                SettingScope::Application,
                json!(["an test"]),
            )
            .expect("添加例外");
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx));
        });
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(editor.read(cx).diagnostics_for_path(&document).is_empty());
        });
        std::fs::remove_dir_all(root).ok();
    }

    struct PullServiceForLog;
    impl LanguageService for PullServiceForLog {}
}
