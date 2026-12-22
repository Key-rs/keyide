//! 编辑区标签/分屏模型（UIF-4）：`EditorTabbedContainer` / `EditorTabs` / `EditorWindow` /
//! `EditorsSplitters`。

use keyide_platform::ui::editor::{EditorAreaState, EditorTabState, EditorWindowState};

/// 标签容器（对应 `EditorTabbedContainer`）：选中/关闭/重排/pin/preview。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorTabbedContainer {
    pub tabs: Vec<EditorTabState>,
    pub active: Option<String>,
}

impl EditorTabbedContainer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_state(state: &EditorAreaState) -> Self {
        Self {
            tabs: state.tabs.clone(),
            active: state.active_tab().map(|tab| tab.id.clone()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_tab(&self) -> Option<&EditorTabState> {
        self.active
            .as_deref()
            .and_then(|id| self.tabs.iter().find(|tab| tab.id == id))
            .or_else(|| self.tabs.iter().find(|tab| tab.active))
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    pub fn select(&mut self, id: &str) -> bool {
        if !self.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        self.active = Some(id.to_string());
        for tab in &mut self.tabs {
            tab.active = tab.id == id;
        }
        true
    }

    pub fn select_index(&mut self, index: usize) -> bool {
        let Some(id) = self.tabs.get(index).map(|tab| tab.id.clone()) else {
            return false;
        };
        self.select(&id)
    }

    pub fn set_modified(&mut self, id: &str, modified: bool) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.modified = modified;
        true
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.pinned = pinned;
        true
    }

    pub fn set_preview(&mut self, id: &str, preview: bool) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return false;
        };
        tab.preview = preview;
        true
    }

    /// 关闭标签：pinned 或不可关闭标签拒绝关闭；关闭当前标签后选中相邻标签。
    pub fn close(&mut self, id: &str) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        if !self.tabs[index].closable || self.tabs[index].pinned {
            return false;
        }
        self.tabs.remove(index);
        if self.active.as_deref() == Some(id) {
            let next = self
                .tabs
                .get(index.min(self.tabs.len().saturating_sub(1)))
                .map(|tab| tab.id.clone());
            self.active = next;
        }
        for tab in &mut self.tabs {
            tab.active = Some(&tab.id) == self.active.as_ref();
        }
        true
    }

    /// 拖拽重排标签。
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        true
    }

    pub fn tab_states(&self) -> Vec<EditorTabState> {
        let mut tabs = self.tabs.clone();
        for tab in &mut tabs {
            tab.active = Some(&tab.id) == self.active.as_ref();
        }
        tabs
    }
}

/// 标签条模型（对应 `EditorTabs`）：溢出可见范围与拖拽落点。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorTabs {
    pub container: EditorTabbedContainer,
}

impl EditorTabs {
    pub fn new(container: EditorTabbedContainer) -> Self {
        Self { container }
    }

    pub fn len(&self) -> usize {
        self.container.len()
    }

    pub fn is_empty(&self) -> bool {
        self.container.is_empty()
    }

    /// 给定可用宽度与每标签宽度，返回可见标签范围（简单溢出滚动模型）。
    pub fn visible_range(
        &self,
        available_width: f32,
        tab_widths: &[f32],
    ) -> std::ops::Range<usize> {
        let mut start = 0usize;
        let mut total = 0.0f32;
        for (index, width) in tab_widths.iter().enumerate() {
            if index == 0 || total + width <= available_width {
                total += width;
                start = 0;
                continue;
            }
            // 若当前活动标签在可见范围外，则把范围起点移到活动标签。
            if let Some(active_index) = self
                .container
                .active
                .as_deref()
                .and_then(|id| self.container.index_of(id))
                && active_index == index
            {
                start = index;
            }
            break;
        }
        let mut end = start;
        let mut used = 0.0f32;
        for width in tab_widths.iter().skip(start) {
            if used + width > available_width && end > start {
                break;
            }
            used += width;
            end += 1;
        }
        start..end
    }

