//! 产品约定（PLG-3）：工程/测试/构建产物与默认适配器约定留在产品层，
//! 供产品核心与独立静态插件单元共享；平台内核不认识这些键或默认值。

use keyide_platform::debugger::DebugAdapterConfig;

/// 外部构建系统导入生成的编译数据库产物 key（CMake 等插件与工程导入共享）。
pub(crate) const COMPILE_COMMANDS_ARTIFACT_ID: &str = "compile_commands";
/// 工程设置：测试命令（测试 runner 提供者与设置页共享）。
pub const TEST_COMMAND_KEY: &str = "test.command";

/// 默认产品调试适配器（GDB DAP）：属于产品层默认约定，平台不内置。
pub fn gdb_adapter_config() -> DebugAdapterConfig {
    DebugAdapterConfig::new("gdb").with_args(["--interpreter=dap"])
}
