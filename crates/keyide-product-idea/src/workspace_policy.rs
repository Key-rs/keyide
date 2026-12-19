//! 产品默认工作区扫描策略：VCS 元数据、依赖/构建/IDE 目录。
//!
//! 平台 `WorkspaceScanPolicy` 默认空表；产品在这里提供参考产品的忽略目录列表并注入
//! Application 服务，供索引与本地历史基线扫描使用。

use keyide_platform::Application;
use keyide_platform::scan_policy::WorkspaceScanPolicy;

/// 索引全量扫描忽略目录名（大小写不敏感；平台侧做归一化）。
pub const INDEX_IGNORED_DIRS: &[&str] = &[".git", ".hg", ".svn", "node_modules"];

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
        .with_index_ignored_dir_names(INDEX_IGNORED_DIRS.iter().copied())
        .with_local_history_ignored_dir_names(LOCAL_HISTORY_IGNORED_DIRS.iter().copied())
}

pub fn install(application: &Application) {
    application.services().register(default_policy());
}