    pub fn drop_index(&self, x: f32, tab_widths: &[f32]) -> usize {
        let mut cursor = 0.0f32;
        for (index, width) in tab_widths.iter().enumerate() {
            if x < cursor + width / 2.0 {
                return index;
            }
            cursor += width;
        }
        tab_widths.len()
    }

    pub fn drag_reorder(&mut self, from: usize, drop_index: usize) -> bool {
        let to = if drop_index > from {
            drop_index.saturating_sub(1)
        } else {
            drop_index
        };
        self.container.reorder(from, to)
    }
}

/// 一个编辑区窗口（对应 `EditorWindow`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorWindow {
    pub id: String,
    pub tabs: EditorTabbedContainer,
}

impl EditorWindow {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            tabs: EditorTabbedContainer::new(),
        }
    }

    pub fn state(&self) -> EditorWindowState {
        EditorWindowState {
            id: self.id.clone(),
            tabs: self.tabs.tabs.iter().map(|tab| tab.id.clone()).collect(),
            active_tab: self.tabs.active.clone(),
        }
    }
}

/// 分屏容器（对应 `EditorsSplitters`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorsSplitters {
    pub windows: Vec<EditorWindow>,
    pub active_window: Option<String>,
}

impl EditorsSplitters {
    pub fn new() -> Self {
        Self {
            windows: vec![EditorWindow::new("main")],
            active_window: Some("main".to_string()),
        }
    }

    pub fn from_state(state: &EditorAreaState) -> Self {
        let mut windows: Vec<EditorWindow> = state
            .windows
            .iter()
            .map(|window_state| {
                let mut window = EditorWindow::new(window_state.id.clone());
                for tab in state
                    .tabs
                    .iter()
                    .filter(|tab| window_state.tabs.contains(&tab.id))
                {
                    window.tabs.tabs.push(tab.clone());
                }
                window.tabs.active = window_state.active_tab.clone();
                for tab in &mut window.tabs.tabs {
                    tab.active = Some(&tab.id) == window.tabs.active.as_ref();
                }
                window
            })
            .collect();
        if windows.is_empty() {
            windows.push(EditorWindow::new("main"));
        }
        let active_window = state
            .active_window
            .clone()
            .filter(|id| windows.iter().any(|window| &window.id == id))
            .or_else(|| {
                state
                    .windows
                    .iter()
                    .find(|window| {
                        window
                            .tabs
                            .iter()
                            .any(|tab| state.tab(tab).is_some_and(|t| t.active))
                    })
                    .map(|window| window.id.clone())
            })
            .or_else(|| windows.first().map(|window| window.id.clone()));
        Self {
            windows,
            active_window,
        }
    }

    pub fn active_window(&self) -> Option<&EditorWindow> {
        self.active_window
            .as_deref()
            .and_then(|id| self.windows.iter().find(|window| window.id == id))
            .or_else(|| self.windows.first())
    }

    pub fn active_window_mut(&mut self) -> Option<&mut EditorWindow> {
        let id = self.active_window.clone()?;
        self.windows.iter_mut().find(|window| window.id == id)
    }

    pub fn add_window(&mut self, id: impl Into<String>) -> &mut EditorWindow {
        let id = id.into();
        self.windows.push(EditorWindow::new(id.clone()));
        self.active_window = Some(id);
        self.windows.last_mut().expect("刚加入的窗口")
    }

    pub fn remove_window(&mut self, id: &str) -> bool {
        if self.windows.len() <= 1 {
            return false;
        }
        let before = self.windows.len();
        self.windows.retain(|window| window.id != id);
        if self.windows.len() == before {
            return false;
        }
        if self.active_window.as_deref() == Some(id) {
            self.active_window = self.windows.first().map(|window| window.id.clone());
        }
        true
    }

