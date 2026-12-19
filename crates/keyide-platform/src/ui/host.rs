//! UI Host Services 中性 DTO/键（F-1）：无 gpui-kit/gpui 类型。
//!
//! 供 `keyide-ui::host` 与产品/根组合根共享；具体 GPUI 面向的 Host trait 在
//! `keyide-ui::host`，实现由根组合根或产品包注入。

use std::fmt;
use std::path::PathBuf;

use crate::serde::{Deserialize, Serialize};

/// 窗口在 UI 宿主层的稳定标识（与 gpui 窗口句柄解耦，可序列化/比较）。
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct HostWindowId(u64);

impl HostWindowId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for HostWindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "window-{}", self.0)
    }
}

impl From<u64> for HostWindowId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

/// 活动文件快照（标题栏/状态栏/动作上下文等通用 UI 消费的中性数据）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveFileInfo {
    pub name: String,
    pub path: PathBuf,
}

impl ActiveFileInfo {
    pub fn new(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            path: path.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_window_id_round_trips_and_displays() {
        let id = HostWindowId::new(42);
        assert_eq!(id.value(), 42);
        assert_eq!(id.to_string(), "window-42");
        let json = crate::serde_json::to_string(&id).expect("序列化窗口 id");
        assert_eq!(json, "42");
        let decoded: HostWindowId = crate::serde_json::from_str(&json).expect("反序列化窗口 id");
        assert_eq!(decoded, id);
    }

    #[test]
    fn active_file_info_serde_round_trip() {
        let info = ActiveFileInfo::new("main.rs", "/tmp/main.rs");
        let json = crate::serde_json::to_string(&info).expect("序列化活动文件");
        let decoded: ActiveFileInfo = crate::serde_json::from_str(&json).expect("反序列化活动文件");
        assert_eq!(decoded, info);
        assert_eq!(decoded.path, PathBuf::from("/tmp/main.rs"));
    }
}
