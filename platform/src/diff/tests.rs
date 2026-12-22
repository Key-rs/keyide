use std::sync::Arc;

use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
use crate::tasks::CancelToken;

use super::*;

#[test]
fn parses_unified_diff_and_ignores_optional_vcs_metadata_lines() {
    let text = "diff --git a/src/main.py b/src/main.py\n\
index 111..222 100644\n\
--- a/src/main.py\n\
+++ b/src/main.py\n\
@@ -1,4 +1,5 @@\n\
 def main():\n\
-    print('old')\n\
+    print('new')\n\
+    print('extra')\n\
 \n\
 return 0\n\
diff --git a/readme.md b/readme.md\n\
new file mode 100644\n\
--- /dev/null\n\
+++ b/readme.md\n\
@@ -0,0 +1,2 @@\n\
+# title\n\
+body\n";
    let diff = UnifiedDiff::parse(text);
    assert_eq!(diff.files.len(), 2);
    let first = &diff.files[0];
    assert_eq!(first.old_path.as_deref(), Some("a/src/main.py"));
    assert_eq!(first.new_path.as_deref(), Some("b/src/main.py"));
    assert_eq!(first.hunks.len(), 1);
    let hunk = &first.hunks[0];
    assert_eq!(
        (
            hunk.old_start,
            hunk.old_lines,
            hunk.new_start,
            hunk.new_lines
        ),
        (1, 4, 1, 5)
    );
    assert_eq!(hunk.header, "@@ -1,4 +1,5 @@");
    assert_eq!(hunk.lines.len(), 6);
    assert_eq!(
        hunk.lines.iter().map(|line| line.kind).collect::<Vec<_>>(),
        vec![
            DiffLineKind::Context,
            DiffLineKind::Removed,
            DiffLineKind::Added,
            DiffLineKind::Added,
            DiffLineKind::Context,
            DiffLineKind::Context
        ]
    );
    assert_eq!(hunk.lines[1].text, "    print('old')");
    assert_eq!(hunk.lines[2].text, "    print('new')");

    let second = &diff.files[1];
    assert_eq!(second.old_path.as_deref(), Some("/dev/null"));
    assert_eq!(second.new_path.as_deref(), Some("b/readme.md"));
    assert_eq!(second.hunks[0].old_start, 0);
    assert_eq!(second.hunks[0].new_lines, 2);
    assert_eq!(diff.line_count(), 8);
    assert!(!diff.is_empty());
}

#[test]
fn standard_unified_diff_keeps_verbatim_paths_and_uses_hunk_counts_for_boundaries() {
    let text = "--- old/file.txt\t2026-01-01\n\
+++ new/file.txt\t2026-01-02\n\
@@ -1,3 +1,3 @@\n\
 keep\n\
---- looks like a header but is removed content\n\
++++ looks like a header but is added content\n\
 outer metadata\n\
--- another/file.txt\n\
+++ another/file2.txt\n\
@@ -1 +1 @@\n\
-a\n\
+b\n";
    let diff = UnifiedDiff::parse(text);
    assert_eq!(diff.files.len(), 2);
    assert_eq!(diff.files[0].old_path.as_deref(), Some("old/file.txt"));
    assert_eq!(diff.files[0].new_path.as_deref(), Some("new/file.txt"));
    assert_eq!(diff.files[0].hunks.len(), 1);
    let lines = &diff.files[0].hunks[0].lines;
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0].kind, DiffLineKind::Context);
    assert_eq!(lines[1].kind, DiffLineKind::Removed);
    assert_eq!(
        lines[1].text,
        "--- looks like a header but is removed content"
    );
    assert_eq!(lines[2].kind, DiffLineKind::Added);
    assert_eq!(
        lines[2].text,
        "+++ looks like a header but is added content"
    );
    assert_eq!(lines[3].kind, DiffLineKind::Context);
    assert_eq!(diff.files[1].old_path.as_deref(), Some("another/file.txt"));
    assert_eq!(diff.files[1].new_path.as_deref(), Some("another/file2.txt"));
    assert_eq!(diff.files[1].hunks[0].lines.len(), 2);
}

