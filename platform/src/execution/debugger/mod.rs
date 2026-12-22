//! 调试器框架（P5）：DAP 客户端/服务器与中性调试模型（断点、栈帧、作用域、变量、单步）。
//!
//! 协议细节（`type:request/response/event` JSON）只住在 `client.rs` 转换层；对外只暴露中性类型。
//! 适配器进程的 stdin/stdout/stderr 阻塞 IO 跑在 GPUI dedicated 任务上（D-P3）。

mod adapters;
mod breakpoints;
mod client;
mod server;
mod types;

#[cfg(test)]
mod tests;

pub(crate) use adapters::install_contribution_sink;
pub use adapters::{
    DEBUG_ADAPTER_EP, DebugAdapterDescriptor, adapters, contribute_adapter, declare_extensions,
};
pub use breakpoints::{BreakpointEvent, BreakpointEventStream, BreakpointService};
pub use client::{DapClient, DebugEventStream};
pub use server::DapServer;
pub use types::{
    Breakpoint, DebugAdapterConfig, DebugAttachConfig, DebugClientInfo, DebugError, DebugEvent,
    DebugFuture, DebugLaunchConfig, DebugReverseRequestHandler, EvaluateResult, Scope,
    SourceBreakpoint, StackFrame, StoppedEvent, ThreadInfo, Variable,
};
