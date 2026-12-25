use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use gpui_kit::TestAppContext;
use keyide_platform::application::Application;
use keyide_platform::diff::external::{
    EXTERNAL_DIFF_TOOLS_KEY, ExternalDiffSession, ExternalDiffSettings, ExternalTool,
    ExternalToolAssociation, ExternalToolFiles, ExternalToolKind, ExternalToolSelection,
    ExternalToolTest, external_diff_tools_key,
};
use keyide_platform::diff::{DiffService, VcsRevisionContentSource};
use keyide_platform::file_types::{FileTypeDescriptor, FileTypeRegistry};
use keyide_platform::serde_json::{from_value, json};
use keyide_platform::settings::SettingScope;
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::FileStatus;
use keyide_ui::api::host::host_application;

use super::support::SettingsHarness;

const PAGE: &str = "tools.external-diff-tools";

fn enter(h: &SettingsHarness, cx: &mut TestAppContext, input: &str, keys: &str) {
    h.click(cx, input);
    cx.simulate_keystrokes(h.handle, &format!("ctrl-a backspace {keys}"));
    h.render(cx);
}

#[gpui_kit::test]
fn external_diff_tools_page_edit_rename_apply_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 900., 710.);
    h.update_window(cx, |_, cx, _| {
        host_application(cx)
            .unwrap()
            .services()
            .get::<FileTypeRegistry>()
            .unwrap()
            .register(
                FileTypeDescriptor::new("test.external-diff", "! External diff fixture")
                    .with_extension("extdiff"),
            )
            .unwrap();
    });
    assert_eq!(
        h.label(cx, "external-diff-enable").as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, "external-diff-cell-0-1").as_deref(),
        Some("内置")
    );
    h.click(cx, "external-diff-add-tool");
    assert!(!h.exists(cx, "external-diff-editor"));
    h.click(cx, "external-diff-enable");
    h.click(cx, "external-diff-add-tool");
    h.click(cx, "external-diff-editor-ok");
    assert_eq!(
        h.label(cx, "external-diff-editor-ok-error").as_deref(),
        Some("外部工具名称不能为空")
    );
    enter(&h, cx, "external-diff-program", "g i t");
    h.click(cx, "external-diff-editor-ok");
    assert_eq!(
        h.label(cx, "external-diff-tool-name-0").as_deref(),
        Some("Git")
    );
    h.click(cx, "external-diff-cell-0-1");
    h.click(cx, "external-diff-option-1");
    h.click(cx, "external-diff-remove-tool");
    assert_eq!(
        h.label(cx, "external-diff-remove-message").as_deref(),
        Some("该工具已被使用。请先移除表中的关联配置。")
    );
    h.click(cx, "external-diff-remove-ok");
    h.click(cx, "external-diff-edit-tool");
    enter(&h, cx, "external-diff-name", "v i e w e r");
    h.click(cx, "external-diff-editor-ok");
    assert_eq!(
        h.label(cx, "external-diff-cell-0-1").as_deref(),
        Some("viewer")
    );

    h.click(cx, "external-diff-add-tool");
    h.click(cx, "external-diff-editor-group");
    h.click(cx, "external-diff-option-1");
    assert!(h.exists(cx, "external-diff-test-merge"));
    assert!(!h.exists(cx, "external-diff-test-diff"));
    h.click(cx, "external-diff-trust-exit-code");
    enter(&h, cx, "external-diff-program", "g i t");
    h.click(cx, "external-diff-editor-ok");
    h.click(cx, "external-diff-add-association");
    h.click(cx, "external-diff-cell-1-2");
    h.click(cx, "external-diff-option-1");
    assert!(h.dirty(cx));
    h.apply(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_project(cx, EXTERNAL_DIFF_TOOLS_KEY), None);
    let saved: ExternalDiffSettings =
        from_value(h.raw_application(cx, EXTERNAL_DIFF_TOOLS_KEY).unwrap()).unwrap();
    assert!(saved.enabled);
    assert_eq!(saved.default_tools.diff.as_deref(), Some("viewer"));
    assert_eq!(saved.tools[0].arguments, "%1 %2 %3");
    assert_eq!(saved.tools[1].arguments, "%1 %2 %3 %4");
    assert!(saved.tools[1].trust_exit_code);
    assert_eq!(saved.associations[0].file_type, "test.external-diff");
    assert_eq!(saved.associations[0].tools.merge.as_deref(), Some("Git"));

    h.click(cx, "external-diff-cell-1-2");
    h.click(cx, "external-diff-option-1");
    h.click(cx, "external-diff-remove-association");
    h.click(cx, "external-diff-remove-ok");
    assert!(!h.exists(cx, "external-diff-cell-1-2"));
    h.discard(cx);
    assert_eq!(
        h.label(cx, "external-diff-cell-1-2").as_deref(),
        Some("Git")
    );
    assert!(!h.dirty(cx));
    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, "external-diff-cell-0-1").as_deref(),
        Some("viewer")
    );
    h.finish();
}

