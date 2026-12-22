//! 根包皮肤渲染回归的测试壳：被测面板头实现在 `keyide_ui::api::tool_windows::dock::skin`。

#[cfg(test)]
pub mod header {
    pub use keyide_ui::api::tool_windows::dock::skin::chrome::header::*;
}

#[cfg(test)]
mod tests;
