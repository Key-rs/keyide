use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use super::*;

fn documents(root: &Path) -> DocumentService {
    DocumentService::with_storage(
        VfsService::new(MessageBus::new()),
        DocumentLimits::default(),
        Some(RecoveryStore::new(root.to_path_buf())),
    )
}

#[test]
fn recovers_after_process_exit_without_running_destructors() {
    const FIXTURE: &str = "KEYIDE_RECOVERY_EXIT_FIXTURE";
    if let Some(base) = std::env::var_os(FIXTURE) {
        let base = PathBuf::from(base);
        let config = base.join("data");
        let application = crate::Application::new(&config);
        let project = application.open_folder(&base.join("project")).unwrap();
        let drafts = config.join("recovery").join(project.id().to_string());
        let documents = project.documents();
        let path = project.root().unwrap().join("note.txt");
        documents.open(&path).unwrap();
        documents.set_text(&path, "first draft\n").unwrap();
        documents.set_text(&path, "latest draft\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let durable = fs::read_dir(&drafts)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .flat_map(|entry| fs::read_dir(entry.path()).into_iter().flatten())
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "draft"))
                .filter_map(|entry| fs::read_to_string(entry.path()).ok())
                .any(|bytes| bytes.contains("latest draft"));
            if durable {
                // Do not drain the queue or drop the service/lease gracefully.
                std::process::exit(0);
            }
            assert!(
                Instant::now() < deadline,
                "background recovery did not persist the draft"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir(&root).unwrap();
    let original = root.join("note.txt");
    fs::write(&original, "\u{feff}disk\r\n").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            concat!(
                module_path!(),
                "::recovers_after_process_exit_without_running_destructors"
            )
            .strip_prefix("keyide_platform::")
            .unwrap(),
        ])
        .env(FIXTURE, dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(fs::read_to_string(&original).unwrap(), "\u{feff}disk\r\n");
    let application = crate::Application::new(dir.path().join("data"));
    assert!(application.project_has_recoverable_documents(&root));
    let project = application.open_folder(&root).unwrap();
    let original = project.root().unwrap().join("note.txt");
    let recovered = project.documents();
    assert_eq!(recovered.recovery_paths(), vec![original.clone()]);
    let doc = recovered.open(&original).unwrap();
    assert!(doc.borrow().was_recovered());
    assert!(doc.borrow().is_dirty());
    assert_eq!(doc.borrow().text(), "latest draft\n");
    recovered.save(&original).unwrap();
    assert_eq!(
        fs::read_to_string(&original).unwrap(),
        "\u{feff}latest draft\r\n"
    );
    drop(recovered);
    drop(project);
    assert!(!application.project_has_recoverable_documents(&root));
}

#[test]
fn ambiguous_disk_contents_allow_a_copy_not_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let drafts = dir.path().join("recovery");
    let modified = dir.path().join("modified.txt");
    let removed = dir.path().join("removed.txt");
    for path in [&modified, &removed] {
        fs::write(path, "base").unwrap();
        let service = documents(&drafts);
        service.open(path).unwrap();
        service.set_text(path, "edited").unwrap();
    }
    fs::write(&modified, "disk").unwrap();
    fs::remove_file(&removed).unwrap();
    let service = documents(&drafts);
    assert_eq!(
        service.recovery_paths(),
        [modified.clone(), removed.clone()]
    );
    for path in [&modified, &removed] {
        let handle = service.open(path).unwrap();
        assert!(handle.borrow().recovery_conflicts_with_disk());
        assert!(matches!(
            service.save(path),
            Err(DocumentError::Conflict { .. })
        ));
        assert_eq!(handle.borrow().text(), "edited");
        assert!(handle.borrow().is_dirty());
    }
    let copy = dir.path().join("copy.txt");
    service.save_copy(&modified, &copy).unwrap();
    assert_eq!(fs::read_to_string(&copy).unwrap(), "edited");
    assert!(service.save_copy(&removed, &copy).is_err());
    assert_eq!(fs::read_to_string(&modified).unwrap(), "disk");
    assert!(!removed.exists());
    service.discard_recovery(&modified).unwrap();
    service.close(&modified);
    drop(service);
    let next = documents(&drafts);
    assert_eq!(next.recovery_paths(), vec![removed]);
    assert_eq!(next.open(&modified).unwrap().borrow().text(), "disk");
}

#[test]
fn a_live_writer_is_not_recovered_by_another_instance() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.txt");
    let drafts = dir.path().join("recovery");
    fs::write(&path, "base").unwrap();
    let before = documents(&drafts);
    before.open(&path).unwrap();
    before.set_text(&path, "draft").unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if fs::read_dir(&drafts)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .flat_map(|entry| fs::read_dir(entry.path()).into_iter().flatten())
            .filter_map(Result::ok)
            .any(|file| file.path().extension().is_some_and(|ext| ext == "draft"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "live service did not persist the draft"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let live_peer = documents(&drafts);
    assert!(live_peer.recovery_paths().is_empty());
    assert_eq!(live_peer.open(&path).unwrap().borrow().text(), "base");
    drop(live_peer);
    drop(before);
    assert_eq!(documents(&drafts).recovery_paths(), vec![path]);
}
