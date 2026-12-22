//! 状态栏宿主与 widget 工厂模型（UIF-6）：`StatusBar` / `StatusBarWidgetFactory` /
//! `StatusBarWidgetInstance` / `StatusBarWidgetModel` / `StatusBarContext`。
//!
//! 对应 IntelliJ `StatusBar`/`StatusBarWidgetFactory`/`StatusBarWidget`；宿主渲染继续
//! 由产品侧 gpui-kit 状态栏承载，本模块负责工厂生命周期、可用性、用户显隐与快照。

pub mod manager;

pub use manager::{
    StatusBarWidgetPersistence, StatusBarWidgetsManager, StatusBarWidgetsManagerSnapshot,
};

use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::status_bar::{StatusBarSide, StatusBarWidget};
use keyide_platform::ui::status_bar::{
    StatusBarWidgetFactoryDescriptor, factories as factory_descriptors,
};

/// 状态栏运行时上下文（工程类型、活动编辑器、模态状态）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusBarContext {
    pub project_type: String,
    pub editor_file: Option<String>,
    pub modal: bool,
}

impl StatusBarContext {
    pub fn new(project_type: impl Into<String>) -> Self {
        Self {
            project_type: project_type.into(),
            editor_file: None,
            modal: false,
        }
    }

    pub fn with_editor_file(mut self, file: impl Into<String>) -> Self {
        self.editor_file = Some(file.into());
        self
    }

    pub fn modal(mut self) -> Self {
        self.modal = true;
        self
    }
}

/// 状态栏 widget 实例（由工厂创建，宿主渲染读取其展示数据）。
pub trait StatusBarWidgetInstance {
    fn id(&self) -> &str;
    fn display_name(&self) -> String;
    fn text(&self) -> String;
    fn tooltip(&self) -> Option<String> {
        None
    }
    fn icon(&self) -> Option<String> {
        None
    }
    fn command(&self) -> Option<String> {
        None
    }
}

/// 状态栏 widget 工厂（对应 IntelliJ `StatusBarWidgetFactory`）。
pub trait StatusBarWidgetFactory {
    fn id(&self) -> &str;
    fn display_name(&self) -> String;
    fn order(&self) -> i32 {
        0
    }
    fn side(&self) -> StatusBarSide {
        StatusBarSide::Left
    }
    fn editor_based(&self) -> bool {
        false
    }
    fn visible_by_default(&self) -> bool {
        true
    }
    fn is_available(&self, context: &StatusBarContext) -> bool {
        let _ = context;
        true
    }
    fn can_be_enabled_on(&self, project_type: &str) -> bool {
        let _ = project_type;
        true
    }
    fn create_widget(&self, context: &StatusBarContext) -> Rc<dyn StatusBarWidgetInstance>;
    fn dispose_widget(&self, widget: &Rc<dyn StatusBarWidgetInstance>) {
        let _ = widget;
    }
}

/// 渲染用 widget 快照模型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarWidgetModel {
    pub id: String,
    pub display_name: String,
    pub text: String,
    pub tooltip: Option<String>,
    pub icon: Option<String>,
    pub command: Option<String>,
    pub side: StatusBarSide,
    pub order: i32,
    pub editor_based: bool,
}

/// 由 EP 描述符驱动的通用 widget 实例。
#[derive(Clone, Debug)]
pub struct DescriptorStatusBarWidget {
    descriptor: StatusBarWidgetFactoryDescriptor,
}

impl StatusBarWidgetInstance for DescriptorStatusBarWidget {
    fn id(&self) -> &str {
        &self.descriptor.id
    }

    fn display_name(&self) -> String {
        self.descriptor.display_name.clone()
    }

    fn text(&self) -> String {
        self.descriptor.text.clone()
    }

    fn tooltip(&self) -> Option<String> {
        self.descriptor.tooltip.clone()
    }

    fn icon(&self) -> Option<String> {
        self.descriptor.icon.clone()
    }

    fn command(&self) -> Option<String> {
        self.descriptor.command.clone()
    }
}

/// 由 EP 描述符驱动的 widget 工厂（默认文本/图标/命令；产品可注册自定义工厂覆盖）。
#[derive(Clone, Debug)]
pub struct DescriptorStatusBarWidgetFactory {
    descriptor: StatusBarWidgetFactoryDescriptor,
}

