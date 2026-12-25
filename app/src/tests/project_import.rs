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
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;
    use keyide_platform::SourceRootKind;
    use keyide_platform::external_system::SyncDiagnosticSeverity;
    use keyide_platform::external_system::{
        self, ExternalProjectSystem, ImportError, ImportOptions, ImportRequest, ImportResult,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::project_model::{
        ContentRoot, Module, ModuleKind, ProjectModel, ProjectModelSnapshot, SourceRoot,
    };
    use keyide_platform::readiness::ReadinessKind;
    use keyide_platform::tasks::CancelToken;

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
}
