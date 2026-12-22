//! 工具窗口 UI 语义模型（UIF-3）：`Stripe`/`StripeButton`/`ToolWindowStripeManager`/
//! `ToolWindowPaneNewButtonManager`/`ToolWindowHeader`/`ToolWindowPane`/`ContentLayout`/
//! `ToolWindowDragHelper`/`ToolWindowDropArea`。

use keyide_platform::tool_windows::ToolWindowAnchor;
use keyide_platform::ui::theme::IconSource;
use keyide_platform::ui::toolwindow::ToolWindowManager;

use super::manager::ToolWindowManagerImpl;

/// 竖条上的一个按钮。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripeButton {
    pub tool_window_id: String,
    pub title: String,
    pub icon: Option<IconSource>,
    pub order: i32,
    pub selected: bool,
    pub visible: bool,
}

/// 一条竖条（锚点 + 主/副组）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stripe {
    pub anchor: ToolWindowAnchor,
    pub split: bool,
    pub buttons: Vec<StripeButton>,
}

/// 竖条管理器（对应 `ToolWindowStripeManager`）。
pub struct ToolWindowStripeManager;

impl ToolWindowStripeManager {
    pub fn buttons_for(
        manager: &ToolWindowManagerImpl,
        anchor: ToolWindowAnchor,
        split: bool,
    ) -> Vec<StripeButton> {
        let active = manager.active_id();
        let mut buttons: Vec<StripeButton> = manager
            .tool_windows()
            .into_iter()
            .filter(|ep| ep.anchor == anchor && ep.split == split && ep.icon.is_some())
            .map(|ep| {
                let state = manager.state(&ep.id);
                StripeButton {
                    selected: active.as_deref() == Some(ep.id.as_str()),
                    visible: state.as_ref().is_some_and(|state| state.visible),
                    order: ep.order,
                    tool_window_id: ep.id,
                    title: ep.title,
                    icon: ep.icon,
                }
            })
            .collect();
        buttons.sort_by(|a, b| {
            a.order
                .cmp(&b.order)
                .then_with(|| a.tool_window_id.cmp(&b.tool_window_id))
        });
        buttons
    }

    pub fn stripe_for(
        manager: &ToolWindowManagerImpl,
        anchor: ToolWindowAnchor,
        split: bool,
    ) -> Stripe {
        Stripe {
            anchor,
            split,
            buttons: Self::buttons_for(manager, anchor, split),
        }
    }
}

/// 竖条侧别。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StripeSide {
    Left,
    Right,
}

/// 新按钮管理器（对应 `ToolWindowPaneNewButtonManager`）。
pub struct ToolWindowPaneNewButtonManager;

impl ToolWindowPaneNewButtonManager {
    /// 底部主组落左竖条、底部 split 组落右竖条；左/右锚点各归本侧。
    pub fn stripe_for(anchor: ToolWindowAnchor, is_split: bool) -> StripeSide {
        match anchor {
            ToolWindowAnchor::Bottom => {
                if is_split {
                    StripeSide::Right
                } else {
                    StripeSide::Left
                }
            }
            ToolWindowAnchor::Right => StripeSide::Right,
            ToolWindowAnchor::Left | ToolWindowAnchor::Center => StripeSide::Left,
        }
    }
}

/// 工具窗口头部模型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolWindowHeader {
    pub title: String,
    pub icon: Option<IconSource>,
    pub active: bool,
    pub can_close: bool,
    pub maximized: bool,
}

/// 工具窗口面板模型（对应 `ToolWindowPane`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolWindowPane {
    pub tool_window_id: String,
    pub anchor: ToolWindowAnchor,
    pub header: ToolWindowHeader,
    pub stripe_side: StripeSide,
    pub content_ids: Vec<String>,
    pub selected_content: Option<String>,
}

impl ToolWindowPane {
    pub fn from_manager(manager: &ToolWindowManagerImpl, id: &str) -> Option<Self> {
        let ep = manager.ep(id)?;
        let state = manager.state(id)?;
        let contents = manager.content_states(id);
        Some(Self {
            tool_window_id: id.to_string(),
            anchor: state.anchor,
            header: ToolWindowHeader {
                title: ep.title,
                icon: ep.icon,
                active: manager.active_id().as_deref() == Some(id),
                can_close: ep.can_close_contents,
                maximized: state.maximized,
            },
            stripe_side: ToolWindowPaneNewButtonManager::stripe_for(state.anchor, state.is_split),
            content_ids: contents.iter().map(|content| content.id.clone()).collect(),
            selected_content: contents
                .iter()
                .find(|content| content.selected)
                .map(|content| content.id.clone()),
        })
    }
}

/// 工作台内容区四向布局模型（对应 `ContentLayout`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentLayout {
    pub left: Vec<String>,
    pub center: Vec<String>,
    pub right: Vec<String>,
    pub bottom: Vec<String>,
}

impl ContentLayout {
    pub fn from_manager(manager: &ToolWindowManagerImpl) -> Self {
        let mut layout = Self::default();
        for id in manager.tool_window_ids() {
            let Some(state) = manager.state(&id) else {
                continue;
            };
            match state.anchor {
                ToolWindowAnchor::Left => layout.left.push(id),
                ToolWindowAnchor::Center => layout.center.push(id),
                ToolWindowAnchor::Right => layout.right.push(id),
                ToolWindowAnchor::Bottom => layout.bottom.push(id),
            }
        }
        layout
    }

