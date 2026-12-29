use crate::dock::test_harness::open_existing;
use crate::plugin::PanelName;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::language::{
    LanguageCapabilities, LanguageFuture, LanguageService, LineColumn, Location, TextRange,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const USAGES_ID: &str = "editor-code-vision-usages";
const AUTHOR_ID: &str = "editor-code-vision-author";
const RESULTS_ID: &str = "editor-code-vision-results";

fn temp_project(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!(
        "keyide-editor-code-vision-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let project = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&project).expect("建测试工程");
    std::fs::create_dir_all(&config).expect("建测试配置");
    (base, project, config)
}

fn open_editor_panel(cx: &mut TestAppContext, project: &Path, config: &Path) {
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, project, config.to_path_buf(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
}

struct ReferenceService {
    calls: Arc<Mutex<Vec<LineColumn>>>,
    locations: Vec<Location>,
    declaration: LineColumn,
}

impl LanguageService for ReferenceService {
    fn capabilities(&self) -> LanguageCapabilities {
        LanguageCapabilities {
            references: true,
            ..Default::default()
        }
    }

    fn references(
        &self,
        _path: &Path,
        position: LineColumn,
        _include_declaration: bool,
    ) -> LanguageFuture<Vec<Location>> {
        self.calls.lock().unwrap().push(position);
        let locations = if position == self.declaration {
            self.locations.clone()
        } else {
            Vec::new()
        };
        Box::pin(async move { Ok(locations) })
    }
}

fn open_file(cx: &mut TestAppContext, handle: gpui_kit::AnyWindowHandle, file: &Path) {
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        let vfs = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .vfs()
            .clone();
        session.update(cx, |session, cx| {
            session
                .open_file(file, &vfs, window, cx)
                .expect("打开 Rust 文件");
        });
        window.render_frame(cx);
    })
    .expect("打开文件窗口更新");
}

fn render(cx: &mut TestAppContext, handle: gpui_kit::AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("渲染窗口");
}

#[gpui_kit::test]
fn code_vision_shows_real_lsp_usage_counts_and_navigates_results(cx: &mut TestAppContext) {
    let (base, project, config) = temp_project("usages");
    let file = project.join("main.rs");
    let source = "fn helper() {\n    let a = 1;\n}\nfn main() {\n    helper();\n    helper();\n}\n";
    std::fs::write(&file, source).expect("写 Rust 文件");
    open_editor_panel(cx, &project, &config);
    let handle = open_existing(cx, &[PanelName("editor")]);

    let calls = Arc::new(Mutex::new(Vec::new()));
    let locations = vec![
        Location {
            path: file.clone(),
            range: TextRange::new(LineColumn::new(4, 4), LineColumn::new(4, 10)),
        },
        Location {
            path: file.clone(),
            range: TextRange::new(LineColumn::new(5, 4), LineColumn::new(5, 10)),
        },
    ];
    let service: Arc<dyn LanguageService> = Arc::new(ReferenceService {
        calls: calls.clone(),
        locations,
        declaration: LineColumn::new(0, 3),
    });
    open_file(cx, handle, &file);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        session.update(cx, |session, _| {
            assert!(session.attach_language_service_for_test(&file, "rust", service.clone()));
        });
        window.render_frame(cx);
    })
    .expect("绑定语言服务");

    cx.run_until_parked();
    render(cx, handle);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    render(cx, handle);

    let label = cx
        .update_window(handle, |_, window, _| {
            let usage = window.find((USAGES_ID, 0usize));
            assert_eq!(usage.role(), Some(gpui_kit::Role::Button));
            usage.label().unwrap_or_default().to_string()
        })
        .expect("读取用法标签");
    assert!(
        label.contains("2") && (label.contains("用法") || label.contains("usages")),
        "用法标签应来自真实引用结果，实际为 {label:?}"
    );
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|position| *position == LineColumn::new(0, 3)),
        "应查询声明处的符号引用"
    );

    cx.update_window(handle, |_, window, cx| {
        window.click((USAGES_ID, 0usize), cx);
        window.render_frame(cx);
        assert!(
            window.try_find(RESULTS_ID).is_some(),
            "点击用法应打开结果菜单"
        );
        let results = window.find(RESULTS_ID).bounds();
        let item = window.find_by_label("main.rs:5:5");
        window.click_at(RESULTS_ID, item.bounds().center() - results.origin, cx);
        window.render_frame(cx);
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        let start = source.find("    helper();").unwrap() + 4;
        assert_eq!(editor.read(cx).selected_range(), start..start + 6);
    })
    .expect("选择引用结果");

    std::fs::remove_dir_all(base).ok();
}

