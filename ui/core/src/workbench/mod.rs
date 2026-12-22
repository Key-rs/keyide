//! Workbench 框架（UIF-3）：`WorkbenchConfig` / `Workbench` / `WindowManager` /
//! `IdeFrame` / `ProjectFrameHelper` / `IdeRootPane` / `IdeGlassPane` / `ContentLayout`。
//!
//! 产品只提供 `WorkbenchConfig`、布局 profile、工具窗工厂与专属面板；本模块不出现产品名称/资产。

pub mod ide_frame;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use keyide_platform::ui::theme::IconSource;
use keyide_platform::ui::toolwindow::{
    DesktopLayout, LayoutProfileDescriptor, ToolWindowEP, ToolWindowManager,
};

use crate::tool_windows::{
    ContentLayout, ProjectFrameToolWindowLayout, ToolWindowLayoutProfileService,
    ToolWindowManagerImpl,
};

pub use crate::tool_windows::ContentLayout as WorkbenchContentLayout;

/// 产品工作台配置（产品包提供；框架消费）。
#[derive(Clone, Debug, PartialEq)]
pub struct WorkbenchConfig {
    pub product_id: String,
    pub title: String,
    pub home_title: String,
    pub logo: Option<IconSource>,
    pub theme_id: Option<String>,
    pub icon_theme_id: Option<String>,
    pub layout_profiles: Vec<LayoutProfileDescriptor>,
    pub panel_factory_keys: Vec<String>,
    pub welcome_enabled: bool,
    pub status_bar_enabled: bool,
}

impl WorkbenchConfig {
    pub fn new(
        product_id: impl Into<String>,
        title: impl Into<String>,
        home_title: impl Into<String>,
    ) -> Self {
        Self {
            product_id: product_id.into(),
            title: title.into(),
            home_title: home_title.into(),
            logo: None,
            theme_id: None,
            icon_theme_id: None,
            layout_profiles: Vec::new(),
            panel_factory_keys: Vec::new(),
            welcome_enabled: true,
            status_bar_enabled: true,
        }
    }

    pub fn with_logo(mut self, logo: IconSource) -> Self {
        self.logo = Some(logo);
        self
    }

    pub fn with_theme(mut self, theme_id: impl Into<String>) -> Self {
        self.theme_id = Some(theme_id.into());
        self
    }

    pub fn with_icon_theme(mut self, icon_theme_id: impl Into<String>) -> Self {
        self.icon_theme_id = Some(icon_theme_id.into());
        self
    }

    pub fn with_layout_profile(mut self, profile: LayoutProfileDescriptor) -> Self {
        self.layout_profiles.push(profile);
        self
    }

    pub fn with_panel_factory_key(mut self, key: impl Into<String>) -> Self {
        self.panel_factory_keys.push(key.into());
        self
    }

    pub fn with_welcome(mut self, enabled: bool) -> Self {
        self.welcome_enabled = enabled;
        self
    }

    pub fn with_status_bar(mut self, enabled: bool) -> Self {
        self.status_bar_enabled = enabled;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.product_id.trim().is_empty() {
            return Err("WorkbenchConfig.product_id 不能为空".to_string());
        }
        if self.title.trim().is_empty() {
            return Err("WorkbenchConfig.title 不能为空".to_string());
        }
        let mut profile_ids = std::collections::BTreeSet::new();
        for profile in &self.layout_profiles {
            profile.validate()?;
            if !profile_ids.insert(profile.id.as_str()) {
                return Err(format!("WorkbenchConfig 布局 profile 重复: {}", profile.id));
            }
        }
        Ok(())
    }
}

/// 窗口 frame 读取面（对应 `IdeFrame`）。
pub trait IdeFrame {
    fn frame_id(&self) -> u64;
    fn title(&self) -> &str;
    fn project_root(&self) -> Option<&Path>;
    fn is_active(&self) -> bool;
}

