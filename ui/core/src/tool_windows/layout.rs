//! 工具窗口布局 profile 与持久化（UIF-3）：`ToolWindowLayoutProfileService` /
//! `ToolWindowDefaultLayoutManager` / `ProjectFrameToolWindowLayout`。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use keyide_platform::ui::toolwindow::{
    DesktopLayout, LayoutApplyMode, LayoutProfileDescriptor, ToolWindowManager,
};

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{Pixels, Size, px};

/// 侧边停靠区按左、下、右铺开，中心区不在此列。
pub const DOCK_PLACEMENTS: [DockPlacement; 3] = [
    DockPlacement::Left,
    DockPlacement::Bottom,
    DockPlacement::Right,
];

/// 停靠区的默认**占比**，不是像素（对应平台 `weight` / `DEFAULT_WEIGHT`）。
///
/// CLion 2026.3 在 1872x1080 下实测（含 5px 缝隙）：左 289、右 524、底 388。
pub fn dock_weight(placement: DockPlacement) -> f32 {
    match placement {
        DockPlacement::Left => 0.1544,
        DockPlacement::Right => 0.27992,
        DockPlacement::Bottom => 0.3593,
        DockPlacement::Center => 0.,
    }
}

/// 按窗口内容尺寸把占比换算成该区域的默认尺寸。中心区没有独立尺寸，取零。
///
/// 截断而不是四舍五入，跟平台 `.toInt()` 语义一致。
pub fn dock_size_for(placement: DockPlacement, content: Size<Pixels>) -> Pixels {
    let axis = match placement {
        DockPlacement::Left | DockPlacement::Right => content.width,
        DockPlacement::Bottom => content.height,
        DockPlacement::Center => return px(0.),
    };
    px((f32::from(axis) * dock_weight(placement)).floor())
}

/// 布局 profile 应用结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutApplyOutcome {
    pub applied: bool,
    pub profile_id: Option<String>,
    pub failures: Vec<String>,
}

struct ProfileInner {
    profiles: Vec<LayoutProfileDescriptor>,
    applied_versions: HashMap<String, u32>,
    failures: Vec<String>,
}

/// 布局 profile 服务（对应 `ToolWindowLayoutProfileService`）。
#[derive(Clone)]
pub struct ToolWindowLayoutProfileService {
    inner: Rc<RefCell<ProfileInner>>,
}

