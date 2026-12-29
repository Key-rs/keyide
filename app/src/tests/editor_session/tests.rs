use super::*;
use crate::language;
use gpui_kit::component::input::RangeDecorationStyle;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Styled as _, TestAppContext,
    Window, div, px, size,
};
use keyide_platform::Application;
use keyide_platform::language::router::FeatureSource;
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, DocumentHighlightKind, DocumentSnapshot, LanguageService,
    LineColumn, TextRange,
};
use keyide_platform::tasks::CancelToken;
use keyide_ui::api::editor::session::document_highlight_decorations;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "keyide-editor-session-{}-{tag}",
        std::process::id()
    ));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建测试目录");
    root
}

struct Host;
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

fn open_window(cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(crate::app::init);
    cx.open_window(size(px(800.), px(600.)), |_, _| Host).into()
}

#[gpui_kit::test]
fn opening_a_real_file_creates_a_clean_tab_and_saving_round_trips(cx: &mut TestAppContext) {
    let root = temp_root("open-save");
    let path = root.join("demo.txt");
    std::fs::write(&path, "first line\nsecond line\n").expect("写真实文件");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();

    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开文件");
        });
    })
    .expect("窗口更新");
    cx.read(|cx| {
        let session = session.read(cx);
        assert_eq!(session.tabs().len(), 1);
        assert_eq!(session.active_index(), Some(0));
        assert_eq!(session.tabs()[0].name(), "demo.txt");
        assert!(!session.tabs()[0].is_dirty());
        assert_eq!(
            session.tabs()[0].document().text(),
            "first line\nsecond line\n"
        );
    });

    let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
    cx.update_window(window, |_, window, cx| {
        editor.update(cx, |state, cx| state.insert("third line\n", window, cx));
        window.render_frame(cx);
    })
    .expect("窗口更新");
    cx.read(|cx| {
        let session = session.read(cx);
        assert!(session.tabs()[0].is_dirty(), "编辑后 Document 必须变脏");
        assert_eq!(
            session.tabs()[0].document().text(),
            "third line\nfirst line\nsecond line\n"
        );
    });

    let results = cx.update(|cx| session.update(cx, |session, cx| session.save_all(&vfs, cx)));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].as_ref().expect("保存成功"), &path);
    assert_eq!(
        std::fs::read_to_string(&path).expect("读回磁盘"),
        "third line\nfirst line\nsecond line\n"
    );
    cx.read(|cx| assert!(!session.read(cx).tabs()[0].is_dirty()));

    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn restore_merges_deleted_file_draft_and_discard_targets_its_original_tab(cx: &mut TestAppContext) {
    let root = temp_root("restore-draft");
    let ordinary = root.join("ordinary.txt");
    let recovered = root.join("recovered.txt");
    std::fs::write(&ordinary, "ordinary\n").unwrap();
    std::fs::write(&recovered, "original\n").unwrap();
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开工程");
    let documents = project.documents();
    let vfs = project.vfs();
    documents.open(&recovered).expect("打开原文件");
    documents.set_text(&recovered, "draft\n").expect("更新草稿");
    documents.close(&recovered);
    std::fs::remove_file(&recovered).expect("删除草稿的原文件");

    cx.update(crate::app::init);
    let root_view = |window: &mut Window, cx: &mut Context<gpui_kit::component::Root>| {
        let host = cx.new(|_| Host);
        gpui_kit::component::Root::new(host, window, cx)
    };
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), root_view).into();
    let other_window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), root_view).into();
    let (session, other_session) = cx.update(|cx| {
        (
            cx.new(|cx| EditorSession::new_with_project(&project, cx)),
            cx.new(|cx| EditorSession::new_with_project(&project, cx)),
        )
    });
    let mut target = None;
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session.open_file(&ordinary, &vfs, window, cx).unwrap();
            session.clear(cx);
            session.restore_session(window, cx);

            assert_eq!(session.tabs().len(), 2);
            assert_eq!(session.active_tab().unwrap().path(), ordinary.as_path());
            let tab = &session.tabs()[1];
            assert_eq!(tab.path(), recovered.as_path());
            assert!(tab.document().was_recovered());
            assert!(tab.is_dirty());
            assert_eq!(tab.editor().read(cx).value().to_string(), "draft\n");
            session.set_active(1, cx);
            target = session.active_tab_id();
            session.close_tab(0, cx);
        });
    })
    .unwrap();
    let target = target.expect("确认关闭时保存的标签标识");
    cx.update_window(other_window, |_, window, cx| {
        other_session.update(cx, |session, cx| {
            session.open_file(&recovered, &vfs, window, cx).unwrap();
        });
    })
    .unwrap();
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            assert!(session.discard_and_close_tab(target, cx).is_err());
            assert_eq!(session.active_tab_id(), Some(target));
        });
        assert!(documents.recovery_paths().contains(&recovered));

        other_session.update(cx, |session, cx| session.clear(cx));
        assert!(documents.recovery_paths().contains(&recovered));
        assert!(documents.get(&recovered).is_some());

        session.update(cx, |session, cx| {
            session.discard_and_close_tab(target, cx).unwrap();
            assert!(session.tabs().is_empty());
        });
    });
    assert!(!documents.recovery_paths().contains(&recovered));
    assert!(!recovered.exists());
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn editor_area_state_projects_tabs_into_generic_editor_container(cx: &mut TestAppContext) {
    let root = temp_root("editor-area-state");
    let first = root.join("first.txt");
    let second = root.join("second.txt");
    std::fs::write(&first, "first\n").expect("写第一个文件");
    std::fs::write(&second, "second\n").expect("写第二个文件");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();
    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&first, &vfs, window, cx)
                .expect("打开第一个");
            session
                .open_file(&second, &vfs, window, cx)
                .expect("打开第二个");
        });
    })
    .expect("窗口更新");
    cx.read(|cx| {
        let session = session.read(cx);
        let area = session.editor_area_state();
        assert_eq!(area.tabs.len(), 2);
        assert_eq!(area.tabs[1].title, "second.txt");
        assert!(area.tabs[1].active);
        assert!(!area.tabs[0].active);
        assert_eq!(area.windows.len(), 1);
        assert_eq!(area.windows[0].tabs.len(), 2);
        assert_eq!(
            area.active_tab().map(|tab| tab.title.as_str()),
            Some("second.txt")
        );
        let mut container = session.tabbed_container();
        assert_eq!(container.len(), 2);
        assert_eq!(
            container.active_tab().map(|tab| tab.title.as_str()),
            Some("second.txt")
        );
        let first_id = container.tabs[0].id.clone();
        assert!(container.select(&first_id));
        assert_eq!(
            container.active_tab().map(|tab| tab.title.as_str()),
            Some("first.txt")
        );
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn editor_session_shares_project_document_service_and_publishes_unsaved_state(
    cx: &mut TestAppContext,
) {
    let root = temp_root("shared-doc");
    let path = root.join("shared.txt");
    std::fs::write(&path, "shared\n").expect("写文件");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开共享文档");
        });
    })
    .expect("窗口更新");

    let project_handle = project
        .documents()
        .get(&path)
        .expect("工程 DocumentService");
    cx.read(|cx| {
        let handle = session
            .read(cx)
            .documents()
            .and_then(|documents| documents.get(&path))
            .expect("会话 DocumentService");
        assert!(
            Rc::ptr_eq(&project_handle, &handle),
            "会话必须复用工程级共享文档"
        );
    });

    let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
    cx.update_window(window, |_, window, cx| {
        editor.update(cx, |state, cx| state.insert("edit\n", window, cx));
        window.render_frame(cx);
    })
    .expect("编辑");
    assert_eq!(project.documents().unsaved_paths(), vec![path.clone()]);
    assert!(project.documents().has_unsaved_changes());
    let results = cx.update(|cx| session.update(cx, |session, cx| session.save_all(&vfs, cx)));
    assert_eq!(results[0].as_ref().expect("保存成功"), &path);
    assert!(!project.documents().has_unsaved_changes());
    assert_eq!(
        std::fs::read_to_string(&path).expect("磁盘内容"),
        "edit\nshared\n"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn multiple_tabs_keep_independent_documents_and_close_adjusts_active(cx: &mut TestAppContext) {
    let root = temp_root("multi-tabs");
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    std::fs::write(&a, "alpha\n").expect("写 a");
    std::fs::write(&b, "beta\n").expect("写 b");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();

    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session.open_file(&a, &vfs, window, cx).expect("打开 a");
            session.open_file(&b, &vfs, window, cx).expect("打开 b");
            assert_eq!(session.tabs().len(), 2);
            assert_eq!(session.active_index(), Some(1));
            session.open_file(&a, &vfs, window, cx).expect("切回 a");
            assert_eq!(session.tabs().len(), 2);
            assert_eq!(session.active_index(), Some(0));
            session.set_active(1, cx);
            session.close_tab(1, cx);
            assert_eq!(session.tabs().len(), 1);
            assert_eq!(session.active_index(), Some(0));
            session.close_tab(0, cx);
            assert_eq!(session.tabs().len(), 0);
            assert_eq!(session.active_index(), None);
        });
    })
    .expect("窗口更新");
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn diagnostics_land_on_the_editor_and_jump_to_location_opens_the_target_tab(
    cx: &mut TestAppContext,
) {
    let root = temp_root("diagnostics-jump");
    let first = root.join("first.rs");
    let second = root.join("second.rs");
    std::fs::write(&first, "fn first() {}\n").expect("写 first");
    std::fs::write(&second, "fn helper() {\n    let x = 1;\n}\n").expect("写 second");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();

    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&first, &vfs, window, cx)
                .expect("打开 first");
            session.apply_diagnostics(
                &first,
                &[keyide_platform::language::Diagnostic {
                    range: keyide_platform::language::TextRange::new(
                        keyide_platform::language::LineColumn::new(0, 3),
                        keyide_platform::language::LineColumn::new(0, 8),
                    ),
                    severity: keyide_platform::language::DiagnosticSeverity::Warning,
                    message: "unused function".into(),
                    source: Some("fake-lsp".into()),
                    code: Some("dead_code".into()),
                }],
                cx,
            );
            let target = keyide_platform::language::TextRange::new(
                keyide_platform::language::LineColumn::new(0, 3),
                keyide_platform::language::LineColumn::new(0, 9),
            );
            session
                .jump_to_location(&second, Some(target), &vfs, window, cx)
                .expect("跳转并打开 second");
        });
    })
    .expect("窗口更新");

    cx.read(|cx| {
        let session = session.read(cx);
        assert_eq!(session.tabs().len(), 2);
        assert_eq!(session.active_index(), Some(1));
        assert_eq!(session.active_tab().expect("活动标签").name(), "second.rs");
        let selected = session.tabs()[1].editor().read(cx).selected_range();
        let second_text = std::fs::read_to_string(&second).expect("读 second");
        assert_eq!(
            &second_text[selected.start..selected.end],
            "helper",
            "选区应落在目标符号上"
        );
        let diagnostics = session.tabs()[0]
            .editor()
            .read(cx)
            .diagnostics()
            .expect("诊断集存在");
        assert_eq!(
            diagnostics.len(),
            1,
            "诊断应写进 first.rs 标签的 EditorState"
        );
    });
    std::fs::remove_dir_all(root).ok();
}