/// 窗口 frame 可变操作面（对应 `IdeFrameEx`）。
pub trait IdeFrameEx: IdeFrame {
    fn set_title(&mut self, title: impl Into<String>);
    fn set_active(&mut self, active: bool);
}

/// 默认 frame 实现。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdeFrameImpl {
    id: u64,
    title: String,
    project_root: Option<PathBuf>,
    active: bool,
}

impl IdeFrameImpl {
    pub fn new(id: u64, title: impl Into<String>, project_root: Option<PathBuf>) -> Self {
        Self {
            id,
            title: title.into(),
            project_root,
            active: false,
        }
    }
}

impl IdeFrame for IdeFrameImpl {
    fn frame_id(&self) -> u64 {
        self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }

    fn is_active(&self) -> bool {
        self.active
    }
}

impl IdeFrameEx for IdeFrameImpl {
    fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
}

struct WindowManagerInner {
    next_id: u64,
    frames: Vec<IdeFrameImpl>,
    active: Option<u64>,
    revision: u64,
}

/// 窗口管理器契约（对应 `WindowManager`）。
pub trait WindowManager {
    fn create_frame(&self, title: impl Into<String>, project_root: Option<PathBuf>)
    -> IdeFrameImpl;
    fn close_frame(&self, id: u64) -> bool;
    fn frame(&self, id: u64) -> Option<IdeFrameImpl>;
    fn frames(&self) -> Vec<IdeFrameImpl>;
    fn active_frame(&self) -> Option<u64>;
    fn set_active_frame(&self, id: u64) -> bool;
}

/// 窗口管理器实现（可克隆共享；多窗口状态隔离由调用方按 frame 持有）。
#[derive(Clone)]
pub struct WindowManagerImpl {
    inner: Rc<RefCell<WindowManagerInner>>,
}

impl Default for WindowManagerImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowManagerImpl {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(WindowManagerInner {
                next_id: 1,
                frames: Vec::new(),
                active: None,
                revision: 0,
            })),
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }
}

impl WindowManager for WindowManagerImpl {
    fn create_frame(
        &self,
        title: impl Into<String>,
        project_root: Option<PathBuf>,
    ) -> IdeFrameImpl {
        let mut inner = self.inner.borrow_mut();
        let id = inner.next_id;
        inner.next_id = inner.next_id.saturating_add(1);
        let frame = IdeFrameImpl::new(id, title, project_root);
        inner.frames.push(frame.clone());
        if inner.active.is_none() {
            inner.active = Some(id);
            if let Some(stored) = inner.frames.iter_mut().find(|frame| frame.id == id) {
                stored.active = true;
            }
        }
        inner.revision = inner.revision.saturating_add(1);
        inner
            .frames
            .iter()
            .find(|frame| frame.id == id)
            .cloned()
            .expect("刚创建的 frame")
    }

    fn close_frame(&self, id: u64) -> bool {
        let mut inner = self.inner.borrow_mut();
        let before = inner.frames.len();
        inner.frames.retain(|frame| frame.id != id);
        if inner.frames.len() == before {
            return false;
        }
        if inner.active == Some(id) {
            inner.active = inner.frames.first().map(|frame| frame.id);
            let active = inner.active;
            for frame in &mut inner.frames {
                frame.active = Some(frame.id) == active;
            }
        }
        inner.revision = inner.revision.saturating_add(1);
        true
    }

    fn frame(&self, id: u64) -> Option<IdeFrameImpl> {
        self.inner
            .borrow()
            .frames
            .iter()
            .find(|frame| frame.id == id)
            .cloned()
    }

    fn frames(&self) -> Vec<IdeFrameImpl> {
        self.inner.borrow().frames.clone()
    }

    fn active_frame(&self) -> Option<u64> {
        self.inner.borrow().active
    }

