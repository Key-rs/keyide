//! 工作区 Diff 内容来源薄适配（F-8.2 起实现位于 `keyide_platform::diff`）。

use std::sync::Arc;

use keyide_platform::application::Application;
use keyide_platform::diff::{DIFF_CONTENT_SOURCE_EP, DiffContentSourceContribution};
use keyide_platform::plugin::PluginId;

pub(crate) use keyide_platform::diff::WorkspaceContentSource;

/// 注册产品内置 Diff 内容来源：声明扩展点并贡献工作区来源。
pub(crate) fn declare_extensions(application: &Application) {
    if let Err(error) = keyide_platform::diff::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Diff 内容来源扩展点声明失败: {error}"));
    }
    if let Err(error) = application.extensions().register(
        &DIFF_CONTENT_SOURCE_EP,
        PluginId("core"),
        0,
        DiffContentSourceContribution::new(Arc::new(WorkspaceContentSource)),
    ) {
        keyide_platform::debug_log::error(format!("工作区 Diff 内容来源注册失败: {error}"));
    }
}

#[cfg(test)]
#[path = "diff/tests.rs"]
mod tests;