impl DescriptorStatusBarWidgetFactory {
    pub fn new(descriptor: StatusBarWidgetFactoryDescriptor) -> Self {
        Self { descriptor }
    }

    pub fn descriptor(&self) -> &StatusBarWidgetFactoryDescriptor {
        &self.descriptor
    }
}

impl StatusBarWidgetFactory for DescriptorStatusBarWidgetFactory {
    fn id(&self) -> &str {
        &self.descriptor.id
    }

    fn display_name(&self) -> String {
        self.descriptor.display_name.clone()
    }

    fn order(&self) -> i32 {
        self.descriptor.order
    }

    fn side(&self) -> StatusBarSide {
        self.descriptor.side
    }

    fn editor_based(&self) -> bool {
        self.descriptor.editor_based
    }

    fn visible_by_default(&self) -> bool {
        self.descriptor.visible_by_default
    }

    fn is_available(&self, context: &StatusBarContext) -> bool {
        if !self.descriptor.is_available_for(&context.project_type) {
            return false;
        }
        !self.descriptor.editor_based || context.editor_file.is_some()
    }

    fn can_be_enabled_on(&self, project_type: &str) -> bool {
        self.descriptor.can_be_enabled_on_project(project_type)
    }

    fn create_widget(&self, _context: &StatusBarContext) -> Rc<dyn StatusBarWidgetInstance> {
        Rc::new(DescriptorStatusBarWidget {
            descriptor: self.descriptor.clone(),
        })
    }
}

/// 旧 `StatusBarWidget` EP 的工厂适配器（保持旧渲染/顺序/隐藏语义）。
#[derive(Clone, Debug)]
pub struct LegacyStatusBarWidgetFactory {
    widget: StatusBarWidget,
}

impl LegacyStatusBarWidgetFactory {
    pub fn new(widget: StatusBarWidget) -> Self {
        Self { widget }
    }
}

impl StatusBarWidgetFactory for LegacyStatusBarWidgetFactory {
    fn id(&self) -> &str {
        &self.widget.id
    }

    fn display_name(&self) -> String {
        self.widget.id.clone()
    }

    fn order(&self) -> i32 {
        self.widget.order
    }

    fn side(&self) -> StatusBarSide {
        self.widget.side
    }

    fn visible_by_default(&self) -> bool {
        self.widget.visible
    }

    fn create_widget(&self, _context: &StatusBarContext) -> Rc<dyn StatusBarWidgetInstance> {
        Rc::new(self.widget.clone())
    }
}

impl StatusBarWidgetInstance for StatusBarWidget {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> String {
        self.id.clone()
    }

    fn text(&self) -> String {
        self.text.clone()
    }

    fn tooltip(&self) -> Option<String> {
        self.tooltip.clone()
    }

    fn icon(&self) -> Option<String> {
        self.icon.clone()
    }

    fn command(&self) -> Option<String> {
        self.command.clone()
    }
}

/// 状态栏宿主模型：持有上下文与 widget 管理器，输出按侧别/顺序排序的快照。
pub struct StatusBar {
    manager: StatusBarWidgetsManager,
    context: StatusBarContext,
}

impl StatusBar {
    pub fn new(context: StatusBarContext) -> Self {
        Self {
            manager: StatusBarWidgetsManager::new(),
            context,
        }
    }

    /// 从应用扩展点构建：新 `keyide.statusBarWidgetFactory` + 旧 `keyide.statusBar.widget`。
    pub fn from_application(application: &Application, context: StatusBarContext) -> Self {
        let mut status_bar = Self::new(context);
        let _ = status_bar.manager.register_application(application);
        status_bar.update();
        status_bar
    }

    pub fn context(&self) -> &StatusBarContext {
        &self.context
    }

    pub fn set_context(&mut self, context: StatusBarContext) {
        self.context = context;
        self.update();
    }

    pub fn update(&mut self) {
        self.manager.update(&self.context);
    }

    pub fn manager(&self) -> &StatusBarWidgetsManager {
        &self.manager
    }

    pub fn manager_mut(&mut self) -> &mut StatusBarWidgetsManager {
        &mut self.manager
    }

    pub fn widgets(&self, side: StatusBarSide) -> Vec<StatusBarWidgetModel> {
        self.manager.widgets(side)
    }

