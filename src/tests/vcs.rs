//! VCS 运行时（UIF-7 阶段 3g 起迁入 `keyide-plugin-git`；根包保留薄 re-export 与集成测试）。

#[allow(unused_imports)]
pub use keyide_plugin_git::*;

#[cfg(test)]
use keyide_platform::diff::TextDiffOptions;
#[cfg(test)]
use keyide_platform::vcs::{self, VcsProvider};
#[cfg(test)]
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::Arc;

#[cfg(test)]
#[path = "vcs/tests.rs"]
mod tests;
