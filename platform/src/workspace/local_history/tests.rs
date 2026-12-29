use std::path::PathBuf;

use futures::executor::block_on;

use crate::bus::MessageBus;
use crate::diff::{DiffContentRequest, DiffRequest, LOCAL_HISTORY_CONTENT_SOURCE};
use crate::tasks::CancelToken;
use crate::vfs::{FileKind, VfsService};

use super::*;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "keyide-platform-local-history-{}-{tag}",
            std::process::id()
        ));
        if path.exists() {
            std::fs::remove_dir_all(&path).ok();
        }
        std::fs::create_dir_all(&path).expect("创建测试目录");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.path).ok();
    }
}

fn vfs() -> VfsService {
    VfsService::new(MessageBus::new())
}

#[test]
fn records_vfs_changes_dedupes_renames_reverts_and_persists_history_and_labels() {
    let temp = TempDir::new("vfs");
    let root = temp.path.join("project");
    let state = temp.path.join("state");
    std::fs::create_dir_all(&root).expect("创建工程目录");
    let readme = root.join("README.md");
    std::fs::write(&readme, "one\n").expect("写基线文件");
    let vfs = vfs();
    let service = LocalHistoryService::open(
        Some(root.clone()),
        state.clone(),
        LocalHistoryLimits::default(),
        vfs.clone(),
    );
    assert_eq!(service.root(), Some(root.as_path()));
    let baseline = service.revisions(&readme);
    assert_eq!(baseline.len(), 1);
    assert_eq!(baseline[0].kind, HistoryChangeKind::Initial);
    assert_eq!(baseline[0].content, "one\n");
    let baseline_id = baseline[0].id;

    let mut events = service.event_stream();
    vfs.write_text(&readme, "two\n").expect("修改文件");
    let event = block_on(events.next()).expect("记录修改事件");
    assert_eq!(
        event,
        LocalHistoryEvent::RevisionRecorded {
            path: readme.clone(),
            revision_id: baseline_id + 1,
        }
    );
    let revisions = service.revisions(&readme);
    assert_eq!(revisions.len(), 2);
    assert_eq!(revisions[0].kind, HistoryChangeKind::Modified);
    assert_eq!(revisions[0].content, "two\n");
    assert_eq!(revisions[1].id, baseline_id);
    assert_eq!(revisions[1].content, "one\n");

    // 相同内容不产生重复版本。
    assert_eq!(
        service.record_snapshot_at(&readme, "two\n", HistoryChangeKind::Modified, 10),
        None
    );
    vfs.write_text(&readme, "two\n").expect("重复保存");
    assert_eq!(service.revisions(&readme).len(), 2);

    let created = root.join("new.txt");
    vfs.create_file(&created, "fresh\n").expect("创建文件");
    let created_revision = service.revisions(&created)[0].clone();
    assert_eq!(created_revision.kind, HistoryChangeKind::Created);
    assert_eq!(created_revision.content, "fresh\n");
    vfs.write_text(&created, "fresh two\n").expect("修改新文件");
    assert_eq!(
        service.revisions(&created)[0].kind,
        HistoryChangeKind::Modified
    );
    vfs.delete(&created).expect("删除文件");
    let deleted = service.revisions(&created);
    assert_eq!(deleted[0].kind, HistoryChangeKind::Deleted);
    assert_eq!(deleted[0].content, "");
    assert_eq!(deleted.len(), 3);

    // 重命名把历史迁移到新路径并记录重命名事件。
    let moved = root.join("MOVED.md");
    vfs.rename(&readme, &moved).expect("重命名文件");
    assert!(service.revisions(&readme).is_empty());
    let moved_revisions = service.revisions(&moved);
    assert_eq!(moved_revisions.len(), 2);
    assert!(
        moved_revisions
            .iter()
            .all(|revision| revision.path == moved)
    );
    assert_eq!(moved_revisions[0].content, "two\n");

    let content_source = service.content_source();
    assert_eq!(content_source.id(), LOCAL_HISTORY_CONTENT_SOURCE);
    assert_eq!(content_source.display_name(), "本地历史");
    let request = DiffContentRequest::local_history(&root, &moved, (baseline_id + 1).to_string());
    let cancel = CancelToken::new();
    assert_eq!(
        content_source
            .read(&request, &cancel)
            .expect("读取历史快照"),
        "two\n"
    );
    assert!(matches!(
        content_source.read(
            &DiffContentRequest::local_history(&root, &moved, "999"),
            &cancel
        ),
        Err(DiffError::ContentNotFound(_))
    ));
    assert!(matches!(
        content_source.read(
            &DiffContentRequest::local_history(&root, &moved, " "),
            &cancel
        ),
        Err(DiffError::ContentNotFound(_))
    ));
    cancel.cancel();
    assert_eq!(
        content_source.read(&request, &cancel),
        Err(DiffError::Cancelled)
    );

    let recent = service.recent_revisions(10);
    assert!(!recent.is_empty());
    assert!(recent.iter().any(|revision| revision.path == moved));
    assert!(recent.windows(2).all(|pair| {
        pair[0].timestamp_ms > pair[1].timestamp_ms
            || (pair[0].timestamp_ms == pair[1].timestamp_ms && pair[0].id > pair[1].id)
    }));

    let label = service
        .put_label_at("发布前", HistoryLabelKind::User, Some(0x112233), 50)
        .expect("创建用户标签");
    assert_eq!(label.id, 1);
    assert_eq!(service.labels().len(), 1);
    assert_eq!(service.labels()[0].name, "发布前");
    assert_eq!(
        service.put_label_at("   ", HistoryLabelKind::User, None, 51),
        None
    );

    let history_file = state.join("history.json");
    assert!(history_file.is_file(), "历史应持久化到状态目录");

    // 重新打开工程：历史、标签与最新内容去重都能保持。
    drop(service);
    let reopened = LocalHistoryService::open(
        Some(root.clone()),
        state.clone(),
        LocalHistoryLimits::default(),
        vfs.clone(),
    );
    let persisted = reopened.revisions(&moved);
    assert_eq!(persisted.len(), 2, "基线扫描不应重复记录相同内容");
    assert_eq!(persisted[0].content, "two\n");
    assert_eq!(reopened.labels()[0].name, "发布前");
    assert_eq!(
        reopened.revisions(&created)[0].kind,
        HistoryChangeKind::Deleted
    );

    reopened.clear();
    assert!(reopened.revisions(&moved).is_empty());
    assert!(reopened.labels().is_empty());
}

