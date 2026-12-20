//! UI Host Services 中性 DTO/键（F-1）：无 gpui-kit/gpui 类型。
//!
//! 供 `keyide-ui::host` 与产品/根组合根共享；具体 GPUI 面向的 Host trait 在
//! `keyide-ui::host`，实现由根组合根或产品包注入。

use std::fmt;
use std::path::PathBuf;

use crate::serde::{Deserialize, Serialize};
use crate::window_sessions::WindowGeometry;

/// 显示器边界与 DPI（多显示器恢复用）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale_factor: f32,
}

impl DisplayInfo {
    pub fn new(
        id: impl Into<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        scale_factor: f32,
    ) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            width,
            height,
            scale_factor: if scale_factor.is_finite() && scale_factor > 0.0 {
                scale_factor
            } else {
                1.0
            },
        }
    }

    pub fn contains_center(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    pub fn intersection_area(&self, geometry: &WindowGeometry) -> f32 {
        let left = self.x.max(geometry.x);
        let top = self.y.max(geometry.y);
        let right = (self.x + self.width).min(geometry.x + geometry.width);
        let bottom = (self.y + self.height).min(geometry.y + geometry.height);
        (right - left).max(0.0) * (bottom - top).max(0.0)
    }
}

/// 窗口帧状态（位置/尺寸/所在显示器/DPI/最大化/全屏；可序列化持久化）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowFrameState {
    pub geometry: WindowGeometry,
    #[serde(default)]
    pub display_id: Option<String>,
    #[serde(default = "default_scale_factor")]
    pub scale_factor: f32,
    #[serde(default)]
    pub fullscreen: bool,
}

fn default_scale_factor() -> f32 {
    1.0
}

impl WindowFrameState {
    pub fn new(geometry: WindowGeometry) -> Self {
        Self {
            geometry,
            display_id: None,
            scale_factor: 1.0,
            fullscreen: false,
        }
    }

    pub fn on_display(mut self, display_id: impl Into<String>, scale_factor: f32) -> Self {
        self.display_id = Some(display_id.into());
        if scale_factor.is_finite() && scale_factor > 0.0 {
            self.scale_factor = scale_factor;
        }
        self
    }

