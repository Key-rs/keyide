//! 运行/调试/测试共用的执行框架（P5）：运行配置、控制台缓冲与统一子进程管理。
//!
//! `ProcessService::spawn` 的 stdout/stderr 读取与退出等待跑在 GPUI dedicated 任务上（D-P3），
//! 事件经无界通道暴露给前台实体消费；同步 `run_capture` 为阻塞 trait 调用方使用一次性 IO 线程，
//! 超时/退出统一由 Condvar 通知，不做 sleep 轮询。

mod config;
mod console;
mod process;

#[cfg(test)]
mod tests;

pub use config::{RunConfiguration, RunConfigurationList};
pub use console::{ConsoleBuffer, ConsoleLine, OutputStream};
pub use process::{
    ProcessConfig, ProcessEncoding, ProcessError, ProcessEvent, ProcessEventStream, ProcessExit,
    ProcessExitReason, ProcessHandle, ProcessIo, ProcessLaunch, ProcessOutput, ProcessService,
    ProcessStdio, spawn_process,
};