#[test]
fn limits_prune_revisions_files_total_bytes_and_labels_and_corrupt_storage_resets() {
    let temp = TempDir::new("limits");
    let root = temp.path.join("project");
    std::fs::create_dir_all(&root).expect("创建工程目录");
    let vfs = vfs();
    let service = LocalHistoryService::open(
        Some(root.clone()),
        temp.path.join("state-a"),
        LocalHistoryLimits {
            max_files: 2,
            max_revisions_per_file: 2,
            max_entry_bytes: 8,
            max_total_bytes: 64,
            max_labels: 2,
        },
        vfs.clone(),
    );
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    let c = root.join("c.txt");
    service.record_snapshot_at(&a, "11111111", HistoryChangeKind::Modified, 1);
    service.record_snapshot_at(&a, "22222222", HistoryChangeKind::Modified, 2);
    service.record_snapshot_at(&a, "33333333", HistoryChangeKind::Modified, 3);
    let a_revisions = service.revisions(&a);
    assert_eq!(a_revisions.len(), 2, "每文件版本上限");
    assert_eq!(a_revisions[0].content, "33333333");
    assert_eq!(a_revisions[1].content, "22222222");
    assert_eq!(
        service.record_snapshot_at(&a, "123456789", HistoryChangeKind::Modified, 4),
        None,
        "超过单文件大小上限的内容不记录"
    );
    service.record_snapshot_at(&b, "bbbb", HistoryChangeKind::Modified, 5);
    service.record_snapshot_at(&c, "cccc", HistoryChangeKind::Modified, 6);
    assert!(
        service.revisions(&a).is_empty(),
        "超过最大文件数时淘汰最旧文件"
    );
    assert_eq!(service.recent_revisions(10).len(), 2);
    assert!(!service.revisions(&b).is_empty());
    assert!(!service.revisions(&c).is_empty());

    // 标签上限：淘汰最早标签。
    service.put_label_at("one", HistoryLabelKind::User, None, 1);
    service.put_label_at("two", HistoryLabelKind::User, None, 2);
    service.put_label_at("three", HistoryLabelKind::User, None, 3);
    let labels = service.labels();
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[0].name, "three");
    assert_eq!(labels[1].name, "two");

    // 总字节上限：淘汰最旧快照，甚至整文件移除。
    let byte_service = LocalHistoryService::open(
        Some(root.clone()),
        temp.path.join("state-b"),
        LocalHistoryLimits {
            max_files: 10,
            max_revisions_per_file: 10,
            max_entry_bytes: 8,
            max_total_bytes: 12,
            max_labels: 10,
        },
        vfs.clone(),
    );
    let p1 = root.join("p1.txt");
    let p2 = root.join("p2.txt");
    byte_service.record_snapshot_at(&p1, "12345678", HistoryChangeKind::Modified, 1);
    byte_service.record_snapshot_at(&p2, "abcdefgh", HistoryChangeKind::Modified, 2);
    assert!(byte_service.revisions(&p1).is_empty());
    assert_eq!(byte_service.revisions(&p2)[0].content, "abcdefgh");

    // 损坏的持久化文件安全回退为空历史。
    let corrupt_state = temp.path.join("state-corrupt");
    std::fs::create_dir_all(&corrupt_state).expect("创建状态目录");
    std::fs::write(corrupt_state.join("history.json"), "{not json").expect("写坏文件");
    let corrupt = LocalHistoryService::open(
        Some(root.clone()),
        corrupt_state.clone(),
        LocalHistoryLimits::default(),
        vfs.clone(),
    );
    assert!(corrupt.recent_revisions(10).is_empty());
    assert!(corrupt.put_user_label("恢复").is_some());
    assert!(corrupt_state.join("history.json").is_file());
}