    pub fn tool_window_ids(&self) -> Vec<&str> {
        self.left
            .iter()
            .chain(self.center.iter())
            .chain(self.right.iter())
            .chain(self.bottom.iter())
            .map(String::as_str)
            .collect()
    }
}

/// 拖拽载荷（对应 `ToolWindowDragHelper`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolWindowDragHelper {
    pub tool_window_id: String,
    pub origin_x: i32,
    pub origin_y: i32,
}

impl ToolWindowDragHelper {
    pub fn new(tool_window_id: impl Into<String>, origin_x: i32, origin_y: i32) -> Self {
        Self {
            tool_window_id: tool_window_id.into(),
            origin_x,
            origin_y,
        }
    }
}

/// 拖拽落点区域（对应 `ToolWindowDropArea`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolWindowDropArea {
    pub anchor: ToolWindowAnchor,
    pub split: bool,
    pub target_tool_window: Option<String>,
    pub rect_x: i32,
    pub rect_y: i32,
    pub rect_width: i32,
    pub rect_height: i32,
}

impl ToolWindowDropArea {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.rect_x
            && y >= self.rect_y
            && x < self.rect_x + self.rect_width
            && y < self.rect_y + self.rect_height
    }

    /// 命中测试：返回第一个包含坐标的落点区域。
    pub fn hit_test(areas: &[ToolWindowDropArea], x: i32, y: i32) -> Option<&ToolWindowDropArea> {
        areas.iter().find(|area| area.contains(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::ui::toolwindow::ToolWindowEP;

    #[test]
    fn stripe_buttons_filter_icon_anchor_split_and_sort_by_order() {
        let manager = ToolWindowManagerImpl::new();
        manager
            .register_ep(
                ToolWindowEP::new("structure", "结构", ToolWindowAnchor::Left)
                    .with_icon(IconSource::symbol("structure"))
                    .with_order(2),
            )
            .unwrap();
        manager
            .register_ep(
                ToolWindowEP::new("project", "项目", ToolWindowAnchor::Left)
                    .with_icon(IconSource::symbol("project"))
                    .with_order(1),
            )
            .unwrap();
        manager
            .register_ep(ToolWindowEP::new(
                "hidden",
                "无图标",
                ToolWindowAnchor::Left,
            ))
            .unwrap();
        manager
            .register_ep(
                ToolWindowEP::new("database", "数据库", ToolWindowAnchor::Bottom)
                    .with_icon(IconSource::symbol("database"))
                    .with_split(true),
            )
            .unwrap();
        manager.activate("project");
        let stripe = ToolWindowStripeManager::stripe_for(&manager, ToolWindowAnchor::Left, false);
        assert_eq!(stripe.buttons.len(), 2);
        assert_eq!(stripe.buttons[0].tool_window_id, "project");
        assert!(stripe.buttons[0].selected);
        assert_eq!(stripe.buttons[1].tool_window_id, "structure");
        assert_eq!(
            ToolWindowPaneNewButtonManager::stripe_for(ToolWindowAnchor::Bottom, false),
            StripeSide::Left
        );
        assert_eq!(
            ToolWindowPaneNewButtonManager::stripe_for(ToolWindowAnchor::Bottom, true),
            StripeSide::Right
        );
        let pane = ToolWindowPane::from_manager(&manager, "project").expect("面板");
        assert_eq!(pane.header.title, "项目");
        assert_eq!(pane.stripe_side, StripeSide::Left);
        let layout = ContentLayout::from_manager(&manager);
        assert_eq!(
            layout.left,
            vec![
                "hidden".to_string(),
                "project".to_string(),
                "structure".to_string()
            ]
        );
        assert_eq!(layout.bottom, vec!["database".to_string()]);
        assert!(layout.tool_window_ids().contains(&"hidden"));
    }

    #[test]
    fn drop_areas_hit_test_drag_helper_and_header_state() {
        let areas = vec![
            ToolWindowDropArea {
                anchor: ToolWindowAnchor::Left,
                split: false,
                target_tool_window: Some("project".to_string()),
                rect_x: 0,
                rect_y: 0,
                rect_width: 100,
                rect_height: 100,
            },
            ToolWindowDropArea {
                anchor: ToolWindowAnchor::Right,
                split: true,
                target_tool_window: None,
                rect_x: 100,
                rect_y: 0,
                rect_width: 100,
                rect_height: 100,
            },
        ];
        assert_eq!(
            ToolWindowDropArea::hit_test(&areas, 20, 20).map(|area| area.anchor),
            Some(ToolWindowAnchor::Left)
        );
        assert_eq!(
            ToolWindowDropArea::hit_test(&areas, 150, 20).map(|area| area.anchor),
            Some(ToolWindowAnchor::Right)
        );
        assert!(ToolWindowDropArea::hit_test(&areas, 300, 20).is_none());
        let drag = ToolWindowDragHelper::new("project", 10, 12);
        assert_eq!(drag.tool_window_id, "project");
        let header = ToolWindowHeader {
            title: "项目".into(),
            icon: None,
            active: true,
            can_close: true,
            maximized: false,
        };
        assert!(header.active);
    }
}
