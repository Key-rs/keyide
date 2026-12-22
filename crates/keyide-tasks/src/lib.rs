//! keyide 后台任务执行层（Phase 5c 物理拆分）：经 `keyide_base::runtime::Runtime`
//! 调度的 `TaskService` 与任务分组/取消/进度模型；依赖基础契约层与 futures，不依赖平台业务模块。

pub mod tasks;

#[cfg(test)]
mod test_runtime;
