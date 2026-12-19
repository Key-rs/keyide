//! 平台测试支持模块（INF-P1.6，`test-support` feature 或平台内部测试启用）。
//!
//! 提供统一的临时工程/设置、内存 VFS、假语言服务/VCS/测试运行器/进程服务、
//! 事件记录器、插件装载 harness、确定性异步夹具与关键路径基准测试。

#[cfg(test)]
mod benchmarks;
mod fakes;
mod fixtures;
#[cfg(test)]
pub(crate) mod gpui_runtime;

pub use fakes::{FakeLanguageService, FakeProcess, FakeProcessService, FakeTestRunner, FakeVcs};
pub use fixtures::{
    Deferred, DeferredFuture, DeferredHandle, EventRecorder, PluginHarness, TempProject,
    TempSettings, assert_extension_contract,
};

/// 平台内存 VFS 别名（支持 `with_file`/`with_dir` 构造助手）。
pub type InMemoryVfs = crate::vfs::MemoryFileSystem;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::{ProcessConfig, ProcessError, ProcessEvent, ProcessExitReason};
    use crate::extensions::{ExtensionArea, ExtensionPoint};
    use crate::language::{
        CompletionItem, CompletionKind, Diagnostic, DiagnosticSeverity, DocumentHighlight,
        FileEdit, Hover, InlayHint, LanguageService, LineColumn, Location, OutlineKind,
        SemanticToken, SemanticTokensLegend, SignatureHelp, SignatureInformation, TextRange,
        WorkspaceEdit, WorkspaceFolder, WorkspaceSymbol,
    };
    use crate::notifications::NotificationService;
    use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
    use crate::settings::{SettingKey, SettingScope};
    use crate::tasks::{CancelToken, GenerationCounter, ProgressReporter, TaskService};
    use crate::test_runner::{TestEvent, TestRunError, TestRunner, TestStatus, TestSuite};
    use crate::vcs::{CommitRequest, FileStatus, VcsProvider};
    use futures::executor::block_on;

    const TEST_POINT: ExtensionPoint<String> =
        ExtensionPoint::new("test.support.point", ExtensionArea::Application);

    struct SupportPlugin;

    impl Plugin for SupportPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("test-support-plugin", "Test Support", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            let service = host.application().settings_service();
            service
                .register(&SettingKey::new(
                    "test.support.enabled",
                    "test-support",
                    SettingScope::Application,
                    false,
                ))
                .expect("注册测试设置");
            host.register_service(NotificationService::new());
            host.register_extension(&TEST_POINT, 1, "contributed".to_string());
        }
    }

    #[test]
    fn temp_project_writes_opens_folder_and_cleans_up_on_drop() {
        let base = {
            let temp = TempProject::new("fixture");
            let path = temp.write("src/main.rs", "fn main() {}\n");
            assert_eq!(temp.read("src/main.rs"), "fn main() {}\n");
            assert!(path.starts_with(temp.root()));
            assert!(temp.exists("src/main.rs"));
            let (application, project) = temp.open_folder().expect("打开临时工程");
            assert_eq!(
                project.root().map(std::path::Path::to_path_buf),
                Some(temp.root().to_path_buf())
            );
            assert_eq!(application.config_dir(), temp.config_dir());
            assert_eq!(project.name(), "project");
            temp.base_dir().to_path_buf()
        };
        assert!(!base.exists(), "TempProject Drop 应清理临时目录");
    }

    #[test]
    fn temp_settings_persists_registered_keys_in_isolated_config() {
        let settings = TempSettings::new("settings");
        let key = SettingKey::new(
            "test.flag",
            "test-support",
            SettingScope::Application,
            false,
        );
        settings.register(&key).expect("注册设置");
        assert!(!settings.service().get(&key).expect("默认值"));
        settings.service().set(&key, true).expect("写入设置");
        assert!(settings.service().get(&key).expect("读设置"));
        assert!(settings.path().join("test.flag.json").exists());
        assert!(settings.path().ends_with("settings"));
    }

    #[test]
    fn deferred_resolves_and_reports_cancellation() {
        let deferred = Deferred::new();
        assert!(deferred.handle.resolve(42));
        assert_eq!(block_on(deferred.future), Some(42));

        let deferred: Deferred<u32> = Deferred::new();
        drop(deferred.handle);
        assert_eq!(block_on(deferred.future), None);
    }

    #[test]
    fn event_recorder_collects_snapshots_and_drains() {
        let recorder = EventRecorder::new();
        recorder.record("a");
        recorder.record_all(["b", "c"]);
        assert_eq!(recorder.len(), 3);
        assert_eq!(recorder.snapshot(), vec!["a", "b", "c"]);
        assert_eq!(recorder.drain(), vec!["a", "b", "c"]);
        assert!(recorder.is_empty());
    }

    #[test]
    fn in_memory_vfs_builds_files_and_directories() {
        let fs = InMemoryVfs::new()
            .with_dir("src/lib")
            .with_file("src/main.rs", "fn main() {}\n")
            .with_file("README.md", "# demo");
        use crate::vfs::VirtualFileSystem as _;
        assert_eq!(
            fs.read_text(std::path::Path::new("src/main.rs"))
                .expect("读文件"),
            "fn main() {}\n"
        );
        assert!(fs.is_dir(std::path::Path::new("src/lib")));
        let entries = fs.read_dir(std::path::Path::new("src")).expect("列目录");
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["lib", "main.rs"]);
    }

    #[test]
    fn plugin_harness_declares_loads_and_projects_contributions() {
        let mut harness = PluginHarness::new("harness");
        harness.declare(&TEST_POINT);
        let report = harness.load(&[&SupportPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(harness.report().map(|report| report.loaded.len()), Some(1));
        assert_extension_contract(&harness, &TEST_POINT, 1);
        assert_eq!(
            harness.contributions(&TEST_POINT)[0].value.as_str(),
            "contributed"
        );
        let project = harness.open_folder().expect("打开工程");
        assert_eq!(project.name(), "project");
        assert!(
            harness
                .application()
                .services()
                .contains::<NotificationService>(),
            "插件注册的服务应可从 Application 服务容器取得"
        );
        assert!(
            harness
                .application()
                .settings_service()
                .is_registered("test.support.enabled")
        );
    }

    #[test]
    fn fake_language_service_covers_neutral_language_contract() {
        let path = std::path::PathBuf::from("src/main.rs");
        let diag = Diagnostic {
            range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2)),
            severity: DiagnosticSeverity::Error,
            message: "bad".to_string(),
            source: Some("fake".to_string()),
            code: Some("E1".to_string()),
        };
        let item = CompletionItem {
            label: "println".to_string(),
            detail: None,
            documentation: None,
            kind: CompletionKind::Function,
            insert_text: "println!".to_string(),
            replace: None,
            sort_text: None,
            filter_text: None,
            data: Some("{\"id\":1}".to_string()),
        };
        let mut edit = WorkspaceEdit::default();
        edit.changes.push(FileEdit {
            path: path.clone(),
            edits: vec![crate::language::TextEdit {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)),
                new_text: "renamed".to_string(),
            }],
        });
        let service = FakeLanguageService::new()
            .with_full_capabilities()
            .with_diagnostic(&path, diag.clone())
            .with_completion(item)
            .with_hover(Hover {
                contents: "hover".to_string(),
                range: None,
            })
            .with_definition(vec![Location {
                path: path.clone(),
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
            }])
            .with_rename_edit(edit.clone())
            .with_document_symbols(vec![crate::language::DocumentSymbol {
                name: "main".to_string(),
                detail: None,
                kind: OutlineKind::Function,
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)),
                selection_range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
                children: Vec::new(),
            }])
            .with_workspace_symbols(vec![WorkspaceSymbol {
                name: "main".to_string(),
                detail: None,
                kind: OutlineKind::Function,
                location: Location {
                    path: path.clone(),
                    range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
                },
            }])
            .with_semantic_tokens(
                SemanticTokensLegend {
                    token_types: vec!["keyword".to_string()],
                    token_modifiers: Vec::new(),
                },
                vec![SemanticToken {
                    range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2)),
                    token_type: "keyword".to_string(),
                    modifiers: Vec::new(),
                }],
            )
            .with_signature_help(SignatureHelp {
                signatures: vec![SignatureInformation {
                    label: "fn main()".to_string(),
                    documentation: None,
                    parameters: Vec::new(),
                }],
                active_signature: Some(0),
                active_parameter: None,
            })
            .with_inlay_hints(vec![InlayHint {
                position: LineColumn::new(0, 0),
                label: ": ()".to_string(),
                kind: None,
                padding_left: false,
                padding_right: false,
                tooltip: None,
            }])
            .with_highlights(vec![DocumentHighlight {
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1)),
                kind: crate::language::DocumentHighlightKind::Read,
            }])
            .with_workspace_folders(vec![WorkspaceFolder::new("root")]);

        assert_eq!(service.capabilities(), service.capabilities_snapshot());
        assert!(service.capabilities().rename && service.capabilities().semantic_tokens);
        let file = path.clone();
        let open = crate::language::DocumentSnapshot::new(file.clone(), "rust", 1, "fn main() {}");
        let changed =
            crate::language::DocumentSnapshot::new(file.clone(), "rust", 2, "fn main() { }");
        service.open_document(open.clone());
        service.change_document(changed.clone());
        service.close_document(&file);
        assert_eq!(service.opened_documents(), vec![open]);
        assert_eq!(service.changed_documents(), vec![changed]);
        assert_eq!(service.closed_paths(), vec![file.clone()]);

        assert_eq!(service.diagnostic_snapshot(&file), vec![diag]);
        assert_eq!(
            block_on(service.document_symbols(&file))
                .expect("symbols")
                .len(),
            1
        );
        assert_eq!(
            block_on(service.workspace_symbols("mai"))
                .expect("workspace symbols")
                .len(),
            1
        );
        assert!(
            block_on(service.workspace_symbols("zzz"))
                .expect("empty")
                .is_empty()
        );
        assert_eq!(
            block_on(service.hover(&file, LineColumn::new(0, 0)))
                .expect("hover")
                .unwrap()
                .contents,
            "hover"
        );
        let items = block_on(service.completion(
            &file,
            LineColumn::new(0, 0),
            crate::language::CompletionContext::default(),
        ))
        .expect("completion");
        assert_eq!(items.len(), 1);
        let resolved = block_on(service.resolve_completion(items[0].clone())).expect("resolve");
        assert_eq!(
            resolved.detail.as_deref(),
            Some("resolved by fake language service")
        );
        assert_eq!(
            block_on(service.definition(&file, LineColumn::new(0, 0)))
                .expect("definition")
                .len(),
            1
        );
        assert_eq!(
            block_on(service.prepare_rename(&file, LineColumn::new(0, 0))).expect("prepare"),
            Some(TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)))
        );
        assert_eq!(
            block_on(service.rename(&file, LineColumn::new(0, 0), "renamed")).expect("rename"),
            edit
        );
        assert_eq!(
            service
                .semantic_tokens_legend()
                .expect("legend")
                .token_types,
            ["keyword"]
        );
        assert_eq!(
            block_on(service.semantic_tokens(&file))
                .expect("tokens")
                .len(),
            1
        );
        assert!(
            block_on(service.signature_help(&file, LineColumn::new(0, 0)))
                .expect("signature")
                .is_some()
        );
        assert_eq!(
            block_on(service.inlay_hints(
                &file,
                TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 1))
            ))
            .expect("hints")
            .len(),
            1
        );
        assert_eq!(service.workspace_folders().len(), 1);
        service.change_workspace_folders(&[WorkspaceFolder::new("other")]);
        assert_eq!(service.workspace_folders()[0].name, "other");
    }

    #[test]
    fn fake_vcs_covers_capability_operations_and_cancellation() {
        let path = std::path::PathBuf::from("a.rs");
        let mut vcs = FakeVcs::new("fake-vcs", "Fake VCS")
            .with_branch(Some("dev"))
            .with_change("a.rs", FileStatus::Modified)
            .with_diff(
                "a.rs",
                "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-old\n+changed\n",
            )
            .with_file_content("a.rs", "HEAD", "old\n");
        vcs = vcs.with_history(vec![crate::vcs::VcsRevision {
            id: "abc".to_string(),
            short_id: "abc".to_string(),
            summary: "init".to_string(),
            message: "init".to_string(),
            author: "A".to_string(),
            email: "a@example.com".to_string(),
            date: "2026-01-01T00:00:00Z".to_string(),
            parents: Vec::new(),
        }]);
        let root = std::path::Path::new("/repo");
        assert_eq!(vcs.id(), "fake-vcs");
        assert_eq!(vcs.display_name(), "Fake VCS");
        assert!(vcs.can_handle(root));
        let cancel = CancelToken::new();
        let status = vcs.status(root, &cancel).expect("status");
        assert_eq!(status.branch.as_deref(), Some("dev"));
        assert_eq!(status.changes.len(), 1);
        assert!(
            vcs.diff(root, &path, &cancel)
                .expect("diff")
                .contains("+changed")
        );
        assert_eq!(
            vcs.file_content(root, &path, "HEAD", &cancel)
                .expect("content"),
            "old\n"
        );
        let request = CommitRequest::new("msg", vec![path.clone()]).amend(true);
        let result = vcs.commit(root, &request, &cancel).expect("commit");
        assert_eq!(result.revision, "fake-revision");
        assert_eq!(vcs.push(root, &cancel).expect("push"), "origin/main");
        vcs.stage(root, std::slice::from_ref(&path), &cancel)
            .expect("stage");
        vcs.unstage(root, std::slice::from_ref(&path), &cancel)
            .expect("unstage");
        vcs.rollback(root, std::slice::from_ref(&path), &cancel)
            .expect("rollback");
        assert!(vcs.staged_changes().is_empty());
        assert_eq!(
            vcs.history(root, None, 10, &cancel).expect("history").len(),
            1
        );
        assert!(
            vcs.annotate(root, &path, &cancel)
                .expect("annotate")
                .is_empty()
        );
        assert!(
            vcs.operations()
                .iter()
                .any(|op| op.contains("commit:msg:amend=true"))
        );
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(
            vcs.status(root, &cancelled),
            Err(crate::vcs::VcsError::Cancelled)
        );

        let failing = FakeVcs::new("bad", "Bad").with_failures();
        assert!(matches!(
            failing.status(root, &CancelToken::new()),
            Err(crate::vcs::VcsError::Failed(_))
        ));
    }

    #[test]
    fn fake_test_runner_emits_tree_results_events_and_progress() {
        let suite = TestSuite::new(
            "suite",
            "Suite",
            vec![
                crate::test_runner::TestCase::new("pass", "passes"),
                crate::test_runner::TestCase::new("fail", "fails"),
            ],
        )
        .with_suites(vec![TestSuite::new(
            "child",
            "Child",
            vec![crate::test_runner::TestCase::new("skip", "skips")],
        )]);
        let runner = FakeTestRunner::new("fake-runner", "Fake Runner", vec![suite.clone()])
            .with_case_status(
                "fail",
                TestStatus::Failed {
                    message: "boom".into(),
                },
            )
            .with_case_status("skip", TestStatus::Skipped);
        let cancel = CancelToken::new();
        let root = std::path::Path::new(".");
        let discovered = runner.discover(root, &cancel).expect("discover");
        assert_eq!(discovered.len(), 1);
        assert_eq!(runner.id(), "fake-runner");
        assert!(runner.capabilities().tree_suites);

        let recorder = EventRecorder::new();
        let sink_recorder = recorder.clone();
        let sink: crate::test_runner::TestEventSink =
            std::sync::Arc::new(move |event: TestEvent| sink_recorder.record(event));
        let progress = ProgressReporter::new();
        let summary = runner
            .run(root, &suite, &cancel, &progress, &sink)
            .expect("run");
        assert_eq!(summary.total, 3);
        assert_eq!(summary.passed, 1);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(progress.snapshot().done, 3);
        assert_eq!(progress.snapshot().total, Some(3));
        let events = recorder.snapshot();
        assert!(
            matches!(events.first(), Some(TestEvent::SuiteStarted { suite_id }) if suite_id == "suite")
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, TestEvent::CaseFinished(_)))
                .count(),
            3
        );
        assert!(matches!(
            events.last(),
            Some(TestEvent::SuiteFinished { .. })
        ));

        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(
            runner.discover(root, &cancelled),
            Err(TestRunError::Cancelled)
        );
        let failing =
            FakeTestRunner::new("bad-runner", "Bad", Vec::new()).with_discover_error("无测试框架");
        assert_eq!(
            failing.discover(root, &cancel),
            Err(TestRunError::Failed("无测试框架".to_string()))
        );
    }

    #[test]
    fn fake_process_service_scripts_outputs_events_and_cancellation() {
        let service = FakeProcessService::new()
            .with_output(Some(3), "out\n", "err\n")
            .with_error(ProcessError::NotFound {
                program: "missing".into(),
            })
            .with_events([
                ProcessEvent::Stdout("line".into()),
                ProcessEvent::Exited {
                    code: Some(0),
                    reason: ProcessExitReason::Exited,
                },
            ]);
        let config = ProcessConfig::new("fake");
        let cancel = CancelToken::new();
        let output = service.run_capture(&config, &cancel).expect("脚本输出");
        assert_eq!(output.code, Some(3));
        assert_eq!(output.stdout, "out\n");
        assert_eq!(output.stderr, "err\n");
        assert!(matches!(
            service.run_capture(&config, &cancel),
            Err(ProcessError::NotFound { .. })
        ));
        assert_eq!(service.calls().len(), 2);

        let (mut process, mut events) = service.spawn(&config, &cancel).expect("spawn 假进程");
        assert!(process.pid() >= 4000);
        assert_eq!(
            block_on(events.next()),
            Some(ProcessEvent::Stdout("line".into()))
        );
        assert_eq!(
            block_on(events.next()),
            Some(ProcessEvent::Exited {
                code: Some(0),
                reason: ProcessExitReason::Exited
            })
        );
        process.stop();
        assert!(process.is_stopped());
        process.kill();
        assert_eq!(process.kill_count(), 1);
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(
            service.run_capture(&config, &cancelled),
            Err(ProcessError::Cancelled)
        );
        assert_eq!(
            service.spawn(&config, &cancelled).err(),
            Some(ProcessError::Cancelled)
        );
    }

    #[test]
    fn generation_counter_plus_deferred_discards_stale_and_honours_cancel() {
        let generations = GenerationCounter::new();
        let first_gen = generations.next();
        let first = Deferred::new();
        let second_gen = generations.next();
        let second = Deferred::new();
        assert!(!generations.is_current(first_gen));
        assert!(generations.is_current(second_gen));
        assert!(second.handle.resolve("fresh"));
        assert!(first.handle.resolve("stale"));
        assert_eq!(block_on(second.future), Some("fresh"));
        assert_eq!(block_on(first.future), Some("stale"));
        // 调用方按 generation 丢弃旧结果：first 结果不会被采纳。
        assert!(!generations.is_current(first_gen));

        let pending: Deferred<&str> = Deferred::new();
        let cancel = CancelToken::new();
        let mut wait = Box::pin(cancel.wait());
        let mut deferred = Box::pin(pending.future);
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        assert!(wait.as_mut().poll(&mut context).is_pending());
        assert!(deferred.as_mut().poll(&mut context).is_pending());
        cancel.cancel();
        assert!(wait.as_mut().poll(&mut context).is_ready());
        // drop handle 取消等待中的 deferred。
        drop(pending.handle);
        assert_eq!(
            deferred.as_mut().poll(&mut context),
            std::task::Poll::Ready(None)
        );

        let _ = ProgressReporter::new();
        let _ = TaskService::new();
    }
}