    fn set_active_frame(&self, id: u64) -> bool {
        let mut inner = self.inner.borrow_mut();
        if !inner.frames.iter().any(|frame| frame.id == id) {
            return false;
        }
        inner.active = Some(id);
        for frame in &mut inner.frames {
            frame.active = frame.id == id;
        }
        inner.revision = inner.revision.saturating_add(1);
        true
    }
}

/// 根面板槽位组合（对应 `IdeRootPane`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdeRootPane {
    pub title_bar_visible: bool,
    pub main_toolbar_visible: bool,
    pub tool_window_area: ContentLayout,
    pub center_visible: bool,
    pub status_bar_visible: bool,
    pub overlay_count: usize,
}

impl IdeRootPane {
    pub fn from_config(config: &WorkbenchConfig) -> Self {
        Self {
            title_bar_visible: true,
            main_toolbar_visible: true,
            tool_window_area: ContentLayout::default(),
            center_visible: true,
            status_bar_visible: config.status_bar_enabled,
            overlay_count: 0,
        }
    }

    pub fn refresh_tool_windows(&mut self, manager: &ToolWindowManagerImpl) {
        self.tool_window_area = ContentLayout::from_manager(manager);
    }
}

/// 模态/浮层栈（对应 `IdeGlassPane`）。
#[derive(Clone, Default)]
pub struct IdeGlassPane {
    inner: Rc<RefCell<GlassPaneInner>>,
}

#[derive(Default)]
struct GlassPaneInner {
    modals: Vec<String>,
    overlays: Vec<String>,
    focused: Option<String>,
}

impl IdeGlassPane {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_modal(&self, label: impl Into<String>) {
        let label = label.into();
        let mut inner = self.inner.borrow_mut();
        inner.focused = Some(label.clone());
        inner.modals.push(label);
    }

    pub fn pop_modal(&self) -> Option<String> {
        let mut inner = self.inner.borrow_mut();
        let popped = inner.modals.pop();
        inner.focused = inner.modals.last().cloned();
        popped
    }

    pub fn modal_depth(&self) -> usize {
        self.inner.borrow().modals.len()
    }

    pub fn is_modal(&self) -> bool {
        self.modal_depth() > 0
    }

    pub fn add_overlay(&self, label: impl Into<String>) {
        self.inner.borrow_mut().overlays.push(label.into());
    }

    pub fn remove_overlay(&self, label: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let before = inner.overlays.len();
        inner.overlays.retain(|overlay| overlay != label);
        inner.overlays.len() != before
    }

    pub fn overlay_count(&self) -> usize {
        self.inner.borrow().overlays.len()
    }

    pub fn focused(&self) -> Option<String> {
        self.inner.borrow().focused.clone()
    }
}

/// 工程窗口组合根（对应 `ProjectFrameHelper`）：持有本窗口工具窗/布局/根面板/glass pane。
#[derive(Clone)]
pub struct ProjectFrameHelper {
    pub frame: IdeFrameImpl,
    pub root_pane: Rc<RefCell<IdeRootPane>>,
    pub glass_pane: IdeGlassPane,
    tool_windows: ToolWindowManagerImpl,
    layout_profiles: ToolWindowLayoutProfileService,
    layout: Option<Rc<ProjectFrameToolWindowLayout>>,
}

impl ProjectFrameHelper {
    pub fn new(
        frame: IdeFrameImpl,
        config: &WorkbenchConfig,
        layout_profiles: ToolWindowLayoutProfileService,
        layout: Option<Rc<ProjectFrameToolWindowLayout>>,
    ) -> Self {
        let tool_windows = ToolWindowManagerImpl::new();
        let mut root_pane = IdeRootPane::from_config(config);
        root_pane.refresh_tool_windows(&tool_windows);
        Self {
            frame,
            root_pane: Rc::new(RefCell::new(root_pane)),
            glass_pane: IdeGlassPane::new(),
            tool_windows,
            layout_profiles,
            layout,
        }
    }

