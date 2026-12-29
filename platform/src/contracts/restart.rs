//! 进程重启服务：用当前可执行文件重新打开首页，不重放此前的项目参数。
//! 由 UI 在用户确认“重启”后调用，调用方负责随后退出当前实例。

use std::process::Command;

/// 启动新的 KeyIDE 进程。成功返回表示新进程已创建；当前进程仍由调用方退出。
pub fn relaunch_current_process() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("无法定位当前 KeyIDE 可执行文件: {error}"))?;
    Command::new(executable)
        .arg("--welcome")
        .spawn()
        .map(drop)
        .map_err(|error| format!("重启 KeyIDE 失败: {error}"))
}