#[test]
fn empty_or_text_without_diff_yields_empty_model() {
    assert!(UnifiedDiff::parse("").is_empty());
    assert!(UnifiedDiff::parse("nothing to compare\n").is_empty());
}

#[test]
fn parses_merge_conflict_markers_with_labels_and_multiple_lines() {
    let text = "before\n<<<<<<< HEAD\nlet x = 1;\n=======\nlet x = 2;\n>>>>>>> feature\nafter\n";
    let conflicts = parse_merge_conflicts(text);
    assert_eq!(conflicts.len(), 1);
    let conflict = &conflicts[0];
    assert_eq!(conflict.start_line, 2);
    assert_eq!(conflict.end_line, 6);
    assert_eq!(conflict.ours_label, "HEAD");
    assert_eq!(conflict.ours, vec!["let x = 1;"]);
    assert_eq!(conflict.theirs_label, "feature");
    assert_eq!(conflict.theirs, vec!["let x = 2;"]);
    assert!(parse_merge_conflicts("clean file\n").is_empty());
    assert_eq!(parse_merge_conflicts("<<<<<<< A\nonly\n").len(), 1);
}

#[test]
fn text_diff_computes_rows_inline_ranges_and_applies_changes() {
    let left = "alpha\nbeta\ngamma\ndelta\n";
    let right = "alpha\nBETA\ngamma\nnew\ndelta\n";
    let diff = TextDiff::compute(left, right);
    assert_eq!(diff.change_count(), 2);
    assert_eq!(diff.left_line_count(), 4);
    assert_eq!(diff.right_line_count(), 5);
    let modified = &diff.changes()[0];
    assert_eq!(modified.kind, DiffChangeKind::Modified);
    assert_eq!(modified.left_range(), 1..2);
    assert_eq!(modified.right_range(), 1..2);
    assert_eq!(
        modified
            .lines
            .iter()
            .map(|line| (line.kind, line.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (DiffLineKind::Removed, "beta"),
            (DiffLineKind::Added, "BETA"),
        ]
    );
    let inserted = &diff.changes()[1];
    assert_eq!(inserted.kind, DiffChangeKind::Inserted);
    assert_eq!(inserted.left_range(), 3..3);
    assert_eq!(inserted.right_range(), 3..4);
    assert_eq!(
        diff.rows().iter().map(|row| row.kind).collect::<Vec<_>>(),
        vec![
            SideRowKind::Equal,
            SideRowKind::Modified,
            SideRowKind::Equal,
            SideRowKind::Inserted,
            SideRowKind::Equal,
        ]
    );
    let modified_row = &diff.rows()[1];
    assert_eq!(
        modified_row.left.as_ref().map(|cell| cell.line_number),
        Some(2)
    );
    assert_eq!(
        modified_row.right.as_ref().map(|cell| cell.line_number),
        Some(2)
    );
    let left_changed = modified_row
        .left
        .as_ref()
        .and_then(|cell| cell.changed.clone());
    let right_changed = modified_row
        .right
        .as_ref()
        .and_then(|cell| cell.changed.clone());
    assert_eq!(left_changed, Some(0..4));
    assert_eq!(right_changed, Some(0..4));
    assert_eq!(diff.change_rows(0), Some(1..2));
    assert_eq!(diff.change_rows(1), Some(3..4));
    assert!(diff.change_rows(2).is_none());

    assert_eq!(
        diff.apply_change_to_right(0).as_deref(),
        Some("alpha\nbeta\ngamma\nnew\ndelta\n")
    );
    assert_eq!(
        diff.apply_change_to_right(1).as_deref(),
        Some("alpha\nBETA\ngamma\ndelta\n")
    );
    assert_eq!(
        diff.apply_change_to_left(0).as_deref(),
        Some("alpha\nBETA\ngamma\ndelta\n")
    );
    assert_eq!(diff.apply_change_to_right(9), None);
    assert_eq!(diff.apply_change(0, DiffSide::Left, DiffSide::Left), None);
}

#[test]
fn text_diff_handles_empty_newlines_inline_spans_and_whitespace_policy() {
    let added = TextDiff::compute("", "one\ntwo\n");
    assert_eq!(added.change_count(), 1);
    assert_eq!(added.changes()[0].kind, DiffChangeKind::Inserted);
    assert_eq!(
        added
            .rows()
            .iter()
            .map(|row| (row.kind, row.left.is_some(), row.right.is_some()))
            .collect::<Vec<_>>(),
        vec![
            (SideRowKind::Inserted, false, true),
            (SideRowKind::Inserted, false, true),
        ]
    );
    assert_eq!(added.apply_change_to_right(0).as_deref(), Some(""));
    assert_eq!(added.apply_change_to_left(0).as_deref(), Some("one\ntwo\n"));

    let removed = TextDiff::compute("a b\nc\n", "");
    assert_eq!(removed.changes()[0].kind, DiffChangeKind::Deleted);
    assert_eq!(
        removed.apply_change_to_right(0).as_deref(),
        Some("a b\nc\n")
    );

    let no_trailing = TextDiff::compute("one\ntwo", "one\nTWO");
    assert_eq!(
        no_trailing.apply_change_to_right(0).as_deref(),
        Some("one\ntwo")
    );

    let lines = TextDiff::compute("hello world", "hello rust");
    let row = &lines.rows()[0];
    assert_eq!(row.kind, SideRowKind::Modified);
    assert_eq!(row.left.as_ref().unwrap().changed.clone(), Some(6..11));
    assert_eq!(row.right.as_ref().unwrap().changed.clone(), Some(6..10));

    let whitespace = TextDiff::compute("a b\n  x\n", "ab\nx\n");
    assert_eq!(whitespace.change_count(), 1);
    assert_eq!(
        whitespace
            .rows()
            .iter()
            .filter(|row| row.kind == SideRowKind::Modified)
            .count(),
        2
    );
    let ignored = TextDiff::compute_with_options(
        "a b\n  x\n",
        "ab\nx\n",
        &TextDiffOptions {
            ignore_whitespace: true,
        },
    );
    assert!(ignored.is_empty());
    assert_eq!(ignored.left_text(), "a b\n  x\n");
    assert_eq!(ignored.right_text(), "ab\nx\n");
    assert_eq!(ignored.rows().len(), 2);
    assert_eq!(ignored.rows()[0].left.as_ref().unwrap().text, "a b");
    assert_eq!(ignored.rows()[0].right.as_ref().unwrap().text, "ab");
    assert_eq!(TextDiff::compute("same\n", "same\n").change_count(), 0);
}

#[test]
fn merge_resolution_preserves_labels_newlines_and_partial_conflicts() {
    let text = "before\r\n<<<<<<< HEAD\r\nours 1\r\nours 2\r\n=======\r\ntheirs 1\r\n>>>>>>> feature\r\nafter\r\n";
    assert_eq!(
        resolve_conflict(text, 0, MergeResolution::Left).unwrap(),
        "before\r\nours 1\r\nours 2\r\nafter\r\n"
    );
    assert_eq!(
        resolve_conflict(text, 0, MergeResolution::Right).unwrap(),
        "before\r\ntheirs 1\r\nafter\r\n"
    );
    assert_eq!(
        resolve_conflict(text, 0, MergeResolution::Both).unwrap(),
        "before\r\nours 1\r\nours 2\r\ntheirs 1\r\nafter\r\n"
    );
    assert_eq!(
        resolve_conflict(text, 1, MergeResolution::Left),
        Err(MergeError::ConflictIndexOutOfRange { index: 1, count: 1 })
    );

    let multiple =
        "<<<<<<< A\na\n=======\nb\n>>>>>>> B\nkeep\n<<<<<<< A\nc\n=======\nd\n>>>>>>> B\n";
    let partial = resolve_conflict(multiple, 1, MergeResolution::Right).unwrap();
    assert_eq!(parse_merge_conflicts(&partial).len(), 1);
    assert!(partial.contains("d"));
    assert_eq!(
        resolve_conflicts(multiple, &[MergeResolution::Right, MergeResolution::Both]).unwrap(),
        "b\nkeep\nc\nd\n"
    );
    assert_eq!(
        resolve_conflicts(multiple, &[MergeResolution::Left]),
        Err(MergeError::ConflictCountMismatch {
            expected: 2,
            actual: 1,
        })
    );
    assert_eq!(resolve_conflicts("clean\n", &[]).unwrap(), "clean\n");
    assert_eq!(
        resolve_conflict("no conflict\n", 0, MergeResolution::Left),
        Err(MergeError::ConflictIndexOutOfRange { index: 0, count: 0 })
    );
}

struct MemoryContentSource;

impl DiffContentSource for MemoryContentSource {
    fn id(&self) -> &'static str {
        "memory"
    }

    fn display_name(&self) -> &'static str {
        "内存来源"
    }

    fn read(
        &self,
        request: &DiffContentRequest,
        cancel: &CancelToken,
    ) -> Result<String, DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        match request.revision.as_deref() {
            Some("boom") => Err(DiffError::Failed("模拟失败".to_string())),
            Some(key) => Ok(format!("{key}\nline two\n")),
            None => Err(DiffError::ContentNotFound("missing revision".to_string())),
        }
    }
}