    pub fn tool_windows(&self) -> &ToolWindowManagerImpl {
        &self.tool_windows
    }

    pub fn register_tool_window(&self, ep: ToolWindowEP) -> Result<(), String> {
        let result = self.tool_windows.register(ep);
        self.root_pane
            .borrow_mut()
            .refresh_tool_windows(&self.tool_windows);
        result
    }

    pub fn refresh_layout(&self) {
        self.root_pane
            .borrow_mut()
            .refresh_tool_windows(&self.tool_windows);
    }

    pub fn show_tool_window(&self, id: &str) -> bool {
        let shown = self.tool_windows.show(id);
        self.refresh_layout();
        shown
    }

    pub fn hide_tool_window(&self, id: &str) -> bool {
        let hidden = self.tool_windows.hide(id);
        self.refresh_layout();
        hidden
    }

    pub fn activate_tool_window(&self, id: &str) -> bool {
        let active = self.tool_windows.activate(id);
        self.refresh_layout();
        active
    }

    pub fn apply_layout_profile(
        &self,
        profile_id: Option<&str>,
        new_ui: bool,
    ) -> crate::tool_windows::LayoutApplyOutcome {
        let outcome = match &self.layout {
            Some(layout) => layout.restore_or_seed(&self.tool_windows, profile_id, new_ui),
            None => {
                self.layout_profiles
                    .apply_profile(profile_id, new_ui, &self.tool_windows, false)
            }
        };
        self.refresh_layout();
        outcome
    }

    pub fn snapshot(&self) -> DesktopLayout {
        self.tool_windows.snapshot()
    }

    pub fn save_layout(&self) -> Result<(), String> {
        match &self.layout {
            Some(layout) => layout.save(&self.tool_windows),
            None => Ok(()),
        }
    }
}

/// 工作台（对应 `Workbench`/`IdeRootPane` 组合）：窗口管理 + 布局 profile + 每窗口 frame。
#[derive(Clone)]
pub struct Workbench {
    config: WorkbenchConfig,
    window_manager: WindowManagerImpl,
    layout_profiles: ToolWindowLayoutProfileService,
    frames: Rc<RefCell<HashMap<u64, ProjectFrameHelper>>>,
}

impl Workbench {
    pub fn new(config: WorkbenchConfig) -> Result<Self, String> {
        config.validate()?;
        let layout_profiles = ToolWindowLayoutProfileService::new();
        for profile in &config.layout_profiles {
            layout_profiles.register(profile.clone())?;
        }
        Ok(Self {
            config,
            window_manager: WindowManagerImpl::new(),
            layout_profiles,
            frames: Rc::new(RefCell::new(HashMap::new())),
        })
    }

    pub fn config(&self) -> &WorkbenchConfig {
        &self.config
    }

    pub fn window_manager(&self) -> &WindowManagerImpl {
        &self.window_manager
    }

    pub fn layout_profiles(&self) -> &ToolWindowLayoutProfileService {
        &self.layout_profiles
    }

    pub fn open_frame(
        &self,
        title: impl Into<String>,
        project_root: Option<PathBuf>,
    ) -> ProjectFrameHelper {
        let frame = self.window_manager.create_frame(title, project_root);
        let helper = ProjectFrameHelper::new(
            frame.clone(),
            &self.config,
            self.layout_profiles.clone(),
            None,
        );
        self.frames
            .borrow_mut()
            .insert(frame.frame_id(), helper.clone());
        helper
    }

    pub fn frame(&self, id: u64) -> Option<ProjectFrameHelper> {
        self.frames.borrow().get(&id).cloned()
    }

    pub fn frames(&self) -> Vec<ProjectFrameHelper> {
        self.frames.borrow().values().cloned().collect()
    }

    pub fn close_frame(&self, id: u64) -> bool {
        let removed = self.window_manager.close_frame(id);
        if removed {
            self.frames.borrow_mut().remove(&id);
        }
        removed
    }

