use super::*;
use crate::language::{FileEdit, LineColumn, TextRange};
use crate::vfs::{LocalFileSystem, VfsEntry, VfsEvent};
use std::time::Duration;

fn replace(path: &Path, line: u32, start: u32, end: u32, replacement: &str) -> FileEdit {
    FileEdit::new(
        path,
        vec![TextEdit {
            range: TextRange::new(LineColumn::new(line, start), LineColumn::new(line, end)),
            new_text: replacement.into(),
        }],
    )
}

#[test]
fn batch_keeps_raw_newlines_and_bom_and_can_be_undone_after_a_closed_file_is_opened() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.txt");
    let b = tmp.path().join("b.txt");
    let raw = "\u{feff}😀old\r\nkeep\nold\r\n";
    std::fs::write(&a, "old\n").unwrap();
    std::fs::write(&b, raw).unwrap();
    let vfs = VfsService::new(MessageBus::new());
    let docs = DocumentService::new(vfs.clone());
    let a_doc = docs.open(&a).unwrap();
    docs.set_text(&a, "old\nmy draft\n").unwrap();
    let guard = docs.begin_workspace_edit(Some(tmp.path()), &a).unwrap();
    let mut source = replace(&a, 0, 0, 3, "new");
    source.disk_base = true;
    assert!(matches!(
        docs.apply_workspace_edit(&guard, &WorkspaceEdit { changes: vec![source.clone()] }),
        Err(WorkspaceEditError::Conflict(path)) if path == a
    ));
    source.disk_base = false;
    source.version = Some(a_doc.borrow().version() as i64);
    let edit = WorkspaceEdit {
        changes: vec![source, replace(&b, 0, 2, 5, "new\ninserted")],
    };
    assert_eq!(docs.apply_workspace_edit(&guard, &edit).unwrap(), 2);
    assert_eq!(a_doc.borrow().text(), "new\nmy draft\n");
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "old\n");
    assert_eq!(
        std::fs::read_to_string(&b).unwrap(),
        "\u{feff}😀new\r\ninserted\r\nkeep\nold\r\n"
    );
    let b_doc = docs.open(&b).unwrap();
    assert_eq!(docs.undo_workspace_edit().unwrap(), 2);
    assert_eq!(a_doc.borrow().text(), "old\nmy draft\n");
    assert!(a_doc.borrow().is_dirty());
    assert_eq!(b_doc.borrow().text(), "😀old\nkeep\nold\n");
    assert!(!b_doc.borrow().is_dirty());
    assert_eq!(std::fs::read_to_string(&b).unwrap(), raw);
    assert!(!docs.has_workspace_edit_to_undo());
}

#[test]
fn results_from_stale_versions_and_other_views_never_partially_apply() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("a");
    let second_view = tmp.path().join("b");
    let disk = tmp.path().join("c");
    for path in [&source, &second_view, &disk] {
        std::fs::write(path, "old").unwrap();
    }
    let docs = DocumentService::new(VfsService::new(MessageBus::new()));
    docs.open(&source).unwrap();
    docs.open(&second_view).unwrap();
    let edit = WorkspaceEdit {
        changes: vec![
            replace(&source, 0, 0, 3, "new"),
            replace(&second_view, 0, 0, 3, "new"),
            replace(&disk, 0, 0, 3, "new"),
        ],
    };
    let guard = docs
        .begin_workspace_edit(Some(tmp.path()), &source)
        .unwrap();
    let another_window = docs.clone();
    another_window.set_text(&second_view, "mine").unwrap();
    assert!(
        matches!(docs.apply_workspace_edit(&guard, &edit), Err(WorkspaceEditError::Conflict(path)) if path == second_view)
    );
    assert_eq!(docs.get(&source).unwrap().borrow().text(), "old");
    assert_eq!(std::fs::read_to_string(&disk).unwrap(), "old");
    assert_eq!(
        another_window.get(&second_view).unwrap().borrow().text(),
        "mine"
    );
    assert!(!docs.has_workspace_edit_to_undo());

    let guard = docs
        .begin_workspace_edit(Some(tmp.path()), &source)
        .unwrap();
    let mut stale_protocol = edit.clone();
    stale_protocol.changes[1].version = Some(1);
    assert!(
        matches!(docs.apply_workspace_edit(&guard, &stale_protocol), Err(WorkspaceEditError::Conflict(path)) if path == second_view)
    );
    // A server in another window could have produced these unversioned ranges from disk,
    // even if the other window's dirty buffer stayed unchanged during the request.
    assert!(
        matches!(docs.apply_workspace_edit(&guard, &edit), Err(WorkspaceEditError::Conflict(path)) if path == second_view)
    );
    docs.close(&source);
    docs.open(&source).unwrap();
    assert!(
        matches!(docs.apply_workspace_edit(&guard, &WorkspaceEdit::default()), Err(WorkspaceEditError::Conflict(path)) if path == source)
    );
}

