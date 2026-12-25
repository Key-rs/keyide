//! 工作区扫描策略（中性配置）：索引/本地历史等全量扫描跳过哪些目录名。
//!
//! 平台默认空表，不认识 `.git`、`node_modules`、`build` 等具体生态目录；产品或插件
//! 通过 `Application::services().register(WorkspaceScanPolicy)` 注入自己的策略。

/// 目录名忽略规则（按 ASCII 大小写不敏感匹配）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceScanPolicy {
    index_ignored_dir_names: Vec<String>,
    local_history_ignored_dir_names: Vec<String>,
    build_script_ignored_components: Vec<String>,
}

impl WorkspaceScanPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_index_ignored_dir_names(
        mut self,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.index_ignored_dir_names = normalize_dir_names(names);
        self
    }

    pub fn with_local_history_ignored_dir_names(
        mut self,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.local_history_ignored_dir_names = normalize_dir_names(names);
        self
    }

    pub fn with_build_script_ignored_components(
        mut self,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.build_script_ignored_components = names.into_iter().map(Into::into).collect();
        self
    }

    /// Exact component matching: names such as `.metadata` must not match `.metadata-backup`.
    pub fn is_build_script_ignored(&self, relative: &std::path::Path) -> bool {
        relative.components().any(|component| {
            self.build_script_ignored_components
                .iter()
                .any(|name| component.as_os_str() == name.as_str())
        })
    }

    pub fn index_ignored_dir_names(&self) -> &[String] {
        &self.index_ignored_dir_names
    }

    pub fn local_history_ignored_dir_names(&self) -> &[String] {
        &self.local_history_ignored_dir_names
    }

    pub fn is_index_ignored_dir(&self, name: &str) -> bool {
        self.index_ignored_dir_names
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(name))
    }

    pub fn is_local_history_ignored_dir(&self, name: &str) -> bool {
        self.local_history_ignored_dir_names
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(name))
    }
}

fn normalize_dir_names(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = name.into().trim().to_ascii_lowercase();
        if !name.is_empty() && !out.iter().any(|existing| existing == &name) {
            out.push(name);
        }
    }
    out
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(WorkspaceScanPolicy::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_is_empty_and_normalization_trims_lowercases_and_dedupes() {
        let empty = WorkspaceScanPolicy::new();
        assert!(empty.index_ignored_dir_names().is_empty());
        assert!(empty.local_history_ignored_dir_names().is_empty());
        assert!(!empty.is_index_ignored_dir("node_modules"));
        assert!(!empty.is_local_history_ignored_dir("build"));

        let policy = WorkspaceScanPolicy::new()
            .with_index_ignored_dir_names([" .Cache ", "cache", " CACHE ", "", "vendor"])
            .with_local_history_ignored_dir_names(["Out", "out", "tmp"]);
        assert_eq!(
            policy.index_ignored_dir_names(),
            [".cache", "cache", "vendor"]
        );
        assert_eq!(policy.local_history_ignored_dir_names(), ["out", "tmp"]);
        assert!(policy.is_index_ignored_dir(".CACHE"));
        assert!(policy.is_index_ignored_dir("cache"));
        assert!(!policy.is_index_ignored_dir("out"));
        assert!(policy.is_local_history_ignored_dir("OUT"));
    }
}