    pub fn left(&self) -> Vec<StatusBarWidgetModel> {
        self.widgets(StatusBarSide::Left)
    }

    pub fn right(&self) -> Vec<StatusBarWidgetModel> {
        self.widgets(StatusBarSide::Right)
    }

    pub fn active_count(&self) -> usize {
        self.manager.active_count()
    }

    pub fn dispose(&mut self) {
        self.manager.dispose_all();
    }
}

/// 读取应用扩展点中的新工厂描述符（供管理器注册）。
pub(crate) fn application_factory_descriptors(
    application: &Application,
) -> Vec<StatusBarWidgetFactoryDescriptor> {
    factory_descriptors(application)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use keyide_platform::status_bar::contribute as contribute_legacy;
    use keyide_platform::ui::status_bar::{
        StatusBarWidgetFactoryDescriptor, contribute_factory, declare_extensions,
    };
    use std::cell::Cell;

    struct StatusPlugin;

    impl Plugin for StatusPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("ui-status-plugin", "UI Status Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("ep.branch", "分支")
                    .with_text("main")
                    .with_tooltip("分支")
                    .with_icon("vcs")
                    .with_command("Vcs.Branch")
                    .on_side(StatusBarSide::Left)
                    .with_order(10),
            );
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("ep.editor", "编辑器")
                    .with_text("UTF-8")
                    .editor_based()
                    .on_side(StatusBarSide::Right)
                    .with_order(5),
            );
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("ep.hidden", "默认隐藏")
                    .with_text("隐藏")
                    .hidden_by_default(),
            );
            contribute_legacy(
                host,
                StatusBarWidget::new("legacy.right", "旧右")
                    .with_tooltip("旧")
                    .on_side(StatusBarSide::Right)
                    .with_order(15),
            );
            contribute_legacy(
                host,
                StatusBarWidget::new("legacy.hidden", "旧隐藏")
                    .hidden()
                    .on_side(StatusBarSide::Right)
                    .with_order(-1),
            );
        }
    }

    fn app() -> Application {
        let application = Application::new(
            std::env::temp_dir().join(format!("keyide-ui-status-bar-{}", std::process::id())),
        );
        declare_extensions(&application).expect("声明状态栏工厂 EP");
        keyide_platform::status_bar::declare_extensions(&application).expect("声明旧状态栏 EP");
        let report = application.load_plugins(&[&StatusPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        application
    }

    #[test]
    fn status_bar_host_ingests_new_and_legacy_eps_and_filters_by_context() {
        let application = app();
        let mut status_bar = StatusBar::from_application(
            &application,
            StatusBarContext::new("demo").with_editor_file("src/main.rs"),
        );
        let left: Vec<_> = status_bar.left().into_iter().map(|w| w.id).collect();
        assert_eq!(left, ["ep.branch"]);
        let right: Vec<_> = status_bar.right().into_iter().map(|w| w.id).collect();
        // 右侧按 order 排序：ep.editor(5) -> legacy.right(15)；隐藏项不激活。
        assert_eq!(right, ["ep.editor", "legacy.right"]);
        let branch = status_bar
            .manager()
            .active_widget("ep.branch")
            .expect("分支实例");
        assert_eq!(branch.text(), "main");
        assert_eq!(branch.tooltip().as_deref(), Some("分支"));
        assert_eq!(branch.icon().as_deref(), Some("vcs"));
        assert_eq!(branch.command().as_deref(), Some("Vcs.Branch"));
        assert_eq!(status_bar.active_count(), 3);
        assert!(!status_bar.manager().is_active("ep.hidden"));
        assert!(!status_bar.manager().is_active("legacy.hidden"));

        // 编辑器类 widget：无活动编辑器时不可用/被释放；重新打开编辑器后重建。
        status_bar.set_context(StatusBarContext::new("demo"));
        assert!(!status_bar.manager().is_active("ep.editor"));
        assert_eq!(
            status_bar
                .right()
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            ["legacy.right"]
        );
        status_bar.set_context(StatusBarContext::new("demo").with_editor_file("a.rs"));
        assert!(status_bar.manager().is_active("ep.editor"));

        // 工程类型限制：不在 canBeEnabledOn 中则不创建。
        let mut bar = StatusBar::new(StatusBarContext::new("other"));
        bar.manager_mut()
            .register_descriptor(
                StatusBarWidgetFactoryDescriptor::new("typed", "限定")
                    .with_text("T")
                    .can_be_enabled_on("special"),
            )
            .expect("注册");
        bar.update();
        assert!(!bar.manager().is_active("typed"));
        bar.set_context(StatusBarContext::new("special"));
        assert!(bar.manager().is_active("typed"));
    }

    struct FakeWidget {
        id: String,
        created: Rc<Cell<u32>>,
    }

    impl StatusBarWidgetInstance for FakeWidget {
        fn id(&self) -> &str {
            &self.id
        }
        fn display_name(&self) -> String {
            self.id.clone()
        }
        fn text(&self) -> String {
            format!("{}#{}", self.id, self.created.get())
        }
    }

    struct FakeFactory {
        id: String,
        created: Rc<Cell<u32>>,
        disposed: Rc<Cell<u32>>,
    }

    impl StatusBarWidgetFactory for FakeFactory {
        fn id(&self) -> &str {
            &self.id
        }
        fn display_name(&self) -> String {
            self.id.clone()
        }
        fn create_widget(&self, _context: &StatusBarContext) -> Rc<dyn StatusBarWidgetInstance> {
            self.created.set(self.created.get() + 1);
            Rc::new(FakeWidget {
                id: self.id.clone(),
                created: Rc::clone(&self.created),
            })
        }
        fn dispose_widget(&self, _widget: &Rc<dyn StatusBarWidgetInstance>) {
            self.disposed.set(self.disposed.get() + 1);
        }
    }

    #[test]
    fn factory_lifecycle_user_toggle_and_persistence_round_trip() {
        let created = Rc::new(Cell::new(0));
        let disposed = Rc::new(Cell::new(0));
        let mut manager = StatusBarWidgetsManager::new();
        assert!(manager.register_factory(Rc::new(FakeFactory {
            id: "fake".to_string(),
            created: Rc::clone(&created),
            disposed: Rc::clone(&disposed),
        })));
        assert!(!manager.register_factory(Rc::new(FakeFactory {
            id: "fake".to_string(),
            created: Rc::clone(&created),
            disposed: Rc::clone(&disposed),
        })));
        let context = StatusBarContext::new("demo");
        manager.update(&context);
        assert_eq!(created.get(), 1);
        assert!(manager.is_active("fake"));
        assert!(manager.is_enabled("fake"));
        manager.update(&context);
        assert_eq!(created.get(), 1, "上下文不变复用实例");

        // 用户关闭 -> 释放实例；重新启用 -> 重建。
        assert!(manager.set_user_enabled("fake", false));
        assert!(!manager.is_enabled("fake"));
        assert_eq!(disposed.get(), 1);
        assert!(!manager.is_active("fake"));
        assert!(!manager.set_user_enabled("unknown", true));
        assert!(manager.set_user_enabled("fake", true));
        assert_eq!(created.get(), 2);

        // 持久化往返。
        let store = MemoryPersistence::default();
        manager.set_user_enabled("fake", false);
        manager.save_to(&store);
        assert_eq!(store.load().get("fake"), Some(&false));
        let mut restored = StatusBarWidgetsManager::new();
        restored.register_factory(Rc::new(FakeFactory {
            id: "fake".to_string(),
            created: Rc::clone(&created),
            disposed: Rc::clone(&disposed),
        }));
        restored.load_from(&store);
        restored.update(&context);
        assert!(!restored.is_enabled("fake"));
        assert!(!restored.is_active("fake"));
        restored.reset_defaults();
        assert!(restored.is_enabled("fake"));
        restored.update(&context);
        assert!(restored.is_active("fake"));

        // 注销工厂释放实例。
        let before = disposed.get();
        assert!(restored.unregister_factory("fake"));
        assert_eq!(disposed.get(), before + 1);
        assert!(!restored.unregister_factory("fake"));
        restored.dispose_all();
    }

    #[derive(Default)]
    struct MemoryPersistence {
        state: std::cell::RefCell<std::collections::BTreeMap<String, bool>>,
    }

    impl StatusBarWidgetPersistence for MemoryPersistence {
        fn load(&self) -> std::collections::BTreeMap<String, bool> {
            self.state.borrow().clone()
        }
        fn save(&self, state: &std::collections::BTreeMap<String, bool>) {
            *self.state.borrow_mut() = state.clone();
        }
    }
}