#[gpui_kit::test]
fn external_diff_tools_reject_invalid_persisted_configuration(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 900., 710.);
    h.update_window(cx, |_, cx, _| {
        let application = host_application(cx).unwrap();
        let settings = application.settings_service();
        let diff = json!({"kind": "diff", "name": "Viewer", "program": "git", "arguments": "%1 %2"});
        for config in [
            json!({"enabled": "true"}),
            json!({"tools": [{"kind": "diff", "name": "Viewer", "program": "git", "arguments": "\"%1"}]}),
            json!({"tools": [{"kind": "diff", "name": "Viewer", "program": " ", "arguments": "%1"}]}),
            json!({"tools": [diff.clone(), diff.clone()]}),
            json!({"tools": [diff.clone()], "default_tools": {"merge": "Viewer"}}),
            json!({"default_tools": {"diff": "Removed viewer"}}),
            json!({"associations": [{"file_type": "sample", "tools": {}}, {"file_type": "sample", "tools": {}}]}),
        ] {
            assert!(settings.set_raw(EXTERNAL_DIFF_TOOLS_KEY, SettingScope::Application, config).is_err());
        }
        assert!(!ExternalDiffSettings::load(settings).enabled);
    });
    assert_eq!(h.raw_application(cx, EXTERNAL_DIFF_TOOLS_KEY), None);
    h.finish();
}

fn git(root: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|result| result.status.success())
}

fn viewer(kind: ExternalToolKind, name: &str, arguments: &str) -> ExternalTool {
    ExternalTool {
        kind,
        name: name.into(),
        program: "git".into(),
        arguments: arguments.into(),
        trust_exit_code: false,
    }
}

