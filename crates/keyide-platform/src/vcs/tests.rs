use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::plugin::{Plugin, PluginDescriptor};

struct FakeVcs;

impl VcsProvider for FakeVcs {
    fn id(&self) -> &'static str {
        "fake-vcs"
    }

    fn display_name(&self) -> &'static str {
        "Fake VCS"
    }

    fn can_handle(&self, root: &Path) -> bool {
        root.join("fake.vcs").exists()
    }

    fn status(&self, root: &Path, cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        if cancel.is_cancelled() {
            return Err(VcsError::Cancelled);
        }
        Ok(VcsChangeList {
            root: root.to_path_buf(),
            branch: Some("main".into()),
            changes: vec![
                VcsChange::new(root.join("changed.rs"), FileStatus::Modified),
                VcsChange::new(root.join("new.rs"), FileStatus::Untracked),
            ],
        })
    }

    fn diff(&self, _root: &Path, path: &Path, cancel: &CancelToken) -> Result<String, VcsError> {
        if cancel.is_cancelled() {
            return Err(VcsError::Cancelled);
        }
        Ok(format!(
            "--- a/{}\n+++ b/{0}\n@@ -1 +1 @@\n+changed\n",
            path.display()
        ))
    }
}

struct FakePlugin(Arc<dyn VcsProvider>);

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-vcs", "Fake VCS", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute(host, 0, self.0.clone());
    }
}

#[test]
fn file_status_markers_are_stable() {
    assert_eq!(FileStatus::Modified.marker(), 'M');
    assert_eq!(FileStatus::Added.marker(), 'A');
    assert_eq!(FileStatus::Deleted.marker(), 'D');
    assert_eq!(FileStatus::Untracked.marker(), '?');
    assert_eq!(FileStatus::Renamed.marker(), 'R');
    assert_eq!(FileStatus::Conflicted.marker(), 'U');
}

#[test]
fn plugin_contributed_vcs_provider_is_detected_and_returns_changes_and_diff() {
    let base = std::env::temp_dir().join(format!("keyide-vcs-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    std::fs::create_dir_all(&base).expect("建临时目录");
    std::fs::write(base.join("fake.vcs"), "1").expect("写标记");

    let app = Application::new(base.join("config"));
    app.extensions().declare(&VCS_EP).expect("声明 VCS 扩展点");
    let provider: Arc<dyn VcsProvider> = Arc::new(FakeVcs);
    let report = app.load_plugins(&[&FakePlugin(provider)]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let detected = detect(&app, &base).expect("检测到 fake VCS");
    assert_eq!(detected.id(), "fake-vcs");
    assert_eq!(detected.display_name(), "Fake VCS");
    let cancel = CancelToken::new();
    let status = detected.status(&base, &cancel).expect("状态");
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.changes.len(), 2);
    assert_eq!(status.changes[1].status, FileStatus::Untracked);
    let diff = detected
        .diff(&base, &PathBuf::from("changed.rs"), &cancel)
        .expect("diff");
    assert!(diff.contains("+changed"));

    assert!(matches!(
        detected.file_content(&base, &PathBuf::from("changed.rs"), "HEAD", &cancel),
        Err(VcsError::Unsupported(_))
    ));
    cancel.cancel();
    assert_eq!(detected.status(&base, &cancel), Err(VcsError::Cancelled));
    assert!(detect(&app, &base.join("other")).is_none());
    std::fs::remove_dir_all(&base).ok();
}

struct NestedFakeVcs;

impl VcsProvider for NestedFakeVcs {
    fn id(&self) -> &'static str {
        "nested-vcs"
    }

    fn display_name(&self) -> &'static str {
        "Nested VCS"
    }

    fn can_handle(&self, root: &Path) -> bool {
        root.join("nested.vcs").exists()
    }

    fn status(&self, root: &Path, _cancel: &CancelToken) -> Result<VcsChangeList, VcsError> {
        Ok(VcsChangeList::empty(root))
    }

    fn diff(&self, _root: &Path, _path: &Path, _cancel: &CancelToken) -> Result<String, VcsError> {
        Ok(String::new())
    }

    fn capabilities(&self) -> VcsCapabilities {
        VcsCapabilities {
            stage: true,
            commit: true,
            ..Default::default()
        }
    }
}

struct MultiVcsPlugin(Vec<Arc<dyn VcsProvider>>);

impl Plugin for MultiVcsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.multi-vcs", "Multi VCS", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        for (index, provider) in self.0.iter().enumerate() {
            contribute(
                host,
                i32::try_from(index).unwrap_or(i32::MAX),
                provider.clone(),
            );
        }
    }
}