    pub fn to_state(
        &self,
        navigation_history: Vec<std::path::PathBuf>,
        navigation_index: usize,
    ) -> EditorAreaState {
        let mut tabs = Vec::new();
        for window in &self.windows {
            let active = window.tabs.active.clone();
            for mut tab in window.tabs.tabs.clone() {
                tab.active = Some(&tab.id) == active.as_ref();
                tabs.push(tab);
            }
        }
        EditorAreaState {
            version: 1,
            windows: self.windows.iter().map(EditorWindow::state).collect(),
            tabs,
            active_window: self.active_window.clone(),
            navigation_history,
            navigation_index,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, title: &str) -> EditorTabState {
        EditorTabState::new(id, format!("src/{title}"), title)
    }

    #[test]
    fn tabbed_container_select_close_reorder_pin_preview() {
        let mut container = EditorTabbedContainer {
            tabs: vec![tab("a", "a.rs"), tab("b", "b.rs"), tab("c", "c.rs")],
            active: None,
        };
        assert!(container.select("b"));
        assert_eq!(container.active_tab().map(|tab| tab.id.as_str()), Some("b"));
        assert!(container.set_modified("b", true));
        assert!(container.set_pinned("b", true));
        assert!(!container.close("b"), "pinned 标签不可关闭");
        assert!(container.set_pinned("b", false));
        assert!(container.set_preview("b", true));
        assert!(container.close("b"));
        assert_eq!(container.len(), 2);
        assert!(container.active.is_some(), "关闭当前标签后选中相邻标签");
        assert!(container.reorder(0, 1));
        assert_eq!(container.tabs[0].id, "c");
        assert!(container.set_pinned("a", true));
        assert!(!container.close("a"));
        assert!(container.select_index(0));
    }

    #[test]
    fn editor_tabs_visible_range_drop_index_and_drag_reorder() {
        let mut tabs = EditorTabs::new(EditorTabbedContainer {
            tabs: vec![tab("a", "a.rs"), tab("b", "b.rs"), tab("c", "c.rs")],
            active: Some("a".to_string()),
        });
        let widths = [100.0, 100.0, 100.0];
        assert_eq!(tabs.visible_range(250.0, &widths), 0..2);
        tabs.container.select("c");
        assert_eq!(
            tabs.visible_range(220.0, &widths),
            2..3,
            "活动标签超出时滚动到活动标签"
        );
        assert_eq!(tabs.drop_index(10.0, &widths), 0);
        assert_eq!(tabs.drop_index(120.0, &widths), 1);
        assert_eq!(tabs.drop_index(999.0, &widths), 3);
        assert!(tabs.drag_reorder(0, 3));
        assert_eq!(
            tabs.container
                .tabs
                .iter()
                .map(|tab| tab.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "c", "a"]
        );
    }

    #[test]
    fn splitters_split_remove_and_round_trip_state() {
        let mut splitters = EditorsSplitters::new();
        splitters
            .active_window_mut()
            .unwrap()
            .tabs
            .tabs
            .push(tab("a", "a.rs"));
        splitters.active_window_mut().unwrap().tabs.select("a");
        let split = splitters.add_window("split-1");
        split.tabs.tabs.push(tab("b", "b.rs"));
        split.tabs.select("b");
        assert_eq!(splitters.windows.len(), 2);
        let state = splitters.to_state(vec!["src/a.rs".into()], 0);
        assert_eq!(state.windows.len(), 2);
        assert_eq!(state.tabs.len(), 2);
        let restored = EditorsSplitters::from_state(&state);
        assert_eq!(restored.windows.len(), 2);
        assert_eq!(restored.active_window.as_deref(), Some("split-1"));
        assert!(restored.active_window().is_some());
        assert!(splitters.remove_window("split-1"));
        assert!(!splitters.remove_window("main"), "至少保留一个编辑区窗口");
    }
}
