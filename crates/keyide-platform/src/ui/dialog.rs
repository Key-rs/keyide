//! 对话框数据契约（UIF-2）：`ValidationInfo` / `Modality`。
//!
//! 对应 IntelliJ `DialogPanel`/`ComponentValidator`/`ModalityState` 的中性部分；
//! 宿主实现见 `keyide-ui::dialogs`。

use std::fmt;

/// 校验错误信息（对应 `ValidationInfo`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationInfo {
    pub message: String,
}

impl ValidationInfo {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ValidationInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationInfo {}

/// 对话框模态性（映射到窗口模态栈/输入拦截）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Modality {
    #[default]
    Modal,
    NonModal,
}

impl Modality {
    pub fn is_modal(self) -> bool {
        matches!(self, Self::Modal)
    }
}
