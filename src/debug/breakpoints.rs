//! 断点持久化模型（INF-P1.1b）：条件/日志/命中条件与异常断点过滤。
//!
//! 运行时状态与事件由平台 `debugger::BreakpointService` 提供；这里保留产品模块导出名，
//! 设置 schema 直接以该服务作为 `debug.breakpoints` 的可序列化值。

pub use keyide_platform::debugger::BreakpointService as DebugBreakpoints;
