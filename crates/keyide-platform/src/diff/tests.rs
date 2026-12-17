use super::*;

#[test]
fn parses_git_unified_diff_into_files_hunks_and_lines() {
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
    assert_eq!(first.old_path.as_deref(), Some("src/main.py"));
    assert_eq!(first.new_path.as_deref(), Some("src/main.py"));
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
    assert_eq!(second.new_path.as_deref(), Some("readme.md"));
    assert_eq!(second.hunks[0].old_start, 0);
    assert_eq!(second.hunks[0].new_lines, 2);
    assert_eq!(diff.line_count(), 8);
    assert!(!diff.is_empty());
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