#[test]
fn root_map_maps_multiple_vcs_roots_and_unversioned_folders() {
    let base = std::env::temp_dir().join(format!("keyide-vcs-roots-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let nested = root.join("vendor");
    std::fs::create_dir_all(&nested).expect("创建临时目录");
    std::fs::write(root.join("fake.vcs"), "1").expect("写根标记");
    std::fs::write(nested.join("nested.vcs"), "1").expect("写嵌套标记");

    let app = Application::new(base.join("config"));
    app.extensions().declare(&VCS_EP).expect("声明 VCS 扩展点");
    let providers: Vec<Arc<dyn VcsProvider>> = vec![Arc::new(FakeVcs), Arc::new(NestedFakeVcs)];
    let report = app.load_plugins(&[&MultiVcsPlugin(providers)]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let map = VcsRootMap::detect_for_roots(&app, &root, std::slice::from_ref(&nested));
    assert_eq!(map.roots().len(), 2);
    assert_eq!(map.roots_of("fake-vcs").len(), 1);
    assert_eq!(map.roots_of("nested-vcs").len(), 1);
    assert_eq!(
        map.provider_for(&root.join("src/main.rs")),
        Some("fake-vcs")
    );
    assert_eq!(
        map.provider_for(&nested.join("lib.rs")),
        Some("nested-vcs"),
        "最长目录前缀决定文件归属"
    );
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).expect("创建普通目录");
    let plain_map = VcsRootMap::detect(&app, &plain);
    assert!(plain_map.roots().is_empty());
    assert_eq!(plain_map.mappings().len(), 1);
    assert_eq!(plain_map.mappings()[0].vcs, None);
    assert_eq!(plain_map.provider_for(&plain.join("a.txt")), None);

    let mut manager = ChangeListManager::new(&root, "更改");
    assert_eq!(manager.active_list_id(), DEFAULT_CHANGE_LIST_ID);
    assert_eq!(manager.lists().len(), 1);
    assert_eq!(manager.lists()[0].name, "更改");
    let id = manager.create_list("功能", true).expect("创建变更列表");
    assert_eq!(manager.active_list_id(), id);
    assert!(manager.create_list("功能", false).is_err());
    assert!(manager.create_list("  ", false).is_err());
    manager.move_to_list(&[root.join("src/lib.rs")], &id);
    assert_eq!(manager.move_to_list(&[root.join("src/lib.rs")], &id), 0);
    assert!(manager.rename_list(&id, "重构").is_ok());
    assert!(manager.remove_list(DEFAULT_CHANGE_LIST_ID).is_err());
    assert!(manager.remove_list(&id).is_ok());
    assert_eq!(manager.active_list_id(), DEFAULT_CHANGE_LIST_ID);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn change_list_manager_preserves_inclusion_across_refreshes_and_emits_events() {
    use futures::executor::block_on;

    let root = PathBuf::from("workspace");
    let mut manager = ChangeListManager::new(&root, "更改");
    let mut events = manager.event_stream();
    let a = root.join("a.rs");
    let b = root.join("b.rs");
    let c = root.join("c.rs");

    manager.apply_status(VcsChangeList {
        root: root.clone(),
        branch: Some("main".into()),
        changes: vec![
            VcsChange::new(&a, FileStatus::Modified),
            VcsChange::new(&b, FileStatus::Untracked),
        ],
    });
    assert_eq!(manager.branch(), Some("main"));
    assert_eq!(manager.changes().len(), 2);
    assert_eq!(manager.included_paths(), vec![a.clone(), b.clone()]);
    assert_eq!(
        block_on(events.next()),
        Some(ChangeListEvent::Refreshed {
            version: 1,
            branch: Some("main".into()),
            change_count: 2,
        })
    );

    assert!(manager.set_included(&b, false));
    assert!(!manager.set_included(&b, false), "重复设置不产生事件");
    assert_eq!(
        block_on(events.next()),
        Some(ChangeListEvent::InclusionChanged {
            version: 2,
            path: b.clone(),
            included: false,
        })
    );
    assert!(!manager.is_included(&b));
    assert_eq!(manager.toggle_included(&b), Some(true));
    assert_eq!(
        block_on(events.next()),
        Some(ChangeListEvent::InclusionChanged {
            version: 3,
            path: b.clone(),
            included: true,
        })
    );
    manager.set_included(&b, false);
    let _ = block_on(events.next());

    // b 仍在变更中应保持未勾选；新文件 c 默认勾选；消失的 a 被清理。
    manager.apply_status(VcsChangeList {
        root: root.clone(),
        branch: Some("dev".into()),
        changes: vec![
            VcsChange::new(&b, FileStatus::Modified),
            VcsChange::new(&c, FileStatus::Added),
        ],
    });
    assert_eq!(manager.changes().len(), 2);
    assert!(!manager.is_included(&b), "刷新后保留用户取消勾选状态");
    assert!(manager.is_included(&c), "新变更默认勾选");
    assert_eq!(manager.included_paths(), vec![c.clone()]);
    assert!(!manager.set_included(&a, true), "已消失文件不可勾选");
    assert_eq!(
        block_on(events.next()),
        Some(ChangeListEvent::Refreshed {
            version: 5,
            branch: Some("dev".into()),
            change_count: 2,
        })
    );

    // 多变更列表：移动后刷新保留归属，移除列表把变更移回默认列表。
    let list_id = manager.create_list("功能", true).expect("创建列表");
    assert_eq!(manager.move_to_list(std::slice::from_ref(&c), &list_id), 1);
    assert!(
        manager
            .lists()
            .iter()
            .any(|list| list.id == list_id && list.changes.len() == 1 && list.changes[0].path == c)
    );
    manager.apply_status(VcsChangeList {
        root: root.clone(),
        branch: Some("dev".into()),
        changes: vec![
            VcsChange::new(&b, FileStatus::Modified),
            VcsChange::new(&c, FileStatus::Modified),
        ],
    });
    assert!(
        manager
            .lists()
            .iter()
            .find(|list| list.id == list_id)
            .is_some_and(|list| list.changes.len() == 1),
        "刷新后保留 c 所在的自定义列表"
    );
    assert!(manager.remove_list(&list_id).is_ok());
    assert_eq!(manager.active_list_id(), DEFAULT_CHANGE_LIST_ID);
    assert_eq!(manager.changes().len(), 2);
    assert_eq!(
        manager.set_all_included(true),
        1,
        "只有此前取消勾选的 b 需要恢复"
    );
    assert_eq!(manager.included_changes().len(), 2);
    assert_eq!(manager.set_all_included(false), 2);
    assert!(manager.included_changes().is_empty());
}
