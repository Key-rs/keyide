//! 运行/调试/测试共用的执行框架（P5）：运行配置、控制台缓冲与真实子进程管理。
//!
//! 进程的 stdout/stderr 读取与退出等待全部跑在 GPUI dedicated 任务上（D-P3），不建自管线程池；
//! 事件经无界通道暴露给前台实体消费。

mod config;
mod console;
mod process;

#[cfg(test)]
mod tests;

pub use config::{RunConfiguration, RunConfigurationList};
pub use console::{ConsoleBuffer, ConsoleLine, OutputStream};
pub use process::{ProcessError, ProcessEvent, ProcessEventStream, ProcessHandle, spawn_process};
