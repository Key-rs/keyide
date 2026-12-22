//! 任务状态运行时入口（F-8）：实现已迁入 `keyide_ui::api::runtime::task_status`。

#[allow(unused_imports)]
pub use keyide_ui::api::runtime::task_status::TaskStatusRuntime;

#[cfg(test)]
#[path = "task_status/tests.rs"]
mod tests;
