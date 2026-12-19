//! 直接使用 `gpui` 的唯一隔离适配层（UIF-0 骨架，当前无例外）。
//!
//! 默认所有 UI 实现只用 `gpui_kit` 公开 API。只有满足计划 §0.3 例外条件（gpui-kit 无法实现目标
//! 功能/效果/性能/可访问性，且上游补 gpui-kit 不可行或排期不允许）时，才允许在本目录写最小
//! `gpui` 适配；每个文件必须先在计划 §10.2「gpui 例外登记表」登记，并同步
//! `crates/keyide-ui/src/boundary_tests.rs` 的 `REGISTERED_GPUI_EXT_FILES`。
//!
//! 约束：
//! - 对外只暴露 `keyide-ui` 自己的稳定类型/句柄，不把 `gpui` 类型泄漏到平台/产品/插件契约；
//! - 优先评估并上游补 gpui-kit；例外必须有行为/视觉/边界测试与上游化/移除条件；
//! - `keyide-platform`、`keyide-product-*`、根包 `src/` 不得直接依赖/导入 `gpui`。
