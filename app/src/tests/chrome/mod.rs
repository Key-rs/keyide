//! 窗口装饰：标题栏、状态栏、边缘竖条。
//!
//! 都只接具体输入（字符串、停靠区句柄），不接 `Workspace`，这样 `chrome` 与 `workspace`
//! 之间不存在双向依赖（CONVENTIONS.md §2）。

pub mod rail;
pub mod status_bar;
pub mod title_bar;
