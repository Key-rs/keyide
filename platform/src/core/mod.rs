//! 平台核心：Application/Project 生命周期、日志诊断、遥测、更新与扫描策略。

pub mod application;
pub mod crash;
pub mod debug_log;
pub mod diagnostics;
pub mod installed_data;
pub mod logging;
pub mod project_trust;
pub mod readiness;
pub mod scan_policy;
pub mod telemetry;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod updater;