#[gpui_kit::test]
fn valid_edits_schedule_background_syntax_refresh(cx: &mut TestAppContext) {
    let root = temp_root("async-syntax");
    let path = root.join("main.rs");
    std::fs::write(&path, "fn main() {}\n").expect("写 Rust 文件");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 main.rs");
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    assert!(
        cx.read(|cx| session.read(cx).tabs()[0]
            .syntax_snapshot()
            .outline
            .iter()
            .any(|symbol| symbol.name == "main")),
        "初始快照应由后台解析填充"
    );
    let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
    cx.update_window(window, |_, window, cx| {
        editor.update(cx, |state, cx| {
            state.insert("fn extra() {}\n", window, cx);
            // 连续输入多次：旧版本解析任务应被取消/丢弃，只保留最终版本。
            state.insert("\nfn later() {}\n", window, cx);
        });
    })
    .expect("编辑");
    cx.run_until_parked();
    cx.read(|cx| {
        let snapshot = session.read(cx).tabs()[0].syntax_snapshot();
        assert!(snapshot.outline.iter().any(|symbol| symbol.name == "extra"));
        assert!(snapshot.outline.iter().any(|symbol| symbol.name == "later"));
        assert!(
            session.read(cx).tabs()[0].document().version() >= 2,
            "编辑应推进文档版本"
        );
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn document_events_drive_throttled_language_sync(cx: &mut TestAppContext) {
    use std::sync::Mutex;

    struct RecordingLanguage {
        changes: Arc<Mutex<Vec<DocumentSnapshot>>>,
    }
    impl LanguageService for RecordingLanguage {
        fn change_document(&self, document: DocumentSnapshot) {
            self.changes.lock().expect("changes lock").push(document);
        }
    }

    let root = temp_root("language-sync");
    let path = root.join("note.txt");
    std::fs::write(&path, "one\n").expect("写文件");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开文件");
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();

    let changes = Arc::new(Mutex::new(Vec::new()));
    let service: Arc<dyn LanguageService> = Arc::new(RecordingLanguage {
        changes: Arc::clone(&changes),
    });
    cx.update(|cx| {
        session.update(cx, |session, _cx| {
            assert!(session.attach_language_service_for_test(&path, "fake-lang", service,));
        });
    });
    let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
    cx.update_window(window, |_, window, cx| {
        editor.update(cx, |state, cx| {
            state.insert("a", window, cx);
            state.insert("b", window, cx);
            state.insert("c", window, cx);
        });
    })
    .expect("连续编辑");
    // 先让 Document 事件到达并挂起节流定时器，再推进测试时钟触发最后一次同步。
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();

    let recorded = changes.lock().expect("changes lock").clone();
    assert_eq!(recorded.len(), 1, "节流窗口内多次编辑只应同步一次");
    assert_eq!(recorded[0].language_id, "fake-lang");
    assert_eq!(recorded[0].text, "abcone\n");
    assert!(recorded[0].version >= 2);

    // 外部 DocumentService 变更同样通过统一 Document 事件触发 LSP 同步。
    project
        .documents()
        .set_text(&path, "external\n")
        .expect("外部改写");
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let recorded = changes.lock().expect("changes lock").clone();
    assert_eq!(recorded.len(), 2, "外部文档变更也应触发同步");
    assert_eq!(recorded[1].text, "external\n");
    assert!(recorded[1].version > recorded[0].version);
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn pull_diagnostics_fill_open_editor_when_server_supports_pull(cx: &mut TestAppContext) {
    use std::sync::Mutex;

    struct PullService {
        calls: Arc<Mutex<Vec<PathBuf>>>,
    }
    impl LanguageService for PullService {
        fn capabilities(&self) -> keyide_platform::language::LanguageCapabilities {
            keyide_platform::language::LanguageCapabilities {
                pull_diagnostics: true,
                ..Default::default()
            }
        }

        fn pull_diagnostics(
            &self,
            path: &Path,
        ) -> keyide_platform::language::LanguageFuture<Vec<PlatformDiagnostic>> {
            self.calls.lock().unwrap().push(path.to_path_buf());
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Box::pin(async move {
                Ok(vec![PlatformDiagnostic {
                    range: TextRange::new(
                        keyide_platform::language::LineColumn::new(0, 3),
                        keyide_platform::language::LineColumn::new(0, 8),
                    ),
                    severity: keyide_platform::language::DiagnosticSeverity::Warning,
                    message: format!("pulled from {name}"),
                    source: Some("pull-lsp".into()),
                    code: None,
                }])
            })
        }
    }

    let root = temp_root("pull-diagnostics");
    let path = root.join("main.rs");
    std::fs::write(&path, "fn main() {}\n").expect("写 main.rs");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let calls = Arc::new(Mutex::new(Vec::new()));
    cx.update(|cx| {
        let runtime = crate::workspace_session::language(cx).expect("语言运行时");
        runtime.update(cx, |runtime, _| {
            runtime.install_test_server(
                "rust",
                Arc::new(PullService {
                    calls: Arc::clone(&calls),
                }),
            );
        });
    });
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 main.rs");
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    cx.read(|cx| {
        let diagnostics = session.read(cx).tabs()[0]
            .editor()
            .read(cx)
            .diagnostics()
            .expect("诊断集存在");
        assert_eq!(diagnostics.len(), 1);
        let first = diagnostics.range(0..usize::MAX).next().expect("第一条诊断");
        assert_eq!(first.message.as_ref(), "pulled from main.rs");
    });
    assert_eq!(calls.lock().unwrap().as_slice(), &[path]);
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn pull_diagnostics_are_scheduled_off_the_ui_thread(cx: &mut TestAppContext) {
    use std::sync::Mutex;

    struct DeferredPullService {
        calls: Arc<Mutex<Vec<PathBuf>>>,
    }
    impl LanguageService for DeferredPullService {
        fn capabilities(&self) -> keyide_platform::language::LanguageCapabilities {
            keyide_platform::language::LanguageCapabilities {
                pull_diagnostics: true,
                ..Default::default()
            }
        }

        fn pull_diagnostics(
            &self,
            path: &Path,
        ) -> keyide_platform::language::LanguageFuture<Vec<PlatformDiagnostic>> {
            self.calls.lock().unwrap().push(path.to_path_buf());
            Box::pin(async move {
                Ok(vec![PlatformDiagnostic {
                    range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 4)),
                    severity: keyide_platform::language::DiagnosticSeverity::Warning,
                    message: "deferred pull".into(),
                    source: Some("pull-test".into()),
                    code: None,
                }])
            })
        }
    }

    let root = temp_root("deferred-pull-diagnostics");
    let path = root.join("README.md");
    std::fs::write(&path, "This is an test.\n").expect("写 README.md");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();
    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 README.md");
        });
    })
    .expect("窗口更新");
    let calls = Arc::new(Mutex::new(Vec::new()));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            assert!(session.attach_language_service_for_test(
                &path,
                "markdown",
                Arc::new(DeferredPullService {
                    calls: Arc::clone(&calls),
                }),
            ));
            session.refresh_pulled_diagnostics(&path, cx);
        });
    });
    assert!(
        calls.lock().unwrap().is_empty(),
        "pull_diagnostics 不能在打开/刷新路径的 UI 线程同步执行"
    );
    cx.run_until_parked();
    assert_eq!(calls.lock().unwrap().as_slice(), &[path]);
    cx.read(|cx| {
        let diagnostics = session.read(cx).tabs()[0]
            .editor()
            .read(cx)
            .diagnostics()
            .expect("诊断集存在");
        assert_eq!(diagnostics.len(), 1);
        let first = diagnostics.range(0..usize::MAX).next().expect("第一条诊断");
        assert_eq!(first.message.as_ref(), "deferred pull");
    });
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn document_highlight_decorations_match_read_fill_and_write_frame_tokens() {
    use keyide_platform::language::DocumentHighlight;
    let fill = gpui_kit::hsla(0.6, 0.7, 0.5, 0.4);
    let frame = gpui_kit::hsla(0.6, 0.9, 0.6, 1.0);
    let text = "foo foo\n";
    let highlights = vec![
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 3)),
            kind: DocumentHighlightKind::Read,
        },
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 4), LineColumn::new(0, 7)),
            kind: DocumentHighlightKind::Write,
        },
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 2), LineColumn::new(0, 2)),
            kind: DocumentHighlightKind::Read,
        },
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 99), LineColumn::new(0, 99)),
            kind: DocumentHighlightKind::Write,
        },
    ];
    let decorations = document_highlight_decorations(text, &highlights, fill, frame);
    assert_eq!(decorations.len(), 3, "空范围应被跳过");
    assert_eq!(decorations[0].range(), &(0..3));
    assert_eq!(decorations[0].style(), RangeDecorationStyle::Fill);
    assert_eq!(decorations[0].color(), Some(fill));
    assert_eq!(decorations[1].range(), &(4..7));
    assert_eq!(decorations[1].style(), RangeDecorationStyle::Fill);
    assert_eq!(decorations[1].color(), Some(fill));
    assert_eq!(decorations[2].range(), &(4..7));
    assert_eq!(decorations[2].style(), RangeDecorationStyle::Frame);
    assert_eq!(decorations[2].color(), Some(frame));
}

