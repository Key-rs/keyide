//! 产品窗口运行时选项：语言运行时选项、默认调试适配器与调试适配器命令环境变量。

use keyide_ui::api::runtime::workspace::WorkspaceRuntimeOptions;

pub fn workspace_runtime_options() -> WorkspaceRuntimeOptions {
    WorkspaceRuntimeOptions {
        language: crate::language::product_options(),
        debug_default_adapter: crate::product_conventions::gdb_adapter_config(),
        debug_adapter_command_env: Some("KEYIDE_DAP_SERVER"),
    }
}