#[gpui_kit::test]
fn code_vision_queries_declarations_when_they_scroll_into_view(cx: &mut TestAppContext) {
    let (base, project, config) = temp_project("scroll");
    let file = project.join("main.rs");
    let mut source = String::from("fn top() {}\n");
    for index in 0..40 {
        source.push_str(&format!("// filler line {index}\n"));
    }
    source.push_str("fn bottom() {}\n");
    std::fs::write(&file, &source).expect("写滚动测试文件");
    open_editor_panel(cx, &project, &config);
    let handle = open_existing(cx, &[PanelName("editor")]);

    let calls = Arc::new(Mutex::new(Vec::new()));
    let service: Arc<dyn LanguageService> = Arc::new(ReferenceService {
        calls: calls.clone(),
        locations: Vec::new(),
        declaration: LineColumn::new(41, 3),
    });
    open_file(cx, handle, &file);
    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        session.update(cx, |session, _| {
            assert!(session.attach_language_service_for_test(&file, "rust", service.clone()));
        });
        window.render_frame(cx);
    })
    .expect("绑定语言服务");
    cx.run_until_parked();
    render(cx, handle);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    render(cx, handle);
    let initial = cx
        .update_window(handle, |_, window, _| {
            (
                window.try_find((USAGES_ID, 0usize)).is_some(),
                window.try_find((USAGES_ID, 41usize)).is_some(),
            )
        })
        .expect("检查初始可见提示");
    assert!(initial.0, "顶部声明应显示静态零用法提示");
    assert!(!initial.1, "尚未滚动到的声明不应提前查询");

    cx.update_window(handle, |_, window, cx| {
        let session = crate::workspace_session::editor(cx).expect("编辑器会话");
        let editor = session.read(cx).active_tab().unwrap().editor().clone();
        editor.update(cx, |state, cx| {
            state.set_scroll_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-900.)), cx);
        });
        window.render_frame(cx);
        window.render_frame(cx);
    })
    .expect("滚动编辑器");
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    render(cx, handle);
    cx.update_window(handle, |_, window, _| {
        assert!(
            window.try_find((USAGES_ID, 41usize)).is_some(),
            "滚动到声明后应查询并显示 Code Vision 用法"
        );
    })
    .expect("检查滚动后提示");
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|position| *position == LineColumn::new(41, 3)),
        "应查询滚动后进入视口的声明引用"
    );
    std::fs::remove_dir_all(base).ok();
}

fn run_git(root: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("运行 git");
    assert!(
        output.status.success(),
        "git {args:?} 失败: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[gpui_kit::test]
fn code_vision_shows_git_author_for_clean_rust_declarations(cx: &mut TestAppContext) {
    let (base, project, config) = temp_project("author");
    let file = project.join("main.rs");
    let source = "fn helper() {\n    let a = 1;\n}\nfn main() {\n    helper();\n}\n";
    std::fs::write(&file, source).expect("写 Rust 文件");
    run_git(&project, &["init", "-q"]);
    run_git(&project, &["config", "user.email", "codex@example.com"]);
    run_git(&project, &["config", "user.name", "Ada Lovelace"]);
    run_git(&project, &["add", "main.rs"]);
    run_git(&project, &["commit", "-q", "-m", "initial"]);
    open_editor_panel(cx, &project, &config);
    let handle = open_existing(cx, &[PanelName("editor")]);
    open_file(cx, handle, &file);

    cx.run_until_parked();
    render(cx, handle);
    cx.run_until_parked();
    render(cx, handle);

    let author = cx
        .update_window(handle, |_, window, _| {
            window
                .find((AUTHOR_ID, 0usize))
                .label()
                .unwrap_or_default()
                .to_string()
        })
        .expect("读取作者标签");
    assert!(
        author.contains("Ada Lovelace"),
        "Code Vision 作者应来自真实 Git blame，实际为 {author:?}"
    );

    let project_handle = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .settings_service()
            .clone()
    });
    project_handle
        .transaction(|writer| {
            writer.set_raw(
                keyide_ui::api::settings::schema::CODE_VISION_AUTHORS_KEY,
                keyide_platform::settings::SettingScope::Application,
                keyide_platform::serde_json::Value::Bool(false),
            )
        })
        .expect("关闭作者提示");
    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.render_frame(cx);
        assert!(
            window.try_find((AUTHOR_ID, 0usize)).is_none(),
            "关闭作者设置后应立即隐藏 Code Vision 作者"
        );
    })
    .expect("刷新作者标签");

    std::fs::remove_dir_all(base).ok();
}
