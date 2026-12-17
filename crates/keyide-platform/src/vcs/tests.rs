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
        Ok(format!("diff --git a/{} b/{0}\n+changed\n", path.display()))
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

    cancel.cancel();
    assert_eq!(detected.status(&base, &cancel), Err(VcsError::Cancelled));
    assert!(detect(&app, &base.join("other")).is_none());
    std::fs::remove_dir_all(&base).ok();
}
