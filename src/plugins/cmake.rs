//! CMake 插件（UIF-7 起独立 crate）：CMake 外部系统导入实现与 `targets` 工具窗口描述符；
//! 后续 Targets 面板 UI 迁入本插件。

pub use keyide_plugin_cmake::*;

#[cfg(test)]
#[path = "cmake_sync_tests.rs"]
mod cmake_sync_tests;
