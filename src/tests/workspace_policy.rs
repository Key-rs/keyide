//! 产品默认工作区扫描策略：跳过 VCS 元数据、依赖/构建/IDE 目录。
//!
//! 平台 `WorkspaceScanPolicy` 默认空表；本产品在这里提供 IDEA 参考产品的目录忽略列表，
//! 经 Application 服务注入索引全量扫描与本地历史基线扫描。

use keyide_platform::Application;
use keyide_platform::scan_policy::WorkspaceScanPolicy;

/// 索引全量扫描跳过的目录（与旧平台内置列表保持一致）。
pub(crate) const INDEX_IGNORED_DIRS: &[&str] = &[".git", ".hg", ".svn", "node_modules"];

/// 本地历史基线扫描跳过的目录（与旧平台内置列表保持一致）。
pub(crate) const LOCAL_HISTORY_IGNORED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".idea",
    "node_modules",
    "target",
    "build",
    "dist",
];

pub(crate) fn default_policy() -> WorkspaceScanPolicy {
    WorkspaceScanPolicy::new()
        .with_index_ignored_dir_names(INDEX_IGNORED_DIRS.iter().copied())
        .with_local_history_ignored_dir_names(LOCAL_HISTORY_IGNORED_DIRS.iter().copied())
}

pub(crate) fn install(application: &Application) {
    application.services().register(default_policy());
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use gpui_kit::TestAppContext;

    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "keyide-workspace-policy-{}-{}-{tag}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("建临时工程根");
        root
    }

    fn write_file(root: &std::path::Path, relative: &str, text: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("建父目录");
        }
        std::fs::write(path, text).expect("写测试文件");
    }

    #[test]
    fn default_policy_keeps_previous_product_ignore_lists() {
        let policy = default_policy();
        for name in [".git", ".hg", ".svn", "node_modules"] {
            assert!(policy.is_index_ignored_dir(name), "索引应跳过 {name}");
        }
        assert!(!policy.is_index_ignored_dir("build"));
        for name in [
            ".git",
            ".hg",
            ".svn",
            ".idea",
            "node_modules",
            "target",
            "build",
            "dist",
        ] {
            assert!(
                policy.is_local_history_ignored_dir(name),
                "本地历史基线应跳过 {name}"
            );
        }
        assert!(!policy.is_local_history_ignored_dir("src"));
    }

    #[gpui_kit::test]
    fn product_bootstrap_injects_policy_into_real_index_and_local_history(cx: &mut TestAppContext) {
        let base = temp_root("integration");
        let root = base.join("project");
        let config = base.join("config");
        write_file(&root, "src/main.rs", "fn main() {}\n");
        write_file(&root, ".git/meta.rs", "fn git_meta() {}\n");
        write_file(&root, "node_modules/dep.rs", "fn dep() {}\n");
        write_file(&root, "target/generated.rs", "fn generated() {}\n");
        write_file(&root, "build/out.rs", "fn built() {}\n");

        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配产品工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| {
            crate::workspace_runtime::active_project(cx)
                .expect("工程")
                .clone()
        });
        let index = project.index();
        assert!(index.file(&root.join("src/main.rs")).is_some());
        assert!(
            index.file(&root.join(".git/meta.rs")).is_none(),
            "产品索引策略应跳过 .git"
        );
        assert!(
            index.file(&root.join("node_modules/dep.rs")).is_none(),
            "产品索引策略应跳过 node_modules"
        );

        let history = project.local_history();
        assert!(!history.revisions(&root.join("src/main.rs")).is_empty());
        assert!(history.revisions(&root.join(".git/meta.rs")).is_empty());
        assert!(
            history
                .revisions(&root.join("node_modules/dep.rs"))
                .is_empty()
        );
        assert!(
            history
                .revisions(&root.join("target/generated.rs"))
                .is_empty()
        );
        assert!(history.revisions(&root.join("build/out.rs")).is_empty());
        std::fs::remove_dir_all(&base).ok();
    }
}
