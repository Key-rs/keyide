//! 平台稳定契约：命令、文件类型、设置页、主题、键位、对话框、通知与 UI 平台模型等中性 API。

pub mod appearance;
pub mod commands;
pub mod contract;
pub mod dialogs;
pub mod editor_intentions;
pub mod file_types;
pub mod i18n;
pub mod keymap;
pub mod notifications;
pub mod remote;
pub mod restart;
pub(crate) mod settings_contribution;
pub mod settings_pages;
pub mod status_bar;
pub mod tool_windows;
pub mod ui;