#[gpui_kit::test]
fn external_diff_tools_route_real_git_content_and_keep_argv_boundaries(cx: &mut TestAppContext) {
    if !git_available() {
        return;
    }
    let h = SettingsHarness::open(cx, PAGE, 900., 710.);
    let root = h.base.join("repository with spaces");
    std::fs::create_dir(&root).unwrap();
    assert!(git(&root, &["init", "-q"]).status.success());
    let path = root.join("sample & notes.bin");
    let old = [0, 255, 147, 10];
    let current = [0, 13, 10, 24];
    std::fs::write(&path, old).unwrap();
    assert!(
        git(&root, &["add", "--", "sample & notes.bin"])
            .status
            .success()
    );
    assert!(
        git(
            &root,
            &[
                "-c",
                "user.name=External Diff Test",
                "-c",
                "user.email=external-diff@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "before",
            ]
        )
        .status
        .success()
    );
    std::fs::write(&path, current).unwrap();

    let application = Application::new(h.base.join("routing-config"));
    let settings = application.settings_service();
    let registry = application.services().get::<FileTypeRegistry>().unwrap();
    registry
        .register(FileTypeDescriptor::new("binary-sample", "Binary sample").with_extension("bin"))
        .unwrap();
    registry
        .register(FileTypeDescriptor::new("native-only", "Native only").with_extension("native"))
        .unwrap();
    let profile = ExternalDiffSettings {
        enabled: true,
        tools: vec![
            viewer(
                ExternalToolKind::Diff,
                "default viewer",
                "diff --no-index -- %1 %2",
            ),
            viewer(
                ExternalToolKind::Diff,
                "binary viewer",
                "--flag \"two words\" \"--left=%1\" %2 %3",
            ),
            viewer(ExternalToolKind::Merge, "binary viewer", "%1 %2 %3 %4"),
        ],
        default_tools: ExternalToolSelection {
            diff: Some("default viewer".into()),
            merge: None,
        },
        associations: vec![
            ExternalToolAssociation {
                file_type: "binary-sample".into(),
                tools: ExternalToolSelection {
                    diff: Some("binary viewer".into()),
                    merge: Some("binary viewer".into()),
                },
            },
            ExternalToolAssociation {
                file_type: "native-only".into(),
                tools: ExternalToolSelection::default(),
            },
        ],
    };
    settings
        .set(&external_diff_tools_key(), profile.clone())
        .unwrap();
    let loaded = ExternalDiffSettings::load(settings);
    let tool = loaded
        .tool_for(ExternalToolKind::Diff, &path, &registry)
        .unwrap();
    assert_eq!(tool.name, "binary viewer");
    assert_eq!(
        loaded
            .tool_for(ExternalToolKind::Diff, &root.join("sample.txt"), &registry)
            .unwrap()
            .name,
        "default viewer"
    );
    assert!(
        loaded
            .tool_for(
                ExternalToolKind::Diff,
                &root.join("sample.native"),
                &registry
            )
            .is_none()
    );
    let merge = loaded
        .tool_for(ExternalToolKind::Merge, &path, &registry)
        .unwrap();
    let paths = [
        Path::new("left & notes"),
        Path::new("right file"),
        Path::new("base file"),
        Path::new("result file"),
    ];
    let command = merge
        .command(ExternalToolFiles::Merge {
            left: paths[0],
            right: paths[1],
            base: paths[2],
            output: paths[3],
        })
        .unwrap();
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        paths.map(Path::as_os_str)
    );
    let mut disabled = profile;
    disabled.enabled = false;
    settings.set(&external_diff_tools_key(), disabled).unwrap();
    assert!(
        ExternalDiffSettings::load(settings)
            .tool_for(ExternalToolKind::Diff, &path, &registry)
            .is_none()
    );

    let diff = DiffService::from_sources(vec![Arc::new(VcsRevisionContentSource::new(vec![
        Arc::new(crate::plugins::git::GitVcs::new()),
    ]))]);
    let session = ExternalDiffSession::default();
    let cancel = CancelToken::new();
    for status in [
        FileStatus::Modified,
        FileStatus::Added,
        FileStatus::Untracked,
        FileStatus::Deleted,
    ] {
        let request = keyide_ui::api::runtime::vcs::diff_request_for(&root, &path, status);
        let plan = session
            .prepare_diff(tool, &diff, &request, None, &cancel)
            .unwrap();
        assert_eq!(plan.command().get_program(), OsStr::new("git"));
        let args = plan.command().get_args().collect::<Vec<_>>();
        assert_eq!(&args[..2], &[OsStr::new("--flag"), OsStr::new("two words")]);
        assert_eq!(
            args.len(),
            4,
            "missing base is not passed or shell-expanded"
        );
        let left = PathBuf::from(args[2].to_str().unwrap().strip_prefix("--left=").unwrap());
        let right = Path::new(args[3]);
        let left_bytes = if matches!(status, FileStatus::Added | FileStatus::Untracked) {
            &[][..]
        } else {
            &old
        };
        assert_eq!(std::fs::read(left).unwrap(), left_bytes);
        if status == FileStatus::Deleted {
            assert_eq!(std::fs::read(right).unwrap(), b"");
        } else {
            assert_eq!(right, path);
            assert_eq!(std::fs::read(right).unwrap(), current);
        }
    }
    let missing = keyide_ui::api::runtime::vcs::diff_request_for(
        &root,
        &root.join("missing.bin"),
        FileStatus::Modified,
    );
    assert!(
        session
            .prepare_diff(tool, &diff, &missing, None, &cancel)
            .is_err()
    );
    h.finish();
}

#[test]
fn external_diff_tools_test_operation_executes_a_real_process() {
    if !git_available() {
        return;
    }
    let tool = viewer(
        ExternalToolKind::Diff,
        "Git Diff",
        "--no-pager diff --no-index -- %1 %2",
    );
    let result = ExternalToolTest::Diff.run(&tool).unwrap();
    assert_eq!(result.status.code(), Some(1));
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(stdout.contains("-Left file content"), "{stdout}");
    assert!(stdout.contains("+Right file content"), "{stdout}");
    assert!(result.merge_output.is_none());

    let mut merge = viewer(
        ExternalToolKind::Merge,
        "Git Merge Test",
        "hash-object -- %4",
    );
    merge.trust_exit_code = true;
    let result = ExternalToolTest::Merge.run(&merge).unwrap();
    assert!(result.status.success());
    assert_eq!(
        result.merge_output.as_deref(),
        Some(&b"Original output file content\n"[..])
    );
    merge.arguments = "hash-object -- \"%4/never-exists\"".into();
    let result = ExternalToolTest::Merge.run(&merge).unwrap();
    assert!(!result.status.success());
    assert!(result.merge_output.is_none());
}