impl Default for ToolWindowLayoutProfileService {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolWindowLayoutProfileService {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ProfileInner {
                profiles: Vec::new(),
                applied_versions: HashMap::new(),
                failures: Vec::new(),
            })),
        }
    }

    pub fn register(&self, profile: LayoutProfileDescriptor) -> Result<(), String> {
        profile.validate()?;
        let mut inner = self.inner.borrow_mut();
        if inner
            .profiles
            .iter()
            .any(|existing| existing.id == profile.id)
        {
            return Err(format!("布局 profile id 重复: {}", profile.id));
        }
        inner.profiles.push(profile);
        Ok(())
    }

    pub fn unregister(&self, id: &str) -> bool {
        let mut inner = self.inner.borrow_mut();
        let before = inner.profiles.len();
        inner.profiles.retain(|profile| profile.id != id);
        inner.applied_versions.remove(id);
        inner.profiles.len() != before
    }

    pub fn profiles(&self) -> Vec<LayoutProfileDescriptor> {
        self.inner.borrow().profiles.clone()
    }

    pub fn profile(&self, id: &str) -> Option<LayoutProfileDescriptor> {
        self.inner
            .borrow()
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
    }

    /// 按 profileId/newUI 选择 provider：显式 id 优先；否则取首个匹配 newUI 的 profile。
    pub fn select(
        &self,
        profile_id: Option<&str>,
        new_ui: bool,
    ) -> Option<LayoutProfileDescriptor> {
        let inner = self.inner.borrow();
        if let Some(id) = profile_id {
            return inner
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .cloned();
        }
        inner
            .profiles
            .iter()
            .find(|profile| profile.new_ui == new_ui)
            .cloned()
    }

    pub fn applied_version(&self, profile_id: &str) -> u32 {
        self.inner
            .borrow()
            .applied_versions
            .get(profile_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn should_apply(&self, profile: &LayoutProfileDescriptor, has_user_layout: bool) -> bool {
        match profile.apply_mode {
            LayoutApplyMode::SeedOnly => !has_user_layout,
            LayoutApplyMode::ForceOnce => {
                self.applied_version(&profile.id) < profile.migration_version
            }
        }
    }

    pub fn record_applied(&self, profile_id: &str, migration_version: u32) {
        self.inner
            .borrow_mut()
            .applied_versions
            .insert(profile_id.to_string(), migration_version);
    }

    /// 选择 profile 并按 applyMode/migrationVersion 应用到 manager。
    pub fn apply_profile(
        &self,
        profile_id: Option<&str>,
        new_ui: bool,
        manager: &impl ToolWindowManager,
        has_user_layout: bool,
    ) -> LayoutApplyOutcome {
        let Some(profile) = self.select(profile_id, new_ui) else {
            return LayoutApplyOutcome {
                applied: false,
                profile_id: None,
                failures: vec!["未找到匹配的工具窗口布局 profile".to_string()],
            };
        };
        if !self.should_apply(&profile, has_user_layout) {
            return LayoutApplyOutcome {
                applied: false,
                profile_id: Some(profile.id.clone()),
                failures: Vec::new(),
            };
        }
        let failures = manager.apply_layout(profile.layout.clone());
        if failures.is_empty() {
            self.record_applied(&profile.id, profile.migration_version);
        } else {
            self.inner
                .borrow_mut()
                .failures
                .extend(failures.iter().cloned());
        }
        LayoutApplyOutcome {
            applied: failures.is_empty(),
            profile_id: Some(profile.id),
            failures,
        }
    }

    pub fn failures(&self) -> Vec<String> {
        self.inner.borrow().failures.clone()
    }
}

/// 布局持久化存储抽象（产品用 SettingsStore/WindowSessionService 实现；keyide-ui 不直接 fs）。
pub trait LayoutStorage {
    fn load_layout(&self) -> Option<DesktopLayout>;
    fn save_layout(&self, layout: &DesktopLayout) -> Result<(), String>;
}

/// 每工程/窗口工具窗口布局服务（对应 `ProjectFrameToolWindowLayout`）。
pub struct ProjectFrameToolWindowLayout {
    storage: Rc<dyn LayoutStorage>,
    profiles: ToolWindowLayoutProfileService,
}

impl ProjectFrameToolWindowLayout {
    pub fn new(storage: Rc<dyn LayoutStorage>, profiles: ToolWindowLayoutProfileService) -> Self {
        Self { storage, profiles }
    }

    pub fn profiles(&self) -> &ToolWindowLayoutProfileService {
        &self.profiles
    }

    pub fn restore_or_seed(
        &self,
        manager: &impl ToolWindowManager,
        profile_id: Option<&str>,
        new_ui: bool,
    ) -> LayoutApplyOutcome {
        let stored = self.storage.load_layout();
        let has_user_layout = stored.is_some();
        if let Some(layout) = stored {
            let failures = manager.apply_layout(layout);
            if !failures.is_empty() {
                return LayoutApplyOutcome {
                    applied: false,
                    profile_id: profile_id.map(str::to_string),
                    failures,
                };
            }
        }
        let mut outcome = self
            .profiles
            .apply_profile(profile_id, new_ui, manager, has_user_layout);
        if outcome.applied || has_user_layout {
            let snapshot = manager.snapshot();
            if let Err(error) = self.storage.save_layout(&snapshot) {
                outcome.failures.push(error);
            }
        }
        outcome
    }

    pub fn save(&self, manager: &impl ToolWindowManager) -> Result<(), String> {
        self.storage.save_layout(&manager.snapshot())
    }
}

/// 默认布局管理器（对应 `ToolWindowDefaultLayoutManager`）。
pub struct ToolWindowDefaultLayoutManager {
    profiles: ToolWindowLayoutProfileService,
}

impl ToolWindowDefaultLayoutManager {
    pub fn new(profiles: ToolWindowLayoutProfileService) -> Self {
        Self { profiles }
    }

    pub fn apply_default(
        &self,
        manager: &impl ToolWindowManager,
        has_user_layout: bool,
    ) -> LayoutApplyOutcome {
        self.profiles
            .apply_profile(None, true, manager, has_user_layout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_windows::manager::ToolWindowManagerImpl;
    use keyide_platform::tool_windows::ToolWindowAnchor;
    use keyide_platform::ui::toolwindow::{ToolWindowEP, ToolWindowState};
    use std::cell::RefCell as StdRefCell;

    fn layout_with(visible: bool) -> DesktopLayout {
        DesktopLayout {
            version: 1,
            tool_windows: vec![
                ToolWindowState::new("project", ToolWindowAnchor::Left, 0).visible(visible),
            ],
            contents: Default::default(),
        }
    }

    fn new_manager() -> ToolWindowManagerImpl {
        let manager = ToolWindowManagerImpl::new();
        manager
            .register_ep(ToolWindowEP::new("project", "项目", ToolWindowAnchor::Left))
            .unwrap();
        manager.hide("project");
        manager
    }

    struct MemoryStorage {
        layout: StdRefCell<Option<DesktopLayout>>,
    }

    impl MemoryStorage {
        fn new(layout: Option<DesktopLayout>) -> Rc<Self> {
            Rc::new(Self {
                layout: StdRefCell::new(layout),
            })
        }
    }

    impl LayoutStorage for MemoryStorage {
        fn load_layout(&self) -> Option<DesktopLayout> {
            self.layout.borrow().clone()
        }

        fn save_layout(&self, layout: &DesktopLayout) -> Result<(), String> {
            *self.layout.borrow_mut() = Some(layout.clone());
            Ok(())
        }
    }

    #[test]
    fn seed_only_and_force_once_respect_existing_layout_and_migration_version() {
        let service = ToolWindowLayoutProfileService::new();
        service
            .register(
                LayoutProfileDescriptor::new("seed", layout_with(true), LayoutApplyMode::SeedOnly)
                    .with_new_ui(true),
            )
            .unwrap();
        let manager = new_manager();
        let outcome = service.apply_profile(Some("seed"), true, &manager, false);
        assert!(outcome.applied);
        assert!(manager.is_visible("project"));
        assert!(
            !service
                .apply_profile(Some("seed"), true, &manager, true)
                .applied
        );

        let service = ToolWindowLayoutProfileService::new();
        service
            .register(
                LayoutProfileDescriptor::new(
                    "force",
                    layout_with(true),
                    LayoutApplyMode::ForceOnce,
                )
                .with_migration_version(2),
            )
            .unwrap();
        let manager = new_manager();
        assert!(
            service
                .apply_profile(Some("force"), true, &manager, true)
                .applied
        );
        assert_eq!(service.applied_version("force"), 2);
        assert!(
            !service
                .apply_profile(Some("force"), true, &manager, true)
                .applied
        );
        service.unregister("force");
        service
            .register(
                LayoutProfileDescriptor::new(
                    "force",
                    layout_with(true),
                    LayoutApplyMode::ForceOnce,
                )
                .with_migration_version(3),
            )
            .unwrap();
        assert!(
            service
                .apply_profile(Some("force"), true, &manager, true)
                .applied
        );
        assert_eq!(service.applied_version("force"), 3);
    }

    #[test]
    fn profile_selection_prefers_id_then_new_ui_and_project_layout_persists() {
        let service = ToolWindowLayoutProfileService::new();
        service
            .register(
                LayoutProfileDescriptor::new(
                    "classic",
                    layout_with(false),
                    LayoutApplyMode::SeedOnly,
                )
                .with_new_ui(false),
            )
            .unwrap();
        service
            .register(
                LayoutProfileDescriptor::new(
                    "islands",
                    layout_with(true),
                    LayoutApplyMode::SeedOnly,
                )
                .with_new_ui(true),
            )
            .unwrap();
        assert_eq!(
            service.select(None, true).map(|p| p.id),
            Some("islands".to_string())
        );
        assert_eq!(
            service.select(None, false).map(|p| p.id),
            Some("classic".to_string())
        );
        assert_eq!(
            service.select(Some("classic"), true).map(|p| p.id),
            Some("classic".to_string())
        );
        assert!(service.select(Some("missing"), true).is_none());
        assert!(
            service
                .register(LayoutProfileDescriptor::new(
                    "classic",
                    layout_with(true),
                    LayoutApplyMode::SeedOnly
                ))
                .is_err()
        );

        let storage = MemoryStorage::new(None);
        let layout = ProjectFrameToolWindowLayout::new(
            Rc::clone(&storage) as Rc<dyn LayoutStorage>,
            service,
        );
        let manager = new_manager();
        let outcome = layout.restore_or_seed(&manager, Some("islands"), true);
        assert!(outcome.applied);
        assert!(storage.load_layout().is_some());
        assert!(manager.is_visible("project"));

        let manager2 = new_manager();
        let outcome = layout.restore_or_seed(&manager2, Some("islands"), true);
        assert!(!outcome.applied, "已有用户布局只恢复不重新 seed");
        assert!(manager2.is_visible("project"));
        layout.save(&manager2).unwrap();
    }
}