#[gpui_kit::test]
fn document_highlights_request_on_demand_and_after_edits(cx: &mut TestAppContext) {
    use keyide_platform::language::{DocumentHighlight, LanguageCapabilities, LanguageFuture};
    use std::sync::Mutex;

    struct HighlightService {
        highlights: Arc<Mutex<Vec<DocumentHighlight>>>,
        calls: Arc<Mutex<Vec<LineColumn>>>,
    }
    impl LanguageService for HighlightService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                document_highlights: true,
                ..Default::default()
            }
        }
        fn document_highlights(
            &self,
            _path: &Path,
            position: LineColumn,
        ) -> LanguageFuture<Vec<DocumentHighlight>> {
            self.calls.lock().unwrap().push(position);
            let highlights = self.highlights.lock().unwrap().clone();
            Box::pin(async move { Ok(highlights) })
        }
    }

    let root = temp_root("highlights");
    let path = root.join("main.rs");
    std::fs::write(&path, "fn foo() {}\n").expect("写 main.rs");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    let highlights = Arc::new(Mutex::new(vec![
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 6)),
            kind: DocumentHighlightKind::Write,
        },
        DocumentHighlight {
            range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 2)),
            kind: DocumentHighlightKind::Read,
        },
    ]));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service: Arc<dyn LanguageService> = Arc::new(HighlightService {
        highlights: Arc::clone(&highlights),
        calls: Arc::clone(&calls),
    });
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 main.rs");
            assert!(session.attach_language_service_for_test(&path, "rust", service));
            let editor = session.active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| state.set_selected_range(3..3, cx));
            session.request_document_highlights(cx);
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
    assert_eq!(
        ranges.iter().filter(|range| **range == (3..6)).count(),
        2,
        "Write 高亮同时有填充与描边两层装饰"
    );
    assert!(ranges.contains(&(0..2)));
    assert_eq!(calls.lock().unwrap()[0], LineColumn::new(0, 3));

    // 编辑触发自动刷新（防抖后），空结果清空已有装饰。
    highlights.lock().unwrap().clear();
    cx.update_window(window, |_, window, cx| {
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        editor.update(cx, |state, cx| state.insert("x", window, cx));
    })
    .expect("编辑");
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
    assert!(ranges.is_empty());
    assert!(calls.lock().unwrap().len() >= 2, "编辑后应再次请求高亮");
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn signature_help_requests_on_demand_and_after_edit_debounce(cx: &mut TestAppContext) {
    use keyide_platform::language::{
        LanguageCapabilities, LanguageFuture, ParameterInformation, SignatureHelp,
        SignatureInformation,
    };
    use std::sync::Mutex;

    struct SignatureService {
        help: Arc<Mutex<Option<SignatureHelp>>>,
        calls: Arc<Mutex<usize>>,
    }
    impl LanguageService for SignatureService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                signature_help: true,
                ..Default::default()
            }
        }
        fn signature_help(
            &self,
            _path: &Path,
            _position: LineColumn,
        ) -> LanguageFuture<Option<SignatureHelp>> {
            *self.calls.lock().unwrap() += 1;
            let help = self.help.lock().unwrap().clone();
            Box::pin(async move { Ok(help) })
        }
    }

    let root = temp_root("signature-help");
    let path = root.join("main.rs");
    std::fs::write(&path, "fn main() { add(1, 2); }\n").expect("写 main.rs");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    let help = SignatureHelp {
        signatures: vec![SignatureInformation {
            label: "fn add(left: i32, right: i32) -> i32".into(),
            documentation: Some("两数相加".into()),
            parameters: vec![
                ParameterInformation {
                    label: "left: i32".into(),
                    documentation: None,
                },
                ParameterInformation {
                    label: "right: i32".into(),
                    documentation: None,
                },
            ],
        }],
        active_signature: Some(0),
        active_parameter: Some(1),
    };
    let shared = Arc::new(Mutex::new(Some(help.clone())));
    let calls = Arc::new(Mutex::new(0usize));
    let service: Arc<dyn LanguageService> = Arc::new(SignatureService {
        help: Arc::clone(&shared),
        calls: Arc::clone(&calls),
    });
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 main.rs");
            assert!(session.attach_language_service_for_test(&path, "rust", service));
            let editor = session.active_tab().unwrap().editor().clone();
            let offset = "fn main() { add(1, ".len();
            editor.update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
            session.request_signature_help(cx);
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    cx.read(|cx| {
        let view = session.read(cx).signature_help_view().expect("签名帮助");
        assert_eq!(view.help, help);
        assert_eq!(*calls.lock().unwrap(), 1);
    });

    // 输入变化经过防抖后再请求；服务器返回 None 时收起。
    *shared.lock().unwrap() = None;
    cx.update_window(window, |_, window, cx| {
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        editor.update(cx, |state, cx| state.insert("3", window, cx));
    })
    .expect("编辑");
    cx.executor().advance_clock(Duration::from_millis(120));
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(
            session.read(cx).signature_help_view().is_none(),
            "返回 None 后参数弹层应收起"
        );
        assert!(*calls.lock().unwrap() >= 2);
    });

    // 再次返回签名后编辑触发弹层重新出现，hide 显式收起。
    *shared.lock().unwrap() = Some(help);
    cx.update_window(window, |_, window, cx| {
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        editor.update(cx, |state, cx| state.insert("4", window, cx));
    })
    .expect("编辑");
    cx.executor().advance_clock(Duration::from_millis(120));
    cx.run_until_parked();
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            assert!(session.signature_help_view().is_some());
            session.hide_signature_help(cx);
            assert!(session.signature_help_view().is_none());
        });
    });
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn rename_prompt_validates_and_applies_cross_file_workspace_edit(cx: &mut TestAppContext) {
    use keyide_platform::language::{
        FileEdit, LanguageCapabilities, LanguageFuture, TextEdit, WorkspaceEdit,
    };
    use std::sync::Mutex;
    use std::task::{Poll, Waker};

    struct RenameService {
        reply: Arc<Mutex<(bool, Option<Waker>)>>,
        prepare_range: TextRange,
        edit: WorkspaceEdit,
        prepare_calls: Arc<Mutex<Vec<(PathBuf, LineColumn)>>>,
        rename_calls: Arc<Mutex<Vec<(PathBuf, LineColumn, String)>>>,
        changes: Arc<Mutex<Vec<DocumentSnapshot>>>,
    }
    impl LanguageService for RenameService {
        fn capabilities(&self) -> LanguageCapabilities {
            LanguageCapabilities {
                rename: true,
                rename_prepare: true,
                ..Default::default()
            }
        }
        fn change_document(&self, document: DocumentSnapshot) {
            self.changes.lock().unwrap().push(document);
        }
        fn prepare_rename(
            &self,
            path: &Path,
            position: LineColumn,
        ) -> LanguageFuture<Option<TextRange>> {
            self.prepare_calls
                .lock()
                .unwrap()
                .push((path.to_path_buf(), position));
            let range = self.prepare_range;
            Box::pin(async move { Ok(Some(range)) })
        }
        fn rename(
            &self,
            path: &Path,
            position: LineColumn,
            new_name: &str,
        ) -> LanguageFuture<WorkspaceEdit> {
            self.rename_calls.lock().unwrap().push((
                path.to_path_buf(),
                position,
                new_name.to_string(),
            ));
            let mut edit = self.edit.clone();
            let changes = self.changes.lock().unwrap();
            for file in &mut edit.changes {
                file.version = changes
                    .iter()
                    .rev()
                    .find(|snapshot| snapshot.path == file.path)
                    .map(|snapshot| snapshot.version);
            }
            let reply = self.reply.clone();
            Box::pin(std::future::poll_fn(move |cx| {
                let mut reply = reply.lock().unwrap();
                if reply.0 {
                    Poll::Ready(Ok(edit.clone()))
                } else {
                    reply.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }))
        }
    }

    let root = temp_root("rename");
    let a = root.join("a.rs");
    let b = root.join("b.rs");
    let c = root.join("c.rs");
    let a_text = "fn old_name() {}\nfn main() { old_name(); }\n";
    let b_text = "fn old_name() {}\n";
    let c_text = "fn old_name() {}\n";
    std::fs::write(&a, a_text).expect("写 a");
    std::fs::write(&b, b_text).expect("写 b");
    std::fs::write(&c, c_text).expect("写 c");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let sibling_window: AnyWindowHandle =
        cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx
        .update_window(window, |_, _, cx| {
            cx.new(|cx| EditorSession::new_with_project(&project, cx))
        })
        .unwrap();
    let sibling = cx
        .update_window(sibling_window, |_, _, cx| {
            cx.new(|cx| EditorSession::new_with_project(&project, cx))
        })
        .unwrap();
    cx.update_window(sibling_window, |_, window, cx| {
        sibling.update(cx, |session, cx| {
            session.open_file(&a, &vfs, window, cx).expect("打开共享 a");
            session.open_file(&b, &vfs, window, cx).expect("打开共享 b");
        });
    })
    .expect("打开兄弟窗口标签");
    let old_first = a_text.find("old_name").unwrap();
    let old_second = a_text.rfind("old_name").unwrap();
    let b_old = b_text.find("old_name").unwrap();
    let c_old = c_text.find("old_name").unwrap();
    let edit = WorkspaceEdit {
        changes: vec![
            FileEdit::new(
                a.clone(),
                vec![
                    TextEdit {
                        range: TextRange::new(
                            language::byte_offset_to_line_column(a_text, old_first),
                            language::byte_offset_to_line_column(a_text, old_first + 8),
                        ),
                        new_text: "renamed".into(),
                    },
                    TextEdit {
                        range: TextRange::new(
                            language::byte_offset_to_line_column(a_text, old_second),
                            language::byte_offset_to_line_column(a_text, old_second + 8),
                        ),
                        new_text: "renamed".into(),
                    },
                ],
            ),
            FileEdit::new(
                b.clone(),
                vec![TextEdit {
                    range: TextRange::new(
                        language::byte_offset_to_line_column(b_text, b_old),
                        language::byte_offset_to_line_column(b_text, b_old + 8),
                    ),
                    new_text: "renamed".into(),
                }],
            ),
            FileEdit::new(
                c.clone(),
                vec![TextEdit {
                    range: TextRange::new(
                        language::byte_offset_to_line_column(c_text, c_old),
                        language::byte_offset_to_line_column(c_text, c_old + 8),
                    ),
                    new_text: "renamed".into(),
                }],
            ),
        ],
    };
    let reply = Arc::new(Mutex::new((false, None)));
    let prepare_calls = Arc::new(Mutex::new(Vec::new()));
    let rename_calls = Arc::new(Mutex::new(Vec::new()));
    let changes = Arc::new(Mutex::new(Vec::new()));
    let service: Arc<dyn LanguageService> = Arc::new(RenameService {
        reply: reply.clone(),
        prepare_range: TextRange::new(
            language::byte_offset_to_line_column(a_text, old_first),
            language::byte_offset_to_line_column(a_text, old_first + 8),
        ),
        edit,
        prepare_calls: Arc::clone(&prepare_calls),
        rename_calls: Arc::clone(&rename_calls),
        changes: Arc::clone(&changes),
    });
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session.open_file(&a, &vfs, window, cx).expect("打开 a");
            session.open_file(&b, &vfs, window, cx).expect("打开 b");
            // 回到 a 并在符号上放置光标。
            let a_index = session.open_index(&a).expect("a 标签");
            session.set_active(a_index, cx);
            let editor = session.active_tab().unwrap().editor().clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(old_first..old_first, cx)
            });
        });
    })
    .expect("打开重命名的主窗口");
    cx.update_window(sibling_window, |_, window, cx| {
        sibling.update(cx, |session, cx| {
            assert!(session.attach_language_service_for_test(&b, "rust", service.clone()));
            let editor = session.tabs()[session.open_index(&a).unwrap()]
                .editor()
                .clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(a_text.len()..a_text.len(), cx);
                state.insert("// source edit\n", window, cx);
            });
        });
    })
    .expect("兄弟窗口修改源文件");
    let a_before = "fn old_name() {}\nfn main() { old_name(); }\n// source edit\n";
    // Let the sibling's queued input reach the shared document before preparing the rename.
    // The stale reply below instead changes a target deliberately while the request is pending.
    cx.run_until_parked();
    assert_eq!(
        project.documents().get(&a).unwrap().borrow().text(),
        a_before
    );
    let source_version = project.documents().get(&a).unwrap().borrow().version();
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            let tab = session.active_tab().unwrap();
            assert_eq!(tab.path(), a);
            assert_eq!(tab.editor().read(cx).value().as_ref(), a_before);
            let editor = tab.editor().clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(old_first..old_first, cx)
            });
            assert!(session.attach_language_service_for_test(&a, "rust", service.clone()));
            assert!(session.begin_rename(window, cx));
        });
    })
    .expect("开始重命名");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("刷新窗口任务");
    cx.run_until_parked();
    assert_eq!(
        prepare_calls.lock().unwrap().len(),
        1,
        "准备请求应由已绑定的语言服务接收"
    );
    assert_eq!(
        project.documents().get(&a).unwrap().borrow().version(),
        source_version
    );
    let prompt = cx
        .update_window(window, |_, _, cx| {
            let prompt = session.read(cx).rename_prompt_view().expect("重命名弹层");
            assert_eq!(prompt.original_name, "old_name");
            assert_eq!(prompt.input.read(cx).value().as_ref(), "old_name");
            assert_eq!(prompt.source, FeatureSource::Lsp);
            prompt
        })
        .unwrap();

    // 空名称校验保留弹层并显示错误。
    cx.update_window(window, |_, window, cx| {
        prompt
            .input
            .update(cx, |input, cx| input.set_value("   ", window, cx));
        session.update(cx, |session, cx| session.confirm_rename(window, cx));
    })
    .expect("空名校验");
    cx.read(|cx| {
        let prompt = session.read(cx).rename_prompt_view().expect("弹层仍在");
        assert_eq!(prompt.error.as_deref(), Some("新名称不能为空"));
    });

    // Hold the first response while a target changes in the sibling window.
    cx.update_window(window, |_, window, cx| {
        prompt
            .input
            .update(cx, |input, cx| input.set_value("renamed", window, cx));
        session.update(cx, |session, cx| session.confirm_rename(window, cx));
    })
    .expect("确认重命名");
    cx.run_until_parked();
    assert_eq!(rename_calls.lock().unwrap().len(), 1);
    {
        let changes = changes.lock().unwrap();
        assert!(
            changes
                .iter()
                .any(|snapshot| snapshot.path == a && snapshot.text == a_before)
        );
        assert!(
            changes
                .iter()
                .any(|snapshot| snapshot.path == b && snapshot.text == b_text)
        );
    }
    let sibling_b = cx.read(|cx| {
        let sibling = sibling.read(cx);
        sibling.tabs()[sibling.open_index(&b).unwrap()]
            .editor()
            .clone()
    });
    cx.update_window(sibling_window, |_, window, cx| {
        sibling_b.update(cx, |state, cx| {
            state.set_selected_range(b_text.len()..b_text.len(), cx);
            state.insert("// newer\n", window, cx);
        });
    })
    .expect("编辑兄弟窗口中的目标");
    let wake = {
        let mut reply = reply.lock().unwrap();
        reply.0 = true;
        reply.1.take().expect("请求正在等待响应")
    };
    wake.wake();
    cx.run_until_parked();
    let b_newer = "fn old_name() {}\n// newer\n";
    cx.read(|cx| {
        let session = session.read(cx);
        let prompt = session
            .rename_prompt_view()
            .expect("拒绝过期编辑并保留弹层");
        assert!(!prompt.pending);
        assert!(prompt.error.is_some());
        assert_eq!(
            session.tabs()[session.open_index(&a).unwrap()].text(),
            a_before
        );
        let tab = &session.tabs()[session.open_index(&b).unwrap()];
        assert_eq!(tab.text(), b_newer);
        assert_eq!(tab.editor().read(cx).value().as_ref(), b_newer);
    });
    assert_eq!(std::fs::read_to_string(&c).unwrap(), c_text);
    assert!(!project.documents().has_workspace_edit_to_undo());

    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| session.confirm_rename(window, cx));
    })
    .expect("用最新版本重试");
    cx.run_until_parked();
    assert!(
        changes
            .lock()
            .unwrap()
            .iter()
            .any(|snapshot| snapshot.path == b && snapshot.text == b_newer),
        "重试前也要将兄弟窗口的最新内容同步到重命名服务"
    );
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("刷新窗口任务");
    // 文档变更触发 120ms 节流后的增量 didChange 同步。
    cx.executor().advance_clock(Duration::from_millis(180));
    cx.run_until_parked();
    cx.read(|cx| {
        let session = session.read(cx);
        assert!(session.rename_prompt_view().is_none());
        assert_eq!(
            session
                .tabs()
                .iter()
                .find(|tab| tab.path() == a)
                .unwrap()
                .text(),
            "fn renamed() {}\nfn main() { renamed(); }\n// source edit\n"
        );
        assert_eq!(
            session
                .tabs()
                .iter()
                .find(|tab| tab.path() == b)
                .unwrap()
                .text(),
            "fn renamed() {}\n// newer\n"
        );
        assert!(
            session.tabs().iter().all(|tab| tab.path() != c),
            "未打开的 c.rs 不应被自动加标签"
        );
        let calls = rename_calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].0, a);
        assert_eq!(calls[1].2, "renamed");
    });
    assert_eq!(
        std::fs::read_to_string(&c).expect("读回未打开的 c.rs"),
        "fn renamed() {}\n",
        "未打开文件应直接经 VFS 落盘"
    );
    assert!(
        changes
            .lock()
            .unwrap()
            .iter()
            .any(|snapshot| snapshot.path == a && snapshot.text.contains("renamed")),
        "跨文件编辑后 Document 变更应触发 LSP change_document 同步"
    );
    // 光标应映射到重命名后的标识符末尾附近，而不是被重置到 0。
    cx.update_window(window, |_, _, cx| {
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        let caret = editor.read(cx).selected_range().start;
        assert!(caret > 0, "重命名后光标应保留在符号位置");
    })
    .expect("读取光标");
    cx.read(|cx| {
        assert_eq!(
            sibling_b.read(cx).value().as_ref(),
            "fn renamed() {}\n// newer\n"
        );
    });
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            assert_eq!(session.undo_workspace_edit(window, cx).unwrap(), 3);
        });
    })
    .expect("撤销多文件编辑");
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(sibling_b.read(cx).value().as_ref(), b_newer);
        for entity in [&session, &sibling] {
            let session = entity.read(cx);
            let tab = &session.tabs()[session.open_index(&a).unwrap()];
            assert_eq!(tab.editor().read(cx).value().as_ref(), a_before);
            assert_eq!(tab.text(), a_before);
        }
    });
    assert_eq!(std::fs::read_to_string(&c).unwrap(), c_text);
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn opening_a_non_text_or_missing_file_reports_an_error_and_adds_no_tab(cx: &mut TestAppContext) {
    let root = temp_root("errors");
    let binary = root.join("data.bin");
    std::fs::write(&binary, [0u8, 1, 2, 0]).expect("写二进制");
    let app = Application::new(root.join("config"));
    let project = app.open_folder(&root).expect("打开文件夹");
    let vfs = project.vfs().clone();

    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            assert!(session.open_file(&binary, &vfs, window, cx).is_err());
            assert!(
                session
                    .open_file(&root.join("missing.txt"), &vfs, window, cx)
                    .is_err()
            );
            assert!(session.tabs().is_empty());
        });
    })
    .expect("窗口更新");
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn psi_rename_fallback_edits_open_and_workspace_files_without_lsp(cx: &mut TestAppContext) {
    let root = temp_root("psi-rename");
    let src = root.join("src");
    std::fs::create_dir_all(&src).expect("建 src");
    let lib = src.join("lib.rs");
    let main = src.join("main.rs");
    let lib_src = "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n";
    let main_src = "fn main() {\n    let value = helper(1);\n}\n";
    std::fs::write(&lib, lib_src).expect("写 lib.rs");
    std::fs::write(&main, main_src).expect("写 main.rs");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    assert!(project.index().update_file_text(&lib, lib_src));
    assert!(project.index().update_file_text(&main, main_src));
    assert_eq!(
        project.psi().lookup_stubs("helper", "rust").len(),
        1,
        "索引构建应填充 PSI stub 索引"
    );
    let helper_probe = main_src.find("helper").expect("helper probe");
    assert!(
        project
            .psi()
            .prepare_rename_at(&main, "rust", main_src, helper_probe, &CancelToken::new())
            .expect("prepare_rename_at 应成功")
            .is_some(),
        "PSI 应能在 helper 处预备重命名"
    );
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx
        .update_window(window, |_, _, cx| cx.new(EditorSession::new))
        .expect("在窗口中创建会话");
    let helper_offset = main_src.find("helper").expect("helper 偏移");

    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            assert_eq!(
                session
                    .psi_service()
                    .map(|psi| psi.lookup_stubs("helper", "rust").len()),
                Some(1),
                "会话 PSI 服务应与工程共享 Stub 索引"
            );
            session
                .open_file(&main, &vfs, window, cx)
                .expect("打开 main.rs");
            let editor = session.active_tab().expect("活动标签").editor().clone();
            assert!(
                editor.read(cx).lsp().definition_provider.is_some(),
                "无 LSP 时也应安装 PSI 定义跳转 provider"
            );
            editor.update(cx, |state, cx| {
                state.set_selected_range(helper_offset..helper_offset + 6, cx);
            });
            assert!(session.begin_rename(window, cx));
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("刷新窗口");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        let view = session
            .read(cx)
            .rename_prompt_view()
            .expect("PSI 重命名弹层");
        assert_eq!(view.original_name, "helper");
        assert_eq!(view.source, FeatureSource::Psi);
        let input = view.input.clone();
        input.update(cx, |input, cx| input.set_value("renamed", window, cx));
        session.update(cx, |session, cx| session.confirm_rename(window, cx));
    })
    .expect("确认重命名");
    cx.run_until_parked();

    cx.read(|cx| {
        assert!(
            session.read(cx).rename_prompt_view().is_none(),
            "PSI 重命名后弹层应关闭"
        );
        let tab = session.read(cx).active_tab().expect("活动标签");
        assert!(tab.text().contains("renamed(1)"), "{}", tab.text());
        assert!(!tab.text().contains("helper"));
        assert!(tab.is_dirty());
    });
    let disk_lib = std::fs::read_to_string(&lib).expect("读回 lib.rs");
    assert!(disk_lib.contains("pub fn renamed("), "{disk_lib}");
    assert!(!disk_lib.contains("helper"));
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn psi_highlight_usages_fallback_when_lsp_unavailable(cx: &mut TestAppContext) {
    let root = temp_root("psi-highlight");
    let path = root.join("main.rs");
    let source = "fn helper() {}\nfn main() {\n    helper();\n}\n";
    std::fs::write(&path, source).expect("写 main.rs");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window = open_window(cx);
    let session = cx.update(|cx| cx.new(EditorSession::new));
    let declaration_offset = source.find("helper").expect("声明偏移");
    let call_offset = source.rfind("helper").expect("调用偏移");
    cx.update_window(window, |_, window, cx| {
        session.update(cx, |session, cx| {
            session
                .open_file(&path, &vfs, window, cx)
                .expect("打开 main.rs");
            let editor = session.active_tab().expect("活动标签").editor().clone();
            editor.update(cx, |state, cx| {
                state.set_selected_range(call_offset..call_offset + 6, cx);
            });
            session.request_document_highlights(cx);
        });
    })
    .expect("窗口更新");
    cx.run_until_parked();
    let ranges = cx.read(|cx| session.read(cx).document_highlight_ranges(&path, cx));
    assert!(
        ranges
            .iter()
            .any(|range| range.start == declaration_offset && range.end == declaration_offset + 6),
        "PSI 引用回退应包含声明高亮: {ranges:?}"
    );
    assert!(
        ranges
            .iter()
            .any(|range| range.start == call_offset && range.end == call_offset + 6),
        "PSI 引用回退应包含调用高亮: {ranges:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[gpui_kit::test]
fn psi_syntax_diagnostics_merge_with_lsp_and_survive_lsp_clear(cx: &mut TestAppContext) {
    use keyide_platform::language::{Diagnostic as PlatformDiagnostic, DiagnosticSeverity};

    let root = temp_root("psi-diagnostics-merge");
    let path = root.join("main.rs");
    let source = "fn main( {\n    let x = 1;\n}\n// line four\n// line five\n// line six\n";
    std::fs::write(&path, source).expect("写 broken Rust");
    let config = root.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let vfs = project.vfs().clone();
    let window: AnyWindowHandle = cx.open_window(size(px(800.), px(600.)), |_, _| Host).into();
    let session = cx
        .update_window(window, |_, window, cx| {
            let session = cx.new(EditorSession::new);
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开 broken main.rs");
            });
            session
        })
        .expect("窗口更新");
    cx.run_until_parked();

    let psi_diags = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
    assert!(!psi_diags.is_empty(), "PSI 语法错误应即时可见");
    assert!(
        psi_diags
            .iter()
            .all(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi"))
    );
    cx.read(|cx| {
        let editor_diags = session.read(cx).tabs()[0]
            .editor()
            .read(cx)
            .diagnostics()
            .expect("编辑器诊断集");
        assert_eq!(editor_diags.len(), psi_diags.len());
    });

    let colliding_range = psi_diags[0].range;
    let mut extra_range =
        keyide_platform::language::TextRange::new(LineColumn::new(1, 0), LineColumn::new(1, 1));
    for line in (1..source.lines().count() as u32).rev() {
        let candidate = keyide_platform::language::TextRange::new(
            LineColumn::new(line, 0),
            LineColumn::new(line, 1),
        );
        if !psi_diags
            .iter()
            .any(|diagnostic| diagnostic.range == candidate)
        {
            extra_range = candidate;
            break;
        }
    }
    let lsp = vec![
        PlatformDiagnostic {
            range: colliding_range,
            severity: DiagnosticSeverity::Error,
            message: "lsp duplicate".into(),
            source: Some("rust-analyzer".into()),
            code: Some("E0001".into()),
        },
        PlatformDiagnostic {
            range: extra_range,
            severity: DiagnosticSeverity::Warning,
            message: "lsp extra".into(),
            source: Some("rust-analyzer".into()),
            code: None,
        },
    ];
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.apply_diagnostics(&path, &lsp, cx);
        });
    });
    cx.run_until_parked();
    let merged = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
    assert_eq!(
        merged.len(),
        psi_diags.len() + 1,
        "同范围 PSI 诊断被 LSP 覆盖且保留 LSP 额外诊断: {merged:?}"
    );
    assert!(
        !merged
            .iter()
            .any(|diagnostic| diagnostic.range == colliding_range
                && diagnostic.source.as_deref() == Some("keyide.psi"))
    );
    assert!(merged.iter().any(|diagnostic| {
        diagnostic.message == "lsp duplicate"
            && diagnostic.source.as_deref() == Some("rust-analyzer")
    }));
    assert!(merged.iter().any(|diagnostic| {
        diagnostic.message == "lsp extra" && diagnostic.source.as_deref() == Some("rust-analyzer")
    }));
    cx.read(|cx| {
        assert_eq!(session.read(cx).all_diagnostics().len(), merged.len());
        let editor_diags = session.read(cx).tabs()[0]
            .editor()
            .read(cx)
            .diagnostics()
            .expect("编辑器诊断集");
        assert_eq!(editor_diags.len(), merged.len());
    });

    // LSP 清空诊断后，PSI 语法诊断立即恢复可见。
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.apply_diagnostics(&path, &[], cx);
        });
    });
    cx.run_until_parked();
    let restored = cx.read(|cx| session.read(cx).diagnostics_for_path(&path));
    assert_eq!(restored, psi_diags, "LSP 清空不应丢失 PSI 诊断");
    std::fs::remove_dir_all(&root).ok();
}