    pub fn activate_frame(&self, id: u64) -> bool {
        self.window_manager.set_active_frame(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::tool_windows::ToolWindowAnchor;
    use keyide_platform::ui::toolwindow::{LayoutApplyMode, ToolWindowState};

    fn config() -> WorkbenchConfig {
        let layout = DesktopLayout {
            version: 1,
            tool_windows: vec![
                ToolWindowState::new("project", ToolWindowAnchor::Left, 0).visible(true),
            ],
            contents: Default::default(),
        };
        WorkbenchConfig::new("demo", "Demo", "Demo Home")
            .with_layout_profile(
                LayoutProfileDescriptor::new("default", layout, LayoutApplyMode::SeedOnly)
                    .with_new_ui(true),
            )
            .with_panel_factory_key("project")
    }

    #[test]
    fn workbench_config_validates_and_workbench_opens_isolated_frames() {
        let mut bad = config();
        bad.product_id = " ".into();
        assert!(Workbench::new(bad).is_err());
        let mut duplicate = config();
        duplicate
            .layout_profiles
            .push(duplicate.layout_profiles[0].clone());
        assert!(Workbench::new(duplicate).is_err());

        let workbench = Workbench::new(config()).expect("工作台");
        assert_eq!(workbench.config().product_id, "demo");
        assert_eq!(workbench.layout_profiles().profiles().len(), 1);
        let frame_a = workbench.open_frame("A", Some(PathBuf::from("a")));
        let frame_b = workbench.open_frame("B", Some(PathBuf::from("b")));
        assert_ne!(frame_a.frame.frame_id(), frame_b.frame.frame_id());
        assert_eq!(
            workbench.window_manager().active_frame(),
            Some(frame_a.frame.frame_id())
        );
        frame_a
            .register_tool_window(ToolWindowEP::new("project", "项目", ToolWindowAnchor::Left))
            .unwrap();
        frame_b
            .register_tool_window(ToolWindowEP::new(
                "terminal",
                "终端",
                ToolWindowAnchor::Bottom,
            ))
            .unwrap();
        assert_eq!(frame_a.tool_windows().tool_window_ids(), vec!["project"]);
        assert_eq!(frame_b.tool_windows().tool_window_ids(), vec!["terminal"]);
        let outcome = frame_a.apply_layout_profile(Some("default"), true);
        assert!(outcome.applied);
        assert!(frame_a.tool_windows().is_visible("project"));
        assert!(
            frame_a
                .root_pane
                .borrow()
                .tool_window_area
                .left
                .contains(&"project".to_string())
        );
        assert!(workbench.activate_frame(frame_b.frame.frame_id()));
        assert_eq!(
            workbench.window_manager().active_frame(),
            Some(frame_b.frame.frame_id())
        );
        assert!(workbench.close_frame(frame_a.frame.frame_id()));
        assert!(workbench.frame(frame_a.frame.frame_id()).is_none());
        assert_eq!(workbench.frames().len(), 1);
    }

    #[test]
    fn glass_pane_tracks_modal_stack_and_overlays() {
        let pane = IdeGlassPane::new();
        assert!(!pane.is_modal());
        pane.add_overlay("tooltip");
        assert_eq!(pane.overlay_count(), 1);
        pane.push_modal("dialog-1");
        pane.push_modal("dialog-2");
        assert_eq!(pane.modal_depth(), 2);
        assert_eq!(pane.focused().as_deref(), Some("dialog-2"));
        assert!(pane.is_modal());
        assert_eq!(pane.pop_modal().as_deref(), Some("dialog-2"));
        assert_eq!(pane.focused().as_deref(), Some("dialog-1"));
        assert_eq!(pane.pop_modal().as_deref(), Some("dialog-1"));
        assert!(!pane.is_modal());
        assert!(pane.remove_overlay("tooltip"));
        assert_eq!(pane.overlay_count(), 0);
    }
}