    pub fn fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    /// 多显示器/DPI 变化后的恢复：优先原显示器 id，其次窗口中心所在显示器，再次最大相交面积；
    /// 显示器不存在/全部移除时回退首个显示器（无显示器则原样返回）。
    /// 窗口尺寸夹取到目标显示器物理工作区且不小于最小 320×240（显示器更小时取显示器尺寸）。
    pub fn restore_geometry(&self, displays: &[DisplayInfo]) -> WindowGeometry {
        if displays.is_empty() {
            return self.geometry;
        }
        let center_x = self.geometry.x + self.geometry.width / 2.0;
        let center_y = self.geometry.y + self.geometry.height / 2.0;
        let target = self
            .display_id
            .as_ref()
            .and_then(|id| displays.iter().find(|display| &display.id == id))
            .or_else(|| {
                displays
                    .iter()
                    .find(|display| display.contains_center(center_x, center_y))
            })
            .or_else(|| {
                displays
                    .iter()
                    .max_by(|a, b| {
                        a.intersection_area(&self.geometry)
                            .partial_cmp(&b.intersection_area(&self.geometry))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .filter(|display| display.intersection_area(&self.geometry) > 0.0)
            })
            .unwrap_or(&displays[0]);
        let min_width = 320.0_f32.min(target.width);
        let min_height = 240.0_f32.min(target.height);
        let width = if self.geometry.width.is_finite() {
            self.geometry.width.clamp(min_width, target.width)
        } else {
            min_width
        };
        let height = if self.geometry.height.is_finite() {
            self.geometry.height.clamp(min_height, target.height)
        } else {
            min_height
        };
        let max_x = target.x + (target.width - width).max(0.0);
        let max_y = target.y + (target.height - height).max(0.0);
        let x = if self.geometry.x.is_finite() {
            self.geometry.x.clamp(target.x, max_x)
        } else {
            target.x
        };
        let y = if self.geometry.y.is_finite() {
            self.geometry.y.clamp(target.y, max_y)
        } else {
            target.y
        };
        WindowGeometry {
            x,
            y,
            width,
            height,
            maximized: self.geometry.maximized,
        }
    }
}

/// 兼容旧名。
pub type WindowState = WindowFrameState;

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

    #[test]
    fn window_frame_state_restores_across_displays_dpi_and_bad_saved_rects() {
        let primary = DisplayInfo::new("primary", 0.0, 0.0, 1920.0, 1080.0, 1.0);
        let secondary = DisplayInfo::new("right", 1920.0, 0.0, 2560.0, 1440.0, 1.5);
        let displays = vec![primary.clone(), secondary.clone()];
        // 原显示器优先，越界尺寸夹取进目标显示器，保留最大化
        let state = WindowFrameState::new(
            WindowGeometry::new(3800.0, 1300.0, 3200.0, 2000.0).with_maximized(true),
        )
        .on_display("right", 1.5);
        assert_eq!(state.scale_factor, 1.5);
        let restored = state.restore_geometry(&displays);
        assert_eq!((restored.width, restored.height), (2560.0, 1440.0));
        assert!(restored.x >= 1920.0 && restored.x + restored.width <= 1920.0 + 2560.0);
        assert!(restored.y >= 0.0 && restored.y + restored.height <= 1440.0);
        assert!(restored.maximized);

        // 原显示器已断开：按窗口中心所在/最大相交显示器回落
        let detached = WindowFrameState::new(WindowGeometry::new(2000.0, 100.0, 800.0, 600.0))
            .on_display("unplugged", 2.0);
        let restored = detached.restore_geometry(&displays);
        assert_eq!((restored.x, restored.y), (2000.0, 100.0));
        assert_eq!((restored.width, restored.height), (800.0, 600.0));

        // 窗口完全在屏幕外：尺寸夹入显示器并贴到首个显示器左上角
        let offscreen = WindowFrameState::new(WindowGeometry::new(-5000.0, 9000.0, 2000.0, 1200.0));
        let restored = offscreen.restore_geometry(&displays);
        assert_eq!((restored.x, restored.y), (0.0, 0.0));
        assert_eq!((restored.width, restored.height), (1920.0, 1080.0));

        // 无显示器/非法 DPI：原样返回/DPI 回退 1.0
        let raw = WindowGeometry::new(10.0, 20.0, 640.0, 480.0);
        let state = WindowFrameState::new(raw).on_display("none", f32::NAN);
        assert_eq!(state.scale_factor, 1.0);
        assert_eq!(state.restore_geometry(&[]), raw);

        // 序列化往返 + WindowState 别名
        let serialized = crate::serde_json::to_string(&state).expect("序列化窗口帧状态");
        let decoded: WindowState = crate::serde_json::from_str(&serialized).expect("反序列化");
        assert_eq!(decoded, state);
        assert!(!decoded.fullscreen);
        let fullscreen = state.clone().fullscreen(true);
        assert!(
            crate::serde_json::from_str::<WindowFrameState>(
                &crate::serde_json::to_string(&fullscreen).unwrap()
            )
            .unwrap()
            .fullscreen
        );
        // 旧数据缺省字段兼容（只有 geometry）
        let legacy = crate::serde_json::json!({
            "geometry": {"x": 1.0, "y": 2.0, "width": 800.0, "height": 600.0}
        });
        let decoded: WindowFrameState = crate::serde_json::from_value(legacy).expect("旧字段兼容");
        assert_eq!(decoded.scale_factor, 1.0);
        assert!(!decoded.fullscreen);
        assert_eq!(decoded.display_id, None);
    }
}
