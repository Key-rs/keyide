use super::*;
use crate::application::Application;

struct Fixture {
    project: crate::application::Project,
    _app: Application,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".analysisignore"),
            ".git/\ntarget/\nnode_modules/\n",
        )
        .unwrap();
        let app = Application::new(dir.path().join("data"));
        let project = app.open_folder(&root).unwrap();
        Self {
            project,
            _app: app,
            root,
            _dir: dir,
        }
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    fn search(&self, query: FileSearchQuery) -> FileSearchResponse {
        self.project
            .search()
            .plan_file_search(&self.project.documents(), query)
            .unwrap()
            .execute(&CancelToken::new())
    }
}

#[test]
fn literal_search_handles_utf16_whole_words_unicode_case_and_mixed_newlines() {
    let fixture = Fixture::new();
    fixture.write(
        "text.txt",
        "Alpha alpha alphabet\r\nfoo_bar foo\r😀foo foo\r\nhéllo HÉLLO\n",
    );
    let response = fixture.search(FileSearchQuery::new("alpha"));
    let file = &response.files[0];
    assert_eq!(file.matches.len(), 3);
    assert_eq!(file.matches[0].start_column, 0);
    assert_eq!(file.matches[1].start_column, 6);
    assert_eq!(file.matches[2].start_column, 12);
    assert_eq!(response.match_count, 3);

    let response = fixture.search(FileSearchQuery::new("foo").with_whole_word(true));
    let columns: Vec<_> = response.files[0]
        .matches
        .iter()
        .map(|matched| (matched.line, matched.start_column, matched.end_column))
        .collect();
    assert_eq!(columns, [(1, 8, 11), (2, 2, 5), (2, 6, 9)]);

    let response = fixture.search(FileSearchQuery::new("HéLlO"));
    assert_eq!(response.match_count, 2);
    assert_eq!(response.files[0].matches[0].line, 3);
    assert_eq!(response.files[0].matches[1].start_column, 6);

    let response = fixture.search(FileSearchQuery::new("Alpha").with_case_sensitive(true));
    assert_eq!(response.match_count, 1);
    assert_eq!(response.files[0].matches[0].start_column, 0);
    assert!(matches!(
        fixture
            .project
            .search()
            .plan_file_search(&fixture.project.documents(), FileSearchQuery::new("a\nb")),
        Err(FileSearchError::MultilineQuery)
    ));
}

#[test]
fn open_dirty_buffers_override_disk_and_scan_respects_exclusions_filters_and_limits() {
    let fixture = Fixture::new();
    let open = fixture.write("open.txt", "disk token");
    fixture.write("closed.txt", "disk token");
    fixture.write("source.rs", "disk token");
    fixture.write("target/ignored.txt", "disk token");
    fixture.write(".git/ignored.txt", "disk token");
    fixture.write("node_modules/ignored.txt", "disk token");
    fixture.write_binary("image.bin", b"token\0binary");
    let large = std::fs::File::create(fixture.root.join("large.log")).unwrap();
    large.set_len(9 * 1024 * 1024).unwrap();

    let documents = fixture.project.documents();
    documents.open(&open).unwrap();
    documents.set_text(&open, "dirty token").unwrap();
    std::fs::remove_file(&open).unwrap();

    let response = fixture.search(FileSearchQuery::new("token"));
    let paths: Vec<_> = response
        .files
        .iter()
        .map(|file| file.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(paths, ["closed.txt", "open.txt", "source.rs"]);
    assert_eq!(response.match_count, 3);
    assert!(
        response.skipped_files >= 2,
        "binary and oversized files are skipped"
    );
    let open_result = &response.files[1];
    assert_eq!(open_result.open_version, Some(2));
    assert!(response.files[0].open_version.is_none());

    let filtered =
        fixture.search(FileSearchQuery::new("token").with_include_globs(["*.rs".to_owned()]));
    assert_eq!(filtered.files.len(), 1);
    assert_eq!(filtered.files[0].path, fixture.root.join("source.rs"));

    let limited = fixture.search(FileSearchQuery::new("token").with_max_results(2));
    assert!(limited.truncated);
    assert_eq!(limited.match_count, 2);
    assert!(matches!(
        limited.to_workspace_edit("new"),
        Err(FileSearchError::Truncated)
    ));
}

#[test]
fn replacement_preserves_closed_file_bytes_and_marks_open_targets_dirty() {
    let fixture = Fixture::new();
    let closed = fixture.write("closed.txt", "\u{feff}😀old\r\nkeep old\r\n");
    let open = fixture.write("open.txt", "old-old\n");
    let documents = fixture.project.documents();
    let handle = documents.open(&open).unwrap();
    documents.set_text(&open, "old-old!\n").unwrap();
    let response = fixture.search(FileSearchQuery::new("old"));
    assert_eq!(response.match_count, 4);
    let edit = response.to_workspace_edit("new").unwrap();
    let guard = documents
        .begin_project_workspace_edit(&fixture.root)
        .unwrap();
    assert_eq!(documents.apply_workspace_edit(&guard, &edit).unwrap(), 2);
    assert_eq!(
        std::fs::read_to_string(&closed).unwrap(),
        "\u{feff}😀new\r\nkeep new\r\n"
    );
    assert_eq!(handle.borrow().text(), "new-new!\n");
    assert!(handle.borrow().is_dirty());
    // The response was based on the old text; retrying a second time must be refused.
    let guard = documents
        .begin_project_workspace_edit(&fixture.root)
        .unwrap();
    assert!(documents.apply_workspace_edit(&guard, &edit).is_err());
    assert_eq!(documents.undo_workspace_edit().unwrap(), 2);
    assert_eq!(
        std::fs::read_to_string(&closed).unwrap(),
        "\u{feff}😀old\r\nkeep old\r\n"
    );
    assert_eq!(handle.borrow().text(), "old-old!\n");
    // The open file was already dirty before the batch and stays dirty after undo.
    assert!(handle.borrow().is_dirty());
}

trait WriteBinary {
    fn write_binary(&self, relative: &str, bytes: &[u8]);
}

impl WriteBinary for Fixture {
    fn write_binary(&self, relative: &str, bytes: &[u8]) {
        let path = self.root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

#[test]
fn long_lines_have_bounded_previews_with_correct_highlight_offsets() {
    let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
    let (preview, highlight_start, highlight_end) = preview_for_match(&line, 300, 306);
    assert!(preview.len() < line.len());
    assert_eq!(&preview[highlight_start..highlight_end], "needle");
}

#[test]
fn include_glob_filter_accepts_components_and_paths() {
    let filter = GlobFilter::new(&["*.rs *.toml".into(), "src/**/*.txt".into()]);
    let root = Path::new("/project");
    assert!(filter.matches(Path::new("/project/a.rs"), root));
    assert!(filter.matches(Path::new("/project/Cargo.toml"), root));
    assert!(filter.matches(Path::new("/project/src/deep/note.txt"), root));
    assert!(!filter.matches(Path::new("/project/src/note.md"), root));
}