#[test]
fn a_closed_file_changed_during_request_and_a_dirty_target_after_commit_are_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    std::fs::write(&a, "old").unwrap();
    std::fs::write(&b, "old").unwrap();
    let docs = DocumentService::new(VfsService::new(MessageBus::new()));
    docs.open(&a).unwrap();
    let edit = WorkspaceEdit {
        changes: vec![replace(&a, 0, 0, 3, "new"), replace(&b, 0, 0, 3, "new")],
    };
    let guard = docs.begin_workspace_edit(Some(tmp.path()), &a).unwrap();
    let external = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&b)
        .unwrap();
    use std::io::Write as _;
    (&external).write_all(b"ext").unwrap();
    external
        .set_modified(SystemTime::now() + Duration::from_secs(2))
        .unwrap();
    assert!(
        matches!(docs.apply_workspace_edit(&guard, &edit), Err(WorkspaceEditError::Conflict(path)) if path == b)
    );
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "ext");
    external
        .set_modified(SystemTime::now() - Duration::from_secs(2))
        .unwrap();
    drop(external);
    let guard = docs.begin_workspace_edit(Some(tmp.path()), &a).unwrap();
    docs.apply_workspace_edit(&guard, &edit).unwrap();
    docs.set_text(&a, "new and typed").unwrap();
    assert!(
        matches!(docs.undo_workspace_edit(), Err(WorkspaceEditError::Conflict(path)) if path == a)
    );
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "new");
    assert_eq!(docs.get(&a).unwrap().borrow().text(), "new and typed");
}

struct FailingWrite {
    fail_rollback: bool,
}
impl VirtualFileSystem for FailingWrite {
    fn canonical_path(&self, path: &Path) -> Result<PathBuf, VfsError> {
        VirtualFileSystem::canonical_path(&LocalFileSystem, path)
    }
    fn read_dir(&self, path: &Path) -> Result<Vec<VfsEntry>, VfsError> {
        LocalFileSystem.read_dir(path)
    }
    fn read_text(&self, path: &Path) -> Result<String, VfsError> {
        LocalFileSystem.read_text(path)
    }
    fn write_text(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        let name = path.file_name().unwrap();
        if (name == "d" && text == "new") || (self.fail_rollback && name == "c" && text == "old") {
            return Err(VfsError::Io {
                path: path.to_path_buf(),
                message: "injected write failure".into(),
            });
        }
        LocalFileSystem.write_text(path, text)
    }
    fn is_dir(&self, path: &Path) -> bool {
        LocalFileSystem.is_dir(path)
    }
    fn is_file(&self, path: &Path) -> bool {
        LocalFileSystem.is_file(path)
    }
    fn metadata(&self, path: &Path) -> Result<FileMetadata, VfsError> {
        LocalFileSystem.metadata(path)
    }
    fn create_dir(&self, path: &Path) -> Result<(), VfsError> {
        LocalFileSystem.create_dir(path)
    }
    fn create_file(&self, path: &Path, text: &str) -> Result<(), VfsError> {
        LocalFileSystem.create_file(path, text)
    }
    fn delete(&self, path: &Path) -> Result<(), VfsError> {
        LocalFileSystem.delete(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem.rename(from, to)
    }
    fn move_path(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem.move_path(from, to)
    }
    fn copy(&self, from: &Path, to: &Path) -> Result<(), VfsError> {
        LocalFileSystem.copy(from, to)
    }
}

#[test]
fn third_disk_failure_restores_everything_or_lists_files_that_could_not_be_restored() {
    for fail_rollback in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| tmp.path().join(name));
        for path in [&a, &b, &c, &d] {
            std::fs::write(path, "old").unwrap();
        }
        let vfs = VfsService::with_file_system(
            MessageBus::new(),
            Rc::new(FailingWrite { fail_rollback }),
        );
        let seen = Rc::new(RefCell::new(Vec::new()));
        let _events = vfs.subscribe({
            let seen = seen.clone();
            move |event| {
                if let VfsEvent::Changed { path } = event {
                    seen.borrow_mut().push(path.clone());
                }
            }
        });
        let docs = DocumentService::new(vfs);
        docs.open(&a).unwrap();
        let guard = docs.begin_workspace_edit(Some(tmp.path()), &a).unwrap();
        let edit = WorkspaceEdit {
            changes: [&a, &b, &c, &d]
                .into_iter()
                .map(|path| replace(path, 0, 0, 3, "new"))
                .collect(),
        };
        let error = docs.apply_workspace_edit(&guard, &edit).unwrap_err();
        assert_eq!(docs.get(&a).unwrap().borrow().text(), "old");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(&d).unwrap(), "old");
        assert!(!docs.has_workspace_edit_to_undo());
        if fail_rollback {
            assert!(
                matches!(error, WorkspaceEditError::Rollback { failures, .. } if failures.len() == 1 && failures[0].0 == c)
            );
            assert_eq!(std::fs::read_to_string(&c).unwrap(), "new");
            assert_eq!(*seen.borrow(), [c]);
        } else {
            assert_eq!(std::fs::read_to_string(&c).unwrap(), "old");
            assert!(seen.borrow().is_empty());
        }
    }
}

