//! 本地历史基线的产品扫描策略；分析与搜索排除由用户的默认排除和工程配置独立管理。

use keyide_platform::Application;
use keyide_platform::scan_policy::WorkspaceScanPolicy;

/// 本地历史基线扫描忽略目录名（大小写不敏感；平台侧做归一化）。
pub const LOCAL_HISTORY_IGNORED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".idea",
    "node_modules",
    "target",
    "build",
    "dist",
];

pub fn default_policy() -> WorkspaceScanPolicy {
    WorkspaceScanPolicy::new()
        .with_local_history_ignored_dir_names(LOCAL_HISTORY_IGNORED_DIRS.iter().copied())
}

pub fn install(application: &Application) {
    application.services().register(default_policy());
}
