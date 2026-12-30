//! 构建导入编排薄出口（F-8.2 起实现位于 `keyide_ui::api::runtime::project_import`）。

#[allow(unused_imports)]
pub(crate) use crate::product_conventions::COMPILE_COMMANDS_ARTIFACT_ID;
#[allow(unused_imports)]
pub use keyide_ui::api::runtime::project_import::{
    ImportStatus, ProjectImportState, load_import_options,
};

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Entity, TestAppContext};
    use keyide_platform::Application;
    use keyide_platform::SourceRootKind;
    use keyide_platform::external_system::SyncDiagnosticSeverity;
    use keyide_platform::external_system::{
        self, BuildAction, BuildStatus, ExternalProjectSystem, ImportError, ImportOptions,
        ImportRequest, ImportResult,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::project_model::{
        ContentRoot, Module, ModuleKind, ProjectModel, ProjectModelSnapshot, SourceRoot,
    };
    use keyide_platform::readiness::ReadinessKind;
    use keyide_platform::tasks::CancelToken;
    use keyide_ui::api::runtime::build::BuildRuntime;
    use keyide_ui::api::runtime::run::{RunRuntime, RunStatus};

    use super::*;

    struct FakeSystem {
        fail_remaining: AtomicUsize,
        log: Arc<Mutex<Vec<ImportOptions>>>,
    }

    impl ExternalProjectSystem for FakeSystem {
        fn id(&self) -> &'static str {
            "fake-import"
        }

        fn display_name(&self) -> &'static str {
            "Fake Import"
        }

        fn can_import(&self, project_root: &Path) -> bool {
            project_root.join("keyide.fake-import").is_file()
        }

        fn build_script_filter(&self) -> Option<fn(&Path) -> bool> {
            Some(|path| path.extension().is_some_and(|ext| ext == "fake-import"))
        }

        fn import(
            &self,
            request: &ImportRequest,
            cancel: &CancelToken,
        ) -> Result<ImportResult, ImportError> {
            if cancel.is_cancelled() {
                return Err(ImportError::Cancelled);
            }
            self.log.lock().unwrap().push(request.options.clone());
            if self.fail_remaining.load(Ordering::SeqCst) > 0 {
                self.fail_remaining.fetch_sub(1, Ordering::SeqCst);
                return Err(ImportError::Failed("fake import failed".into()));
            }
            let root = &request.project_root;
            let module = Module::new(
                "fake_target",
                "fake_target",
                ModuleKind::Executable,
                vec![ContentRoot::new(
                    root.join("src"),
                    vec![SourceRoot::main(root.join("src"))],
                )],
            );
            Ok(ImportResult {
                system_id: "fake-import".into(),
                model: ProjectModelSnapshot {
                    modules: vec![module],
                    ..Default::default()
                },
                artifacts: std::collections::BTreeMap::from([(
                    COMPILE_COMMANDS_ARTIFACT_ID.to_string(),
                    request.build_dir().join("compile_commands.json"),
                )]),
                warnings: vec!["fake warning".into()],
                diagnostics: vec![keyide_platform::external_system::SyncDiagnostic::warning(
                    "fake-import.warning",
                    "fake warning",
                )],
                generated_dirs: vec![request.build_dir()],
                excluded_dirs: vec![request.build_dir()],
            })
        }
    }

    struct FakeImportPlugin {
        system: Arc<FakeSystem>,
    }

    impl Plugin for FakeImportPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.fake-import", "Fake Import", "0.1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            external_system::contribute(host, -1, self.system.clone());
        }
    }

    fn temp_project(tag: &str) -> (PathBuf, PathBuf) {
        let base =
            std::env::temp_dir().join(format!("keyide-p4-import-{}-{tag}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
        std::fs::write(root.join("README.md"), "# demo\n").expect("写 README");
        (base, root)
    }

    fn fake_plugin(fail: bool) -> (FakeImportPlugin, Arc<Mutex<Vec<ImportOptions>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let plugin = FakeImportPlugin {
            system: Arc::new(FakeSystem {
                fail_remaining: AtomicUsize::new(usize::from(fail)),
                log: log.clone(),
            }),
        };
        (plugin, log)
    }

    fn wait_for_build_terminal_status(
        cx: &mut TestAppContext,
        build: &Entity<BuildRuntime>,
    ) -> BuildStatus {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            cx.run_until_parked();
            let status = cx.read(|cx| build.read(cx).status());
            if status.is_terminal() {
                return status;
            }
            if Instant::now() >= deadline {
                panic!("等待 Cargo 构建超时: {status:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_run_terminal_status(
        cx: &mut TestAppContext,
        run: &Entity<RunRuntime>,
    ) -> RunStatus {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            cx.run_until_parked();
            let status = cx.read(|cx| run.read(cx).status().clone());
            if matches!(
                status,
                RunStatus::Exited { .. } | RunStatus::Failed { .. } | RunStatus::Stopped { .. }
            ) {
                return status;
            }
            if Instant::now() >= deadline {
                panic!("等待 Cargo 运行超时: {status:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_run_configuration(cx: &mut TestAppContext, run: &Entity<RunRuntime>) {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            cx.run_until_parked();
            if cx.read(|cx| !run.read(cx).configurations().configurations.is_empty()) {
                return;
            }
            if Instant::now() >= deadline {
                panic!("等待自动运行配置超时");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_cargo_terminal_status(
        cx: &mut TestAppContext,
        import: &Entity<ProjectImportState>,
    ) -> ImportStatus {
        use std::time::{Duration, Instant};

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            cx.run_until_parked();
            let status = cx.read(|cx| import.read(cx).status().clone());
            if matches!(
                status,
                ImportStatus::Ready { .. }
                    | ImportStatus::Failed { .. }
                    | ImportStatus::Cancelled { .. }
            ) {
                return status;
            }
            if Instant::now() >= deadline {
                panic!("等待 Cargo 导入超时: {status:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[gpui_kit::test]
    fn build_script_sync_honors_project_mode_for_ide_writes(cx: &mut TestAppContext) {
        use keyide_platform::serde_json::json;
        use keyide_platform::settings::SettingScope;
        use std::time::Duration;

        let (base, root) = temp_project("build-script-sync");
        let script = root.join("keyide.fake-import");
        std::fs::write(&script, "initial").unwrap();
        let (plugin, log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, base.join("config"), &[&plugin]).unwrap()
        });
        cx.run_until_parked();
        let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).unwrap());
        let apply = |enabled, mode| {
            project
                .settings_service()
                .set_raw(
                    "idea.settings.build.tools.auto_reload",
                    SettingScope::Project,
                    json!({"enabled": enabled, "mode": mode}),
                )
                .unwrap();
        };
        let flush = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        };

        project
            .vfs()
            .write_text(&script, "write within IDE")
            .unwrap();
        flush(cx);
        assert_eq!(log.lock().unwrap().len(), 1, "selective ignores IDE saves");

        apply(true, "all");
        for name in [".git", ".idea"] {
            let ignored = root.join(name);
            std::fs::create_dir(&ignored).unwrap();
            project
                .vfs()
                .create_file(&ignored.join("keyide.fake-import"), "metadata script")
                .unwrap();
        }
        project
            .vfs()
            .write_text(&root.join("README.md"), "unrelated")
            .unwrap();
        flush(cx);
        assert_eq!(
            log.lock().unwrap().len(),
            1,
            "product metadata never triggers sync"
        );
        project.vfs().write_text(&script, "second save").unwrap();
        project
            .vfs()
            .write_text(&script, "third save in same burst")
            .unwrap();
        flush(cx);
        assert_eq!(log.lock().unwrap().len(), 2, "same burst syncs only once");

        apply(false, "all");
        project.vfs().write_text(&script, "sync disabled").unwrap();
        flush(cx);
        assert_eq!(log.lock().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(base);
    }

    #[gpui_kit::test]
    fn fake_external_system_imports_model_updates_tree_targets_and_settings(
        cx: &mut TestAppContext,
    ) {
        let (base, root) = temp_project("success");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("按文件夹初始化");
        });

        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        assert_eq!(
            project.readiness().state().kind,
            ReadinessKind::Importing,
            "后台导入期间工程应为 Importing"
        );
        assert!(matches!(
            cx.read(|cx| import_entity.read(cx).status().clone()),
            ImportStatus::Running { .. }
        ));
        cx.run_until_parked();
        assert!(
            project.readiness().is_ready(),
            "导入完成回调必须释放 ReadinessGuard"
        );

        let expected_db = root.join("build").join("compile_commands.json");
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert_eq!(
                state.status(),
                &ImportStatus::Ready {
                    system: "Fake Import".into(),
                    warnings: vec!["fake warning".into()],
                }
            );
            assert_eq!(state.model().modules.len(), 1);
            assert_eq!(state.compile_commands(), Some(expected_db.as_path()));
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.label == "fake_target" && row.module.is_some()),
                "Project 树应按模型显示模块: {rows:?}"
            );
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(
                language.read(cx).compile_commands_dir(),
                Some(root.join("build").as_path())
            );
        });
        let model = project
            .services()
            .get::<ProjectModel>()
            .expect("ProjectModel 服务")
            .snapshot();
        assert_eq!(model.modules[0].id, "fake_target");
        assert_eq!(log.lock().unwrap().len(), 1);

        // Targets 面板观察导入状态并渲染模块行。
        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find(("target-row", 0usize)).is_some(),
                "Targets 面板应渲染导入结果行"
            );
        })
        .expect("窗口更新");

        // 工程级导入选项持久化并触发重新导入。
        let options = ImportOptions {
            build_dir: Some(PathBuf::from("out/debug")),
            extra_args: vec!["-G".into(), "Ninja".into()],
            env: Vec::new(),
        };
        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| {
                    state.update_options(&project, options.clone(), cx)
                })
                .expect("保存导入选项");
        });
        cx.run_until_parked();
        assert_eq!(load_import_options(&project), options);
        assert_eq!(
            log.lock().unwrap().last().unwrap().build_dir,
            Some(PathBuf::from("out/debug"))
        );
        cx.read(|cx| {
            assert_eq!(
                import_entity.read(cx).compile_commands(),
                Some(root.join("out/debug/compile_commands.json").as_path())
            );
        });

        // 同一配置目录重开 Application：工程级设置仍在。
        let reopened = Application::new(config)
            .open_folder(&root)
            .expect("重开工程");
        assert_eq!(load_import_options(&reopened), options);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn failed_import_falls_back_to_folder_tree_and_releases_readiness(cx: &mut TestAppContext) {
        let (base, root) = temp_project("failure");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(true);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化");
        });
        cx.run_until_parked();

        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let notifications = project.application().notifications();
        assert!(
            notifications.history().iter().any(|record| {
                record.notification.group.as_str() == keyide_platform::notifications::BUILD_GROUP
                    && record.notification.severity
                        == keyide_platform::notifications::NotificationSeverity::Error
                    && record.notification.content.contains("fake import failed")
            }),
            "构建导入失败应通过错误边界进入通知服务: {:?}",
            notifications.history()
        );
        assert!(project.readiness().is_ready(), "失败后 Readiness 必须释放");
        assert!(
            project
                .services()
                .get::<ProjectModel>()
                .expect("ProjectModel 服务")
                .snapshot()
                .is_empty()
        );
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Failed { system, message }
                    if system == "Fake Import" && message.contains("fake import failed")
            ));
            assert!(state.model().is_empty());
            assert_eq!(state.compile_commands(), None);
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(rows.iter().all(|row| row.module.is_none()));
            assert!(rows.iter().any(|row| row.label == "src"));
            assert!(rows.iter().any(|row| row.label == "README.md"));
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(language.read(cx).compile_commands_dir(), None);
        });

        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("targets-notice", 0usize)).is_some());
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn imported_workspace_model_persists_restores_tree_and_reacts_to_edits(
        cx: &mut TestAppContext,
    ) {
        let (base, root) = temp_project("persist-model");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&plugin])
                .expect("初始化并导入");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let workspace = project.model().workspace();
        assert_eq!(workspace.origin.as_deref(), Some("Fake Import"));
        assert_eq!(
            workspace.artifact(COMPILE_COMMANDS_ARTIFACT_ID),
            Some(root.join("build/compile_commands.json").as_path())
        );
        assert_eq!(workspace.warnings, vec!["fake warning".to_string()]);
        assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
        assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
        assert!(
            workspace
                .snapshot
                .modules
                .iter()
                .any(|module| module.id == "fake_target")
        );

        // 重新打开（此时没有插件检测）：模型应从工程设置恢复，并同步到树与语言运行时。
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[])
                .expect("重开无插件工程");
        });
        cx.run_until_parked();
        let reopened = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("重开工程")
                .clone()
        });
        assert_eq!(reopened.model().snapshot().modules[0].id, "fake_target");
        assert_eq!(
            reopened.model().workspace().origin.as_deref(),
            Some("Fake Import")
        );
        assert_eq!(
            reopened.model().workspace().generated_dirs,
            vec![root.join("build")]
        );
        assert_eq!(
            reopened.model().workspace().excluded_dirs,
            vec![root.join("build")]
        );
        cx.read(|cx| {
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.module.as_deref() == Some("fake_target")),
                "恢复的模型应驱动 Project 树模块行: {rows:?}"
            );
            let import_entity = crate::workspace_session::import(cx).expect("导入状态");
            assert!(matches!(
                import_entity.read(cx).status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            let language = crate::workspace_session::language(cx).expect("语言运行时");
            assert_eq!(
                language.read(cx).compile_commands_dir(),
                Some(root.join("build").as_path())
            );
        });

        // 模型编辑事件应驱动树更新。
        let extra = Module::new(
            "extra",
            "额外模块",
            ModuleKind::Library,
            vec![ContentRoot::new(
                root.join("extra"),
                vec![SourceRoot::main(root.join("extra"))],
            )],
        );
        let model = reopened.model();
        model.add_module(extra).expect("编辑模型添加模块");
        model
            .add_source_root(
                "fake_target",
                &root.join("src"),
                SourceRoot {
                    path: root.join("src/test"),
                    kind: SourceRootKind::Test,
                },
            )
            .expect("编辑源码根");
        cx.run_until_parked();
        cx.read(|cx| {
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter()
                    .any(|row| row.module.as_deref() == Some("extra") && row.label == "额外模块"),
                "模型事件应驱动树新增模块行: {rows:?}"
            );
            let source_roots = reopened
                .model()
                .snapshot()
                .module("fake_target")
                .unwrap()
                .content_roots[0]
                .source_roots
                .clone();
            assert!(
                source_roots
                    .iter()
                    .any(|root| root.kind == SourceRootKind::Test)
            );
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn failed_sync_retry_succeeds_and_targets_shows_diagnostics(cx: &mut TestAppContext) {
        let (base, root) = temp_project("retry");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, log) = fake_plugin(true);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化并导入");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(state.status(), ImportStatus::Failed { .. }));
            assert!(state.can_retry());
            assert!(
                state
                    .diagnostics()
                    .iter()
                    .any(|diag| diag.severity == SyncDiagnosticSeverity::Error)
            );
            assert!(state.generated_dirs().is_empty());
        });

        let window =
            crate::dock::test_harness::open_existing(cx, &[crate::plugin::PanelName("targets")]);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("targets-notice", 0usize)).is_some());
            assert!(
                window.try_find(("target-row", 0usize)).is_some(),
                "失败时应渲染结构化错误诊断行"
            );
        })
        .expect("窗口更新");

        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| state.retry(&project, cx))
                .expect("重试成功");
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            assert!(!state.can_retry());
            assert_eq!(state.diagnostics().len(), 1);
            assert_eq!(state.generated_dirs(), &[root.join("build")]);
            assert_eq!(state.excluded_dirs(), &[root.join("build")]);
            assert_eq!(state.model().modules[0].id, "fake_target");
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .any(|row| row.module.as_deref() == Some("fake_target"))
            );
        });
        let workspace = project.model().workspace();
        assert_eq!(workspace.generated_dirs, vec![root.join("build")]);
        assert_eq!(workspace.excluded_dirs, vec![root.join("build")]);
        assert_eq!(log.lock().unwrap().len(), 2);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn cancelled_sync_maps_to_cancelled_status_and_can_retry(cx: &mut TestAppContext) {
        let (base, root) = temp_project("cancel");
        std::fs::write(root.join("keyide.fake-import"), "1").expect("写检测标记");
        let config = base.join("config");
        let (plugin, _log) = fake_plugin(false);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&plugin]).expect("初始化并导入");
        });
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.update(|cx| {
            let cancelled = import_entity.update(cx, |state, cx| state.cancel(&project, cx));
            assert!(cancelled, "进行中的导入应可取消");
        });
        cx.run_until_parked();
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Cancelled { system, message }
                    if system == "Fake Import" && message.contains("取消")
            ));
            assert!(state.can_retry());
            assert!(state.model().is_empty());
            assert_eq!(state.compile_commands(), None);
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .all(|row| row.module.is_none())
            );
        });
        cx.update(|cx| {
            import_entity
                .update(cx, |state, cx| state.retry(&project, cx))
                .expect("取消后重试");
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Ready { system, .. } if system == "Fake Import"
            ));
            assert_eq!(state.model().modules[0].id, "fake_target");
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn plain_folder_without_external_system_stays_idle(cx: &mut TestAppContext) {
        let (base, root) = temp_project("plain");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("初始化");
        });
        cx.run_until_parked();
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.read(|cx| {
            assert_eq!(import_entity.read(cx).status(), &ImportStatus::Idle);
            assert!(import_entity.read(cx).model().is_empty());
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(rows.iter().any(|row| row.label == "src"));
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn cargo_external_system_imports_workspace_into_project_model(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-p5-cargo-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"cargo_demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("写 Cargo.toml");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::launch_in(
                cx,
                crate::app::Startup::OpenFolder(root.clone()),
                config,
                &[],
            );
        });
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.run_until_parked();
        assert!(!project.is_trusted());
        cx.read(|cx| assert_eq!(import_entity.read(cx).status(), &ImportStatus::Idle));
        assert!(
            project
                .run_manager()
                .configurations()
                .configurations
                .is_empty()
        );

        cx.update(|_| project.set_trusted(true).unwrap());
        let status = wait_for_cargo_terminal_status(cx, &import_entity);
        assert!(
            matches!(status, ImportStatus::Ready { ref system, .. } if system == "Cargo"),
            "Cargo 导入应成功: {status:?}"
        );
        assert!(project.readiness().is_ready());
        let run_entity = cx.update(|cx| crate::workspace_session::run(cx).expect("运行运行时"));
        wait_for_run_configuration(cx, &run_entity);
        let saved_configs = project.run_manager().configurations();
        assert_eq!(saved_configs.configurations.len(), 1);
        assert_eq!(
            saved_configs.configurations[0].id,
            "cargo:cargo_demo:cargo_demo"
        );
        assert_eq!(saved_configs.configurations[0].name, "cargo_demo");
        assert_eq!(
            saved_configs.configurations[0].configuration_type(),
            "cargo"
        );
        assert_eq!(
            saved_configs.configurations[0].option("cargo.bin"),
            Some("cargo_demo")
        );
        assert_eq!(
            saved_configs.active.as_deref(),
            Some("cargo:cargo_demo:cargo_demo")
        );
        cx.read(|cx| {
            let run = run_entity.read(cx);
            assert_eq!(run.configurations(), &saved_configs);
            assert_eq!(
                run.active_configuration().map(|config| config.id.as_str()),
                Some("cargo:cargo_demo:cargo_demo")
            );
            let state = import_entity.read(cx);
            assert!(matches!(
                state.status(),
                ImportStatus::Ready { system, .. } if system == "Cargo"
            ));
            assert!(state.diagnostics().is_empty());
            assert_eq!(state.excluded_dirs(), &[root.join("target")]);
            let module = state
                .model()
                .module("cargo:cargo_demo")
                .expect("Cargo 包映射为模块");
            assert_eq!(module.name, "cargo_demo");
            assert_eq!(module.kind, ModuleKind::Executable);
            assert_eq!(module.content_roots[0].path, root);
            assert!(
                module.content_roots[0]
                    .source_roots
                    .iter()
                    .any(|source| source.path == root.join("src"))
            );
            assert_eq!(project.model().workspace().origin.as_deref(), Some("Cargo"));
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            let rows = tree.read(cx).visible_rows();
            assert!(
                rows.iter().any(|row| {
                    row.module.as_deref() == Some("cargo:cargo_demo") && row.label == "cargo_demo"
                }),
                "Project 树应显示导入的 Cargo 包: {rows:?}"
            );
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn invalid_cargo_manifest_reports_import_diagnostic(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-p5-cargo-invalid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
        std::fs::write(root.join("Cargo.toml"), "[package\nname = \"broken\"\n")
            .expect("写损坏的 Cargo.toml");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("初始化工程");
        });
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        let status = wait_for_cargo_terminal_status(cx, &import_entity);
        assert!(
            matches!(status, ImportStatus::Failed { ref system, .. } if system == "Cargo"),
            "损坏的 Cargo.toml 应让导入失败: {status:?}"
        );
        assert!(project.readiness().is_ready());
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(state.can_retry());
            assert!(state.model().is_empty());
            assert!(
                state.diagnostics().iter().any(|diagnostic| {
                    diagnostic.code == "cargo.failed"
                        && diagnostic.severity == SyncDiagnosticSeverity::Error
                }),
                "失败应带 cargo.failed 结构化诊断: {:?}",
                state.diagnostics()
            );
            let tree = crate::workspace_session::tree(cx).expect("树状态");
            assert!(
                tree.read(cx)
                    .visible_rows()
                    .iter()
                    .all(|row| row.module.is_none()),
                "失败时不得写入伪造的工程模型"
            );
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn creating_cargo_manifest_in_plain_folder_starts_cargo_import(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-p5-cargo-activate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写 main.rs");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("初始化普通文件夹");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        cx.read(|cx| {
            assert_eq!(import_entity.read(cx).status(), &ImportStatus::Idle);
        });
        project
            .vfs()
            .create_file(
                &root.join("Cargo.toml"),
                "[package]\nname = \"cargo_late\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            )
            .expect("创建 Cargo.toml");
        let status = wait_for_cargo_terminal_status(cx, &import_entity);
        assert!(
            matches!(status, ImportStatus::Ready { ref system, .. } if system == "Cargo"),
            "新建 Cargo.toml 后应自动启动 Cargo 导入: {status:?}"
        );
        assert!(project.facets().has_kind("rust"));
        cx.read(|cx| {
            let state = import_entity.read(cx);
            assert!(
                state.model().module("cargo:cargo_late").is_some(),
                "新建 manifest 后应导入模块模型: {:?}",
                state.model()
            );
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[gpui_kit::test]
    fn cargo_target_panel_runs_only_selected_package_and_cancels(cx: &mut TestAppContext) {
        use keyide_ui::api::panels::{PanelName, TargetsPanelService, panel_service};

        let (base, root) = temp_project("cargo-test");
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"good\", \"bad\"]\n",
        )
        .unwrap();
        for (package, source) in [
            ("good", "#[test] fn selected_package_passes() {}"),
            (
                "bad",
                r#"
#[test]
fn selected_package_fails() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::write(root.join("test-started"), "").unwrap();
    panic!("selected package failure");
}
"#,
            ),
        ] {
            let path = root.join(package);
            std::fs::create_dir_all(path.join("src")).unwrap();
            std::fs::write(
                path.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"
                ),
            )
            .unwrap();
            std::fs::write(path.join("src/lib.rs"), source).unwrap();
        }
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, base.join("config"), &[]).unwrap();
        });
        let import = cx.update(|cx| crate::workspace_session::import(cx).unwrap());
        assert!(matches!(
            wait_for_cargo_terminal_status(cx, &import),
            ImportStatus::Ready { system, .. } if system == "Cargo"
        ));
        let build = cx.update(|cx| crate::workspace_session::build(cx).unwrap());
        let targets_window = crate::dock::test_harness::open_existing(cx, &[PanelName("targets")]);
        let build_window = crate::dock::test_harness::open_existing(cx, &[PanelName("build")]);
        let select_target = |cx: &mut TestAppContext, package: &str| {
            let target = format!("cargo:{package}");
            let row = cx.read(|cx| {
                panel_service::<TargetsPanelService>(cx)
                    .unwrap()
                    .snapshot(cx)
                    .rows
                    .iter()
                    .position(|row| row.target.as_deref() == Some(target.as_str()))
                    .expect("Cargo package row")
            });
            cx.update_window(targets_window, |_, window, cx| {
                window.render_frame(cx);
                window.click(("target-row", row), cx);
            })
            .unwrap();
        };
        let run_selected = |cx: &mut TestAppContext| {
            cx.update_window(targets_window, |_, window, cx| {
                window.render_frame(cx);
                window.click("targets-run-tests", cx);
            })
            .unwrap();
        };
        let build_status_label = |cx: &mut TestAppContext, expected: &str| {
            cx.update_window(build_window, |_, window, cx| {
                window.render_frame(cx);
                assert!(
                    window
                        .find(("build-status", 0usize))
                        .label()
                        .unwrap()
                        .contains(expected),
                    "Build panel should show {expected}",
                );
            })
            .unwrap();
        };
        cx.update_window(targets_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("targets-run-tests").is_none());
        })
        .unwrap();

        select_target(cx, "good");
        run_selected(cx);
        assert_eq!(
            wait_for_build_terminal_status(cx, &build),
            BuildStatus::Succeeded
        );
        build_status_label(cx, "测试完成");
        cx.read(|cx| {
            let runtime = build.read(cx);
            assert!(runtime.console().text().contains("selected_package_passes"));
        });
        let started = root.join("bad/test-started");
        assert!(!started.exists(), "the unselected package must not run");

        select_target(cx, "bad");
        run_selected(cx);
        assert_eq!(
            wait_for_build_terminal_status(cx, &build),
            BuildStatus::Failed
        );
        build_status_label(cx, "测试失败");
        cx.read(|cx| {
            let runtime = build.read(cx);
            assert!(
                runtime
                    .console()
                    .text()
                    .contains("selected package failure")
            );
            assert!(!runtime.console().text().contains("selected_package_passes"));
        });
        std::fs::remove_file(&started).expect("the selected test executed");

        // 在无头执行器消费排队的命令前点击取消；实际进程树的终止由 ProcessService 回归覆盖。
        run_selected(cx);
        cx.update_window(build_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .find(("build-status", 0usize))
                    .label()
                    .unwrap()
                    .contains("正在测试")
            );
            window.click("build-cancel", cx);
        })
        .unwrap();
        assert_eq!(
            wait_for_build_terminal_status(cx, &build),
            BuildStatus::Cancelled
        );
        build_status_label(cx, "测试已取消");
        assert!(!started.exists(), "取消后不应启动已排队的测试");
        cx.read(|cx| {
            assert!(build.read(cx).console().text().contains("测试已取消"));
        });
        let _ = std::fs::remove_dir_all(base);
    }

    #[gpui_kit::test]
    fn cargo_test_case_panel_runs_exact_case_and_routes_debug(cx: &mut TestAppContext) {
        use keyide_platform::debugger::DebugAdapterConfig;
        use keyide_ui::api::panels::{TargetsPanelService, panel_service};
        use keyide_ui::api::runtime::debug::{DEBUG_ADAPTER_KEY, DebugStatus};

        let (base, root) = temp_project("cargo-single-test");
        std::fs::create_dir(root.join("tests")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"case_picker\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
             [[test]]\nname = \"custom\"\nharness = false\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            "#[test] fn duplicate() { panic!(\"wrong harness\"); }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("tests/selected.rs"),
            "#[test] #[ignore] fn duplicate() { std::fs::write(\"selected-executed\", \"yes\").unwrap(); }\n\
             #[test] fn duplicate_prefix() { panic!(\"prefix matched\"); }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("tests/custom.rs"),
            "fn main() { std::fs::write(\"custom-executed\", \"no\").unwrap(); }\n",
        )
        .unwrap();

        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, base.join("config"), &[]).unwrap();
        });
        let window_handle: gpui_kit::AnyWindowHandle = cx
            .open_window(
                gpui_kit::size(gpui_kit::px(1384.), gpui_kit::px(992.)),
                |window, cx| {
                    let frame = cx
                        .new(|cx| keyide_ui::api::workbench::ide_frame::Workspace::new(window, cx));
                    gpui_kit::base::Root::new(frame, window, cx)
                },
            )
            .into();
        let (project, import, run, debug) = cx.update(|cx| {
            (
                crate::workspace_runtime::active_project(cx)
                    .unwrap()
                    .clone(),
                crate::workspace_session::import(cx).unwrap(),
                crate::workspace_session::run(cx).unwrap(),
                crate::workspace_session::debug(cx).unwrap(),
            )
        });
        assert!(matches!(
            wait_for_cargo_terminal_status(cx, &import),
            ImportStatus::Ready { system, .. } if system == "Cargo"
        ));
        let snapshot = |cx: &gpui_kit::App| {
            panel_service::<TargetsPanelService>(cx)
                .unwrap()
                .snapshot(cx)
        };
        let package_row = cx.read(|cx| {
            snapshot(cx)
                .rows
                .iter()
                .position(|row| row.target.as_deref() == Some("cargo:case_picker"))
                .unwrap()
        });
        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("run-status", 0usize)).is_none());
            assert!(window.try_find("targets-discover-test-cases").is_none());
            window.click(("target-row", package_row), cx);
            window.render_frame(cx);
            window.click("targets-discover-test-cases", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let selected_case = cx.read(|cx| {
            let tests = snapshot(cx).test_cases.unwrap();
            assert_eq!(
                tests
                    .cases
                    .iter()
                    .filter(|case| case.name == "duplicate")
                    .count(),
                2,
                "同名用例应按目标区分: {:?}",
                tests.message
            );
            tests
                .cases
                .iter()
                .position(|case| case.name == "duplicate" && case.suite == "test:selected")
                .unwrap()
        });
        assert!(
            !root.join("custom-executed").exists(),
            "发现时不得执行自定义 harness"
        );
        let configurations = project.run_manager().configurations();
        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(("target-test-case", selected_case), cx);
            window.render_frame(cx);
            window.click("targets-run-test-case", cx);
        })
        .unwrap();
        let status = wait_for_run_terminal_status(cx, &run);
        assert!(
            matches!(status, RunStatus::Exited { code: Some(0), .. }),
            "{status:?}"
        );
        assert!(
            root.join("selected-executed").is_file(),
            "显式选择的 ignored 用例应运行"
        );
        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window
                    .find(("run-status", 0usize))
                    .label()
                    .unwrap()
                    .contains("退出码 0"),
                "首次运行用例应打开尚未挂载的运行面板"
            );
        })
        .unwrap();
        assert_eq!(
            project.run_manager().configurations(),
            configurations,
            "用例不得覆盖持久化运行配置"
        );

        project
            .settings()
            .save_json(
                DEBUG_ADAPTER_KEY,
                &DebugAdapterConfig::new("keyide-test-case-missing-adapter"),
            )
            .unwrap();
        cx.update(|cx| debug.update(cx, |debug, cx| debug.reload_settings(cx)));
        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("targets-debug-test-case", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                matches!(debug.read(cx).status(), DebugStatus::Failed { message }
                if message.contains("keyide-test-case-missing-adapter")),
                "{:?}",
                debug.read(cx).status()
            );
        });

        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("debug-status", 0usize)).is_some());
        })
        .unwrap();

        cx.update(|_| project.set_trusted(false).unwrap());
        cx.run_until_parked();
        cx.update_window(window_handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("targets-discover-test-cases").is_none());
            assert!(window.try_find("targets-debug-test-case").is_none());
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(base);
    }

    #[gpui_kit::test]
    fn run_configuration_editor_edits_cargo_and_program_configs_and_syncs_targets(
        cx: &mut TestAppContext,
    ) {
        use keyide_ui::api::runtime::run::{
            active_configuration_editor, active_configuration_editor_window,
            open_configuration_editor,
        };

        let (base, root) = temp_project("run-config-editor");
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"alpha\", \"beta\"]\n",
        )
        .unwrap();
        for (package, bins, source) in [
            (
                "alpha",
                &["alpha", "tool"][..],
                "fn main() { println!(\"alpha\"); }\n",
            ),
            ("beta", &["beta"][..], "fn main() { println!(\"beta\"); }\n"),
        ] {
            for bin in bins {
                let dir = root.join(package).join("src/bin");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join(format!("{bin}.rs")), source).unwrap();
            }
            std::fs::write(
                root.join(package).join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"
                ),
            )
            .unwrap();
        }
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, base.join("config"), &[]).unwrap();
        });
        let window_handle: gpui_kit::AnyWindowHandle = cx
            .open_window(
                gpui_kit::size(gpui_kit::px(1384.), gpui_kit::px(992.)),
                |window, cx| {
                    let frame = cx
                        .new(|cx| keyide_ui::api::workbench::ide_frame::Workspace::new(window, cx));
                    gpui_kit::base::Root::new(frame, window, cx)
                },
            )
            .into();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .unwrap()
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("import state"));
        assert!(matches!(
            wait_for_cargo_terminal_status(cx, &import_entity),
            ImportStatus::Ready { system, .. } if system == "Cargo"
        ));
        let run_entity = cx.update(|cx| crate::workspace_session::run(cx).expect("run runtime"));
        wait_for_run_configuration(cx, &run_entity);
        let build_entity =
            cx.update(|cx| crate::workspace_session::build(cx).expect("build runtime"));

        let initial = project.run_manager().configurations();
        assert_eq!(initial.configurations.len(), 3);
        assert_eq!(initial.active.as_deref(), Some("cargo:alpha:alpha"),);
        // Selecting a build target switches between automatic Cargo configurations.
        cx.update(|cx| {
            build_entity
                .update(cx, |build, cx| {
                    build.select_target(&project, Some("cargo:beta"), cx)
                })
                .unwrap();
        });
        cx.run_until_parked();
        assert_eq!(
            project
                .run_manager()
                .active_configuration()
                .map(|config| config.id),
            Some("cargo:beta:beta".into())
        );
        // Explicit user selection clears the auto marker and is no longer overridden.
        cx.update(|cx| {
            run_entity
                .update(cx, |run, cx| {
                    run.activate_configuration(&project, "cargo:alpha:alpha", cx)
                })
                .unwrap();
            build_entity
                .update(cx, |build, cx| {
                    build.select_target(&project, Some("cargo:beta"), cx)
                })
                .unwrap();
        });
        cx.run_until_parked();
        assert_eq!(
            project
                .run_manager()
                .active_configuration()
                .map(|config| config.id),
            Some("cargo:alpha:alpha".into())
        );

        cx.update_window(window_handle, |_, window, cx| {
            assert!(open_configuration_editor(window, cx));
        })
        .unwrap();
        cx.run_until_parked();
        let editor_window = cx
            .update(|cx| active_configuration_editor_window(cx))
            .expect("run configuration editor window");
        let toolchain = keyide_language_pack_rust::available_toolchains()
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        cx.update_window(editor_window, |_, window, cx| {
            let view = active_configuration_editor(cx).expect("editor view");
            let name = view.read(cx).name_input();
            let args = view.read(cx).args_input();
            let env = view.read(cx).env_input();
            let cwd = view.read(cx).cwd_input();
            let toolchain_input = view.read(cx).toolchain_input();
            name.update(cx, |input, cx| input.set_value("Alpha 调试", window, cx));
            args.update(cx, |input, cx| {
                input.set_value("hello world\n--flag value", window, cx)
            });
            env.update(cx, |input, cx| {
                input.set_value("GREETING=hello world\nEMPTY=", window, cx)
            });
            cwd.update(cx, |input, cx| {
                input.set_value(
                    root.join("alpha").to_string_lossy().into_owned(),
                    window,
                    cx,
                )
            });
            toolchain_input.update(cx, |input, cx| {
                input.set_value(toolchain.clone(), window, cx)
            });
            window.render_frame(cx);
            window.click("run-config-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let saved = project.run_manager().configurations();
        let edited = saved
            .find("cargo:alpha:alpha")
            .expect("edited Cargo config");
        assert_eq!(edited.name, "Alpha 调试");
        assert_eq!(edited.type_id, "cargo");
        assert_eq!(edited.args, vec!["hello world", "--flag value"]);
        assert_eq!(
            edited.env,
            vec![
                ("GREETING".to_string(), "hello world".to_string()),
                ("EMPTY".to_string(), String::new())
            ]
        );
        assert_eq!(
            edited.working_directory.as_deref(),
            Some(root.join("alpha").as_path())
        );
        assert!(!edited.options.contains_key("keyide.auto"));
        if toolchain.is_empty() {
            assert_eq!(edited.option("cargo.toolchain"), None);
        } else {
            assert_eq!(edited.option("cargo.toolchain"), Some(toolchain.as_str()));
            let options = load_import_options(&project);
            assert!(
                options
                    .env
                    .contains(&("RUSTUP_TOOLCHAIN".to_string(), toolchain.clone()))
            );
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                cx.run_until_parked();
                let sdk = project.model().snapshot().sdk;
                if sdk.as_ref().and_then(|sdk| sdk.version.as_deref()) == Some(toolchain.as_str()) {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "saving the toolchain must reimport the project SDK: {sdk:?}"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let reopened = Application::new(base.join("config"))
                .open_folder(&root)
                .expect("reopen project");
            let reopened_config = reopened
                .run_manager()
                .configurations()
                .find("cargo:alpha:alpha")
                .cloned()
                .expect("persisted Cargo config");
            assert_eq!(reopened_config, *edited);
        }

        // Create a Program configuration from the editor and round-trip it.
        cx.update_window(editor_window, |_, window, cx| {
            window.render_frame(cx);
            window.click("run-config-new-program", cx);
            window.render_frame(cx);
            let view = active_configuration_editor(cx).expect("editor view");
            let name = view.read(cx).name_input();
            let program = view.read(cx).program_input();
            let args = view.read(cx).args_input();
            let env = view.read(cx).env_input();
            name.update(cx, |input, cx| input.set_value("Echo 程序", window, cx));
            program.update(cx, |input, cx| input.set_value("echo", window, cx));
            args.update(cx, |input, cx| {
                input.set_value("one two\nthree", window, cx)
            });
            env.update(cx, |input, cx| {
                input.set_value("A=1\nB=two words", window, cx)
            });
            window.render_frame(cx);
            window.click("run-config-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let saved = project.run_manager().configurations();
        let program = saved
            .configurations
            .iter()
            .find(|config| config.name == "Echo 程序")
            .expect("created program config");
        assert_eq!(program.type_id, "program");
        assert_eq!(program.program, "echo");
        assert_eq!(program.args, vec!["one two", "three"]);
        assert_eq!(
            program.env,
            vec![
                ("A".to_string(), "1".to_string()),
                ("B".to_string(), "two words".to_string())
            ]
        );
        assert_eq!(project.run_manager().reload().unwrap(), saved);

        // Create a Cargo configuration for another binary in the workspace, activate and delete it.
        cx.update_window(editor_window, |_, window, cx| {
            window.render_frame(cx);
            window.click("run-config-new-cargo", cx);
            window.render_frame(cx);
            let view = active_configuration_editor(cx).expect("editor view");
            let targets = view.read(cx).target_labels();
            let index = targets
                .iter()
                .position(|label| label == "alpha / tool")
                .expect("workspace should expose the second binary in alpha");
            window.render_frame(cx);
            window.click(("run-config-target", index), cx);
            let name = view.read(cx).name_input();
            name.update(cx, |input, cx| input.set_value("Alpha Tool", window, cx));
            window.render_frame(cx);
            window.click("run-config-save", cx);
            window.click("run-config-activate", cx);
            window.click("run-config-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let saved = project.run_manager().configurations();
        let created = saved.find("cargo:run").expect("created Cargo config");
        assert_eq!(created.name, "Alpha Tool");
        assert_eq!(created.configuration_type(), "cargo");
        assert_eq!(created.option("cargo.package"), Some("alpha"));
        assert_eq!(created.option("cargo.bin"), Some("tool"));
        assert!(!created.options.contains_key("keyide.auto"));
        assert_eq!(saved.active.as_deref(), Some("cargo:run"));
        cx.update_window(editor_window, |_, window, cx| {
            window.render_frame(cx);
            window.click("run-config-delete", cx);
            window.click("run-config-save", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let saved = project.run_manager().configurations();
        assert!(saved.find("cargo:run").is_none());
        assert!(saved.find("cargo:alpha:alpha").is_some());
        let _ = std::fs::remove_dir_all(base);
    }

    #[gpui_kit::test]
    fn cargo_build_rebuild_run_and_clean_use_real_cargo_project(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-p5-cargo-build-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"cargo_exec\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("写 Cargo.toml");
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    println!(\"cargo-run-ok\");\n}\n",
        )
        .expect("写 main.rs");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("初始化 Cargo 工程");
        });
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let import_entity =
            cx.update(|cx| crate::workspace_session::import(cx).expect("导入状态实体"));
        let status = wait_for_cargo_terminal_status(cx, &import_entity);
        assert!(
            matches!(status, ImportStatus::Ready { ref system, .. } if system == "Cargo"),
            "Cargo 导入应成功: {status:?}"
        );
        let run_entity = cx.update(|cx| crate::workspace_session::run(cx).expect("运行运行时"));
        wait_for_run_configuration(cx, &run_entity);
        let build_entity = cx.update(|cx| crate::workspace_session::build(cx).expect("构建运行时"));
        cx.update(|cx| {
            build_entity
                .update(cx, |build, cx| {
                    build.select_target(&project, Some("cargo:cargo_exec"), cx)
                })
                .expect("选择 Cargo 目标");
        });

        cx.update(|cx| {
            build_entity
                .update(cx, |build, cx| {
                    build.run_action(&project, BuildAction::Build, cx)
                })
                .expect("启动 Cargo 构建");
        });
        let status = wait_for_build_terminal_status(cx, &build_entity);
        assert_eq!(status, BuildStatus::Succeeded, "Cargo 构建应成功");
        let exe = root
            .join("target")
            .join("debug")
            .join(format!("cargo_exec{}", std::env::consts::EXE_SUFFIX));
        assert!(exe.is_file(), "构建应产出可执行文件: {}", exe.display());
        cx.read(|cx| {
            let text = build_entity.read(cx).console().text();
            assert!(text.contains("构建完成"), "构建控制台应显示完成: {text}");
        });

        cx.update(|cx| {
            build_entity
                .update(cx, |build, cx| {
                    build.run_action(&project, BuildAction::Rebuild, cx)
                })
                .expect("启动 Cargo 重新构建");
        });
        let status = wait_for_build_terminal_status(cx, &build_entity);
        assert_eq!(status, BuildStatus::Succeeded, "Cargo 重新构建应成功");
        cx.read(|cx| {
            let text = build_entity.read(cx).console().text();
            assert!(
                text.contains("clean") && text.contains("build"),
                "重新构建应先清理再构建: {text}"
            );
            assert!(
                text.contains("构建完成"),
                "重新构建控制台应显示完成: {text}"
            );
        });

        cx.update(|cx| {
            run_entity
                .update(cx, |run, cx| run.start_active(cx))
                .expect("启动 Cargo 运行");
        });
        let status = wait_for_run_terminal_status(cx, &run_entity);
        assert!(
            matches!(status, RunStatus::Exited { code: Some(0), .. }),
            "Cargo 运行应正常退出: {status:?}"
        );
        cx.read(|cx| {
            let text = run_entity.read(cx).console().text();
            assert!(
                text.contains("cargo-run-ok"),
                "运行控制台应包含程序输出: {text}"
            );
            assert!(
                text.contains("运行 cargo_exec"),
                "运行控制台应显示配置与命令: {text}"
            );
        });

        cx.update(|cx| {
            build_entity
                .update(cx, |build, cx| {
                    build.run_action(&project, BuildAction::Clean, cx)
                })
                .expect("启动 Cargo 清理");
        });
        let status = wait_for_build_terminal_status(cx, &build_entity);
        assert_eq!(status, BuildStatus::Succeeded, "Cargo 清理应成功");
        assert!(!exe.exists(), "清理后不应保留可执行文件: {}", exe.display());
        let _ = std::fs::remove_dir_all(&base);
    }
}