#[test]
fn open_with_ignored_dirs_skips_configured_directories_in_baseline() {
    let temp = TempDir::new("ignored-dirs");
    let root = temp.path.join("project");
    std::fs::create_dir_all(root.join("src")).expect("创建源码目录");
    std::fs::create_dir_all(root.join(".cache")).expect("创建缓存目录");
    std::fs::create_dir_all(root.join("node_modules")).expect("创建依赖目录");
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("写源码");
    std::fs::write(root.join(".cache/hidden.rs"), "fn hidden() {}\n").expect("写缓存文件");
    std::fs::write(root.join("node_modules/dep.rs"), "fn dep() {}\n").expect("写依赖文件");

    let service = LocalHistoryService::open_with_ignored_dirs(
        Some(root.clone()),
        temp.path.join("state"),
        LocalHistoryLimits::default(),
        vfs(),
        [".cache", "NODE_MODULES"],
    );
    assert!(!service.revisions(&root.join("src/main.rs")).is_empty());
    assert!(service.revisions(&root.join(".cache/hidden.rs")).is_empty());
    assert!(
        service
            .revisions(&root.join("node_modules/dep.rs"))
            .is_empty()
    );
}

#[test]
fn project_registers_local_history_service_and_diff_source_reads_snapshots() {
    use std::sync::Arc;

    use crate::application::Application;
    use crate::plugin::{Plugin, PluginDescriptor, PluginHost};

    struct WorkspaceDiskSource;

    impl DiffContentSource for WorkspaceDiskSource {
        fn id(&self) -> &'static str {
            "workspace"
        }

        fn read(
            &self,
            request: &DiffContentRequest,
            cancel: &CancelToken,
        ) -> Result<String, DiffError> {
            if cancel.is_cancelled() {
                return Err(DiffError::Cancelled);
            }
            std::fs::read_to_string(&request.path)
                .map_err(|error| DiffError::ContentNotFound(error.to_string()))
        }
    }

    struct WorkspaceSourcePlugin;

    impl Plugin for WorkspaceSourcePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("test.workspace-source", "Workspace Source", "0.1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            crate::diff::contribute_content_source(host, 0, Arc::new(WorkspaceDiskSource));
        }
    }

    let temp = TempDir::new("project");
    let root = temp.path.join("project");
    std::fs::create_dir_all(root.join("src")).expect("创建工程目录");
    let file = root.join("src/main.rs");
    std::fs::write(&file, "fn main() {}\n").expect("写源文件");
    let app = Application::new(temp.path.join("config"));
    crate::diff::declare_extensions(&app).expect("声明 Diff 内容来源扩展点");
    let report = app.load_plugins(&[&WorkspaceSourcePlugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let project = app.open_folder(&root).expect("打开工程");
    let history = project.local_history();
    let baseline = history.revisions(&file);
    assert_eq!(baseline.len(), 1);
    assert_eq!(baseline[0].kind, HistoryChangeKind::Initial);
    assert_eq!(baseline[0].content, "fn main() {}\n");
    assert!(
        app.config_dir()
            .join("LocalHistory")
            .join(project.id().to_string())
            .join("history.json")
            .is_file()
    );

    // 直接改磁盘（模拟当前工作区内容），历史快照与工作区比较得到结构化差异。
    std::fs::write(&file, "fn main() {\n    println!(\"hi\");\n}\n").expect("改源文件");
    let diff = project.diff();
    assert!(
        diff.source(LOCAL_HISTORY_CONTENT_SOURCE).is_some(),
        "Project DiffService 应包含 local-history 内容来源"
    );
    assert_eq!(
        diff.source(LOCAL_HISTORY_CONTENT_SOURCE)
            .map(|source| source.display_name()),
        Some("本地历史")
    );
    let request = DiffRequest::new(
        DiffContentRequest::local_history(&root, &file, baseline[0].id.to_string()),
        DiffContentRequest::workspace(&root, &file),
    );
    let result = diff
        .compare(request, &CancelToken::new())
        .expect("比较历史与工作区");
    assert_eq!(result.left.source, LOCAL_HISTORY_CONTENT_SOURCE);
    assert_eq!(result.right.source, "workspace");
    assert_eq!(result.left.text, "fn main() {}\n");
    assert!(result.right.text.contains("println!"));
    assert_eq!(result.change_count(), 1);
    assert_eq!(result.right.path, file, "请求路径应原样带入 DiffContent");

    // 通过项目 VFS 写入会触发自动记录。
    project
        .vfs()
        .write_text(&file, "fn main() { updated(); }\n")
        .expect("VFS 写文件");
    let revisions = history.revisions(&file);
    assert_eq!(revisions.len(), 2);
    assert_eq!(revisions[0].kind, HistoryChangeKind::Modified);
    assert_eq!(revisions[0].content, "fn main() { updated(); }\n");
    assert!(matches!(
        project.vfs().metadata(&file).map(|meta| meta.kind),
        Ok(FileKind::File)
    ));
}
