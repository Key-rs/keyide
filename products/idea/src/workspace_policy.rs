//! 本地历史基线的产品扫描策略；分析与搜索排除由用户的默认排除和工程配置独立管理。

use keyide_platform::Application;
use keyide_platform::language::analysis_exclusions;
use keyide_platform::scan_policy::WorkspaceScanPolicy;

/// Community AnalysisIgnoreDefaults. Distinct from the local-history baseline.
const ANALYSIS_EXCLUSION_PATTERNS: &[&str] = &[
    ".ccache",
    ".git",
    ".hg",
    ".jj",
    ".mypy_cache",
    ".next",
    ".parcel-cache",
    ".pnpm-store",
    ".pytest_cache",
    ".ruff_cache",
    ".svn",
    ".tox",
    ".venv",
    ".yarn",
    "CVS",
    "__pycache__",
    "node_modules",
    "/.cache/",
    "/.gradle/",
    "/bin/",
    "/dist/",
    "/obj/",
    "/out/",
    "/target/",
    "/venv/",
];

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
        .with_build_script_ignored_components([".git", ".idea"])
}

pub fn install(application: &Application) {
    application.services().register(default_policy());
    analysis_exclusions::register_defaults(
        application.settings_service(),
        ANALYSIS_EXCLUSION_PATTERNS
            .iter()
            .map(|&pattern| pattern.to_owned())
            .collect(),
    )
    .expect("register product analysis exclusions");
}
