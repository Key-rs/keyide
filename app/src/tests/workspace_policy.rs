//! 产品工作区分析排除与本地历史基线集成回归。

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use gpui_kit::TestAppContext;

    use keyide_product_idea::workspace_policy::default_policy;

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
    fn default_policy_keeps_local_history_ignores_separate_from_analysis() {
        let policy = default_policy();
        assert!(
            !policy.is_index_ignored_dir(".git"),
            "不要覆盖可编辑的分析排除规则"
        );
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
        assert!(index.file(&root.join("target/generated.rs")).is_none());
        assert!(index.file(&root.join("build/out.rs")).is_some());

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