#[test]
fn rootless_edits_cannot_modify_unopened_files_or_reuse_a_different_document_service() {
    let tmp = tempfile::tempdir().unwrap();
    let one = tmp.path().join("one");
    let two = tmp.path().join("two");
    std::fs::write(&one, "old").unwrap();
    std::fs::write(&two, "old").unwrap();
    let vfs = VfsService::new(MessageBus::new());
    let docs = DocumentService::new(vfs.clone());
    let other = DocumentService::new(vfs);
    docs.open(&one).unwrap();
    other.open(&one).unwrap();
    let guard = docs.begin_workspace_edit(None, &one).unwrap();
    let edit = WorkspaceEdit {
        changes: vec![replace(&two, 0, 0, 3, "new")],
    };
    assert!(docs.apply_workspace_edit(&guard, &edit).is_err());
    assert!(
        other
            .apply_workspace_edit(&guard, &WorkspaceEdit::default())
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(two).unwrap(), "old");
}

#[test]
fn project_edit_has_no_open_source_and_validates_fingerprints_versions_and_root() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let closed = root.join("closed");
    let open = root.join("open");
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("outside");
    std::fs::write(&closed, "closed old").unwrap();
    std::fs::write(&open, "open old").unwrap();
    std::fs::write(&outside_file, "outside").unwrap();
    let docs = DocumentService::new(VfsService::new(MessageBus::new()));

    let mut closed_edit = replace(&closed, 0, 7, 10, "new");
    closed_edit.base_fingerprint = Some(content_fingerprint("closed old"));
    let open_handle = docs.open(&open).unwrap();
    let mut open_edit = replace(&open, 0, 5, 8, "new");
    open_edit.version = Some(open_handle.borrow().version() as i64);
    open_edit.base_fingerprint = Some(content_fingerprint("open old"));
    let guard = docs.begin_project_workspace_edit(root).unwrap();
    assert!(matches!(
        docs.apply_workspace_edit(
            &guard,
            &WorkspaceEdit {
                changes: vec![replace(&outside_file, 0, 0, 7, "bad")]
            }
        ),
        Err(WorkspaceEditError::Invalid { .. })
    ));
    assert_eq!(std::fs::read_to_string(&outside_file).unwrap(), "outside");

    // Change the closed file after search. A fingerprint mismatch rejects the whole batch.
    std::fs::write(&closed, "closed external and longer").unwrap();
    assert!(matches!(
        docs.apply_workspace_edit(&guard, &WorkspaceEdit { changes: vec![closed_edit.clone(), open_edit.clone()] }),
        Err(WorkspaceEditError::Conflict(path)) if path == closed
    ));
    assert_eq!(open_handle.borrow().text(), "open old");

    // Put the exact searched bytes back and retry on a fresh guard; both targets apply,
    // including the open buffer as a dirty document, without requiring a source tab.
    std::fs::write(&closed, "closed old").unwrap();
    let guard = docs.begin_project_workspace_edit(root).unwrap();
    assert_eq!(
        docs.apply_workspace_edit(
            &guard,
            &WorkspaceEdit {
                changes: vec![closed_edit.clone(), open_edit.clone()]
            }
        )
        .unwrap(),
        2
    );
    assert_eq!(std::fs::read_to_string(&closed).unwrap(), "closed new");
    assert_eq!(open_handle.borrow().text(), "open new");
    assert!(open_handle.borrow().is_dirty());
    assert_eq!(docs.undo_workspace_edit().unwrap(), 2);
    assert_eq!(std::fs::read_to_string(&closed).unwrap(), "closed old");
    assert_eq!(open_handle.borrow().text(), "open old");
}