struct DiffSourcePlugin;

impl Plugin for DiffSourcePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("test.diff-source", "Diff Source", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_content_source(host, 0, Arc::new(MemoryContentSource));
    }
}

#[test]
fn diff_service_resolves_pluggable_sources_compares_and_is_a_project_service() {
    use crate::application::Application;

    let base = std::env::temp_dir().join(format!("keyide-platform-diff-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    std::fs::create_dir_all(&root).expect("创建临时工程");
    let app = Application::new(base.join("config"));
    declare_extensions(&app).expect("声明 Diff 内容来源扩展点");
    let report = app.load_plugins(&[&DiffSourcePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(content_sources(&app).len(), 1);
    assert_eq!(content_sources(&app)[0].id(), "memory");

    let project = app.open_folder(&root).expect("打开工程");
    assert!(project.services().get::<DiffService>().is_some());
    let service = project.diff();
    assert_eq!(
        service.source("memory").map(|s| s.display_name()),
        Some("内存来源")
    );
    assert!(service.source("missing").is_none());
    let cancel = CancelToken::new();
    let target = root.join("src/main.rs");
    let request = DiffRequest::new(
        DiffContentRequest::custom(&root, &target, "memory", Some("left".into())),
        DiffContentRequest::empty(&root, &target),
    );
    let result = service.compare(request.clone(), &cancel).expect("对比成功");
    assert_eq!(result.left.text, "left\nline two\n");
    assert_eq!(result.right.text, "");
    assert_eq!(result.change_count(), 1);
    assert_eq!(result.diff.rows()[0].kind, SideRowKind::Deleted);
    let recompared = result.recompare(&TextDiffOptions {
        ignore_whitespace: true,
    });
    assert_eq!(recompared.change_count(), 1);
    assert_eq!(recompared.left.text, result.left.text);

    let missing_source = DiffRequest::new(
        DiffContentRequest::custom(&root, &target, "nope", None),
        DiffContentRequest::empty(&root, &target),
    );
    assert_eq!(
        service.compare(missing_source, &cancel),
        Err(DiffError::SourceNotFound("nope".to_string()))
    );
    let failed = DiffRequest::new(
        DiffContentRequest::custom(&root, &target, "memory", Some("boom".into())),
        DiffContentRequest::empty(&root, &target),
    );
    assert_eq!(
        service.compare(failed, &cancel),
        Err(DiffError::Failed("模拟失败".to_string()))
    );
    cancel.cancel();
    assert_eq!(
        service.compare(request.clone(), &cancel),
        Err(DiffError::Cancelled)
    );
    assert_eq!(
        service
            .read(&request.right, &CancelToken::new())
            .unwrap()
            .text,
        ""
    );
    assert_eq!(
        service
            .resolve_conflicts(
                "<<<<<<< A\nx\n=======\ny\n>>>>>>> B\n",
                &[MergeResolution::Right]
            )
            .unwrap(),
        "y\n"
    );
    std::fs::remove_dir_all(&base).ok();
}
