//! 进程重启服务：用当前可执行文件、原始参数与环境重新启动一个新实例。
//! 由 UI 在用户确认“重启”后调用，调用方负责随后退出当前实例。

use std::process::Command;

/// 启动新的 KeyIDE 进程。成功返回表示新进程已创建；当前进程仍由调用方退出。
pub fn relaunch_current_process() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("无法定位当前 KeyIDE 可执行文件: {error}"))?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut command = Command::new(&executable);
    command.args(args);
    command.envs(std::env::vars_os());
    if let Ok(cwd) = std::env::current_dir() {
        command.current_dir(cwd);
    }
    command
        .spawn()
        .map(drop)
        .map_err(|error| format!("重启 KeyIDE 失败: {error}"))
}
