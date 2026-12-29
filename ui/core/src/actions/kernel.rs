//! 动作内核（F-4）：id 主键、呈现纯函数、载体无关的成员树与全局动作表。
//!
//! 产品/插件通过 [`ActionCatalogProvider`] 提供动作目录，宿主通过 [`ActionHost`] 提供
//! 窗口上下文数据、UI 上下文与动作副作用；本模块不引用根包/产品运行时。

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{Action, AnyWindowHandle, App, Global, ReadGlobal, SharedString, Window};
use keyide_platform::commands::{
    self, CommandAvailability, CommandContext, CommandContribution, CommandToggle,
};
use keyide_platform::extensions::{ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;
use keyide_platform::ui::action::{
    ActionContribution, ActionGroupContribution, ActionId as PlatformActionId, ActionMember,
    ActionUpdateThread, AnAction, AnActionEvent, Presentation as PlatformPresentation,
};
use keyide_platform::ui::data::DataSink;
use keyide_platform::{Application, Project};

use crate::actions::{ActionManagerImpl, ActionRegistration};
use crate::context::UiContext;
use crate::host::{ActionHost, action_host, host_application, host_project};
use crate::tool_windows::registry::Registry as ToolWindowRegistry;

/// 动作主键（legacy 动作表 id；与平台 `ActionId` 相互转换）。
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ActionId(pub SharedString);

impl ActionId {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }
}

/// 消费者位由平台命令契约定义（`CommandPlace` 的产品别名）。
pub use keyide_platform::commands::CommandPlace as Place;

/// 条目怎么产出动作值。
#[derive(Clone)]
pub enum Kind {
    Live {
        make: Rc<dyn Fn() -> Box<dyn Action>>,
        enabled: Rc<dyn Fn(&App) -> bool>,
    },
    Stub,
}

/// 动态状态提供器：由平台命令贡献的状态契约适配到宿主 `App` 上下文。
pub type EntryAvailability = Rc<dyn Fn(&App, Place) -> CommandAvailability>;

/// 注册表里的一行。
#[derive(Clone)]
pub struct Entry {
    pub text: SharedString,
    pub icon: Option<SharedString>,
    /// 菜单行右侧展示的快捷键文本（IDEA 默认键位表真值；只展示，不注册键位）。
    pub shortcut: Option<SharedString>,
    pub places: &'static [Place],
    pub kind: Kind,
    pub availability: Option<EntryAvailability>,
    pub toggle: CommandToggle,
    pub readiness: Option<keyide_platform::readiness::ReadinessKind>,
}

impl Entry {
    pub fn stub(text: impl Into<SharedString>, places: &'static [Place]) -> Self {
        Self {
            text: text.into(),
            icon: None,
            shortcut: None,
            places,
            kind: Kind::Stub,
            availability: None,
            toggle: CommandToggle::None,
            readiness: None,
        }
    }

    pub fn live(
        text: impl Into<SharedString>,
        places: &'static [Place],
        make: impl Fn() -> Box<dyn Action> + 'static,
    ) -> Self {
        Self {
            text: text.into(),
            icon: None,
            shortcut: None,
            places,
            kind: Kind::Live {
                make: Rc::new(make),
                enabled: Rc::new(|_| true),
            },
            availability: None,
            toggle: CommandToggle::None,
            readiness: None,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn with_readiness(mut self, kind: keyide_platform::readiness::ReadinessKind) -> Self {
        self.readiness = Some(kind);
        self
    }

    pub fn shortcut_only(
        text: impl Into<SharedString>,
        make: impl Fn() -> Box<dyn Action> + 'static,
    ) -> Self {
        Self::live(text, &[], make)
    }

    pub fn enabled(&self, cx: &App) -> bool {
        match &self.kind {
            Kind::Stub => false,
            Kind::Live { enabled, .. } => enabled(cx),
        }
    }

    pub fn availability(&self, cx: &App, place: Place) -> CommandAvailability {
        self.availability
            .as_ref()
            .map_or(CommandAvailability::ENABLED, |provider| provider(cx, place))
    }
}

/// 组树的成员。
#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Action(ActionId),
    Group(Group),
    Separator,
}

/// 一组。
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: ActionId,
    pub title: SharedString,
    pub popup: bool,
    pub children: Vec<Member>,
    /// 分组图标键（`MenuNode::Submenu.icon`，如 GitHub / GitLab 子菜单）。
    pub icon: Option<SharedString>,
}

impl Group {
    pub fn new(
        id: ActionId,
        title: impl Into<SharedString>,
        popup: bool,
        children: Vec<Member>,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            popup,
            children,
            icon: None,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// 占位条目垫底用的动作值。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct Unimplemented;

/// 插件动作的通用派发载体：按 id 到 `ActionRegistry` 的 handler 表里取出回调执行。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct InvokePluginAction(pub SharedString);

/// 一条动作在某个位上该长什么样。
#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    pub text: SharedString,
    pub enabled: bool,
    pub visible: bool,
    pub checked: bool,
    pub toggle: CommandToggle,
}

/// Product-specific presentation of a top-level menu. An empty `sections` list hides
/// the menu in that context; `None` keeps the registered order and separators.
#[derive(Clone, Copy, Default)]
pub struct MainMenuLayout {
    pub width: Option<f32>,
    pub sections: Option<&'static [&'static [&'static str]]>,
    pub show_current_window: bool,
}

/// 动作目录提供者（产品包实现；目录数据/菜单标题/动作 id 只住产品包）。
pub trait ActionCatalogProvider: 'static {
    fn entries(&self) -> Vec<(ActionId, Entry)>;
    fn top_level(&self, window_members: Vec<Member>) -> Vec<Group>;

    fn main_menu_layout(&self, _id: &ActionId, _home: bool) -> MainMenuLayout {
        MainMenuLayout::default()
    }

    fn action_contributions(&self) -> Vec<ActionContribution> {
        self.entries()
            .into_iter()
            .map(|(entry_id, entry)| {
                let mut contribution =
                    ActionContribution::new(entry_id.as_str(), entry.text.to_string())
                        .with_places(
                            entry
                                .places
                                .iter()
                                .map(|place| place.action_place().to_string()),
                        )
                        .with_toggle(entry.toggle);
                if let Some(icon) = &entry.icon {
                    contribution = contribution.with_icon(icon.to_string());
                }
                if matches!(entry.kind, Kind::Stub) {
                    contribution = contribution.as_stub();
                } else {
                    contribution = contribution.with_update_thread(ActionUpdateThread::Ui);
                }
                contribution
            })
            .collect()
    }

    fn group_contributions(&self, window_members: Vec<Member>) -> Vec<ActionGroupContribution> {
        self.top_level(window_members)
            .iter()
            .map(group_to_contribution)
            .collect()
    }
}

struct ActionCatalogState(Option<Rc<dyn ActionCatalogProvider>>);

impl Global for ActionCatalogState {}

/// 安装动作目录提供者（产品安装时由组合根调用；覆盖已有实现）。
pub fn install_action_catalog_provider(cx: &mut App, provider: Rc<dyn ActionCatalogProvider>) {
    cx.set_global(ActionCatalogState(Some(provider)));
}

/// 当前动作目录提供者；未安装返回 `None`。
pub fn action_catalog_provider(cx: &App) -> Option<Rc<dyn ActionCatalogProvider>> {
    cx.try_global::<ActionCatalogState>()
        .and_then(|state| state.0.clone())
}

/// 产品动作目录的声明式 DTO 贡献（供组合根注册到 `ACTION_EP`）。
pub fn catalog_action_contributions(cx: &App) -> Vec<ActionContribution> {
    action_catalog_provider(cx)
        .map(|provider| provider.action_contributions())
        .unwrap_or_default()
}

/// 产品动作目录的声明式组 DTO 贡献（供组合根注册到 `ACTION_GROUP_EP`）。
pub fn catalog_group_contributions(
    cx: &App,
    window_members: Vec<Member>,
) -> Vec<ActionGroupContribution> {
    action_catalog_provider(cx)
        .map(|provider| provider.group_contributions(window_members))
        .unwrap_or_default()
}

fn group_to_contribution(group: &Group) -> ActionGroupContribution {
    ActionGroupContribution::new(group.id.as_str(), group.title.to_string())
        .with_popup(group.popup)
        .with_children(group.children.iter().map(member_to_contribution))
}

fn member_to_contribution(member: &Member) -> ActionMember {
    match member {
        Member::Action(id) => {
            ActionMember::Action(keyide_platform::ui::action::ActionId::new(id.as_str()))
        }
        Member::Group(group) => ActionMember::Group(Box::new(group_to_contribution(group))),
        Member::Separator => ActionMember::Separator,
    }
}

/// 产品 UI 适配层给平台命令提供执行上下文；GPUI 类型只在这里出现。
pub struct ActionContext<'a> {
    app: &'a mut App,
    window: Option<AnyWindowHandle>,
    application: Application,
    project: Option<Project>,
}

impl<'a> ActionContext<'a> {
    pub fn for_window(window: &Window, app: &'a mut App) -> Self {
        Self::resolve(Some(window.window_handle()), app)
    }

    fn resolve(window: Option<AnyWindowHandle>, app: &'a mut App) -> Self {
        let host = action_host(app);
        let application = host
            .as_ref()
            .and_then(|host| host.application(app, window))
            .or_else(|| host_application(app))
            .unwrap_or_else(|| Application::new(keyide_platform::paths::config_dir()));
        let project = host
            .as_ref()
            .and_then(|host| host.project(app, window))
            .or_else(|| host_project(app));
        Self {
            app,
            window,
            application,
            project,
        }
    }
}

impl CommandContext for ActionContext<'_> {
    fn application(&self) -> &Application {
        &self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    fn data(&self, key: &str) -> Option<String> {
        action_host(self.app).and_then(|host| host.context_data(self.app, self.window, key))
    }

    fn native_app_mut(&mut self) -> Option<&mut dyn Any> {
        Some(&mut *self.app)
    }
}

struct AppAvailabilityContext<'a> {
    host: Rc<dyn ActionHost>,
    application: Application,
    project: Option<Project>,
    app: &'a App,
    place: Place,
}

impl CommandContext for AppAvailabilityContext<'_> {
    fn application(&self) -> &Application {
        &self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }

    fn place(&self) -> Option<Place> {
        Some(self.place)
    }

    fn data(&self, key: &str) -> Option<String> {
        self.host.context_data(self.app, None, key)
    }
}

fn plugin_availability(contribution: &CommandContribution) -> Option<EntryAvailability> {
    let provider = contribution.availability.clone()?;
    Some(Rc::new(move |cx, place| {
        let Some(host) = action_host(cx) else {
            return CommandAvailability::ENABLED;
        };
        let Some(application) = host.application(cx, None) else {
            return CommandAvailability::ENABLED;
        };
        let context = AppAvailabilityContext {
            project: host.project(cx, None),
            host,
            application,
            app: cx,
            place,
        };
        provider(&context)
    }))
}

/// 产品侧动作扩展点：直接复用平台命令契约扩展点。
pub const ACTION_EP: ExtensionPoint<CommandContribution> = commands::COMMAND_EP;

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    commands::declare_extensions(application)
}

#[allow(dead_code)]
pub fn contribute_plugin_action(host: &mut PluginHost<'_>, contribution: CommandContribution) {
    commands::contribute(host, contribution);
}

/// 全局动作表。
#[derive(Default)]
pub struct ActionRegistry {
    entries: HashMap<ActionId, Entry>,
    top_level: Vec<Group>,
    plugin_commands: HashMap<ActionId, CommandContribution>,
    /// UIF-1 通用动作管理器：登记与呈现由 keyide-ui 实现，旧表字段保留兼容。
    pub manager: ActionManagerImpl,
}

impl Global for ActionRegistry {}

impl ActionRegistry {
    pub fn entry(&self, id: ActionId) -> Option<&Entry> {
        self.entries.get(&id)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&ActionId, &Entry)> {
        self.entries.iter()
    }

    pub fn groups(&self) -> &[Group] {
        &self.top_level
    }

    pub fn register_plugin_command(&mut self, id: ActionId, command: CommandContribution) {
        self.plugin_commands.insert(id, command);
    }

    pub fn plugin_command(&self, id: &ActionId) -> Option<CommandContribution> {
        self.plugin_commands.get(id).cloned()
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn register(&mut self, id: ActionId, entry: Entry) -> Option<String> {
        if self.entries.contains_key(&id) {
            return Some(format!("动作 id 重复登记: {}", id.as_str()));
        }
        let registration = ActionRegistration::new(Rc::new(EntryAction {
            entry: entry.clone(),
        }))
        .with_command_places(entry.places)
        .with_toggle(entry.toggle)
        .with_text(entry.text.to_string());
        let registration = if let Some(icon) = &entry.icon {
            registration.with_icon(icon.to_string())
        } else {
            registration
        };
        let registration = if let Some(readiness) = entry.readiness {
            registration.with_readiness(readiness)
        } else {
            registration
        };
        if let Err(error) = self.manager.add_action(platform_id(&id), registration) {
            return Some(error);
        }
        self.entries.insert(id, entry);
        None
    }

    pub fn contribute(&mut self, group: Group) -> Option<String> {
        if let Some(unknown) = first_unknown(&group, &self.entries) {
            return Some(format!(
                "组 {} 引用了未登记的动作 id: {}",
                group.id.as_str(),
                unknown.as_str()
            ));
        }
        let contribution = group_contribution(&group);
        if let Err(error) = self.manager.add_group(contribution) {
            return Some(error);
        }
        self.top_level.push(group);
        None
    }
}

fn platform_id(id: &ActionId) -> PlatformActionId {
    PlatformActionId::new(id.as_str())
}

fn group_contribution(group: &Group) -> ActionGroupContribution {
    let mut contribution = ActionGroupContribution::new(group.id.as_str(), group.title.to_string())
        .with_popup(group.popup);
    for member in &group.children {
        contribution.children.push(member_to_contribution(member));
    }
    contribution
}

struct EntryAction {
    entry: Entry,
}

impl AnAction for EntryAction {
    fn template_presentation(&self) -> PlatformPresentation {
        let mut presentation = PlatformPresentation::default()
            .with_text(self.entry.text.to_string())
            .with_toggle(self.entry.toggle)
            .with_enabled(matches!(self.entry.kind, Kind::Live { .. }));
        if let Some(icon) = &self.entry.icon {
            presentation = presentation.with_icon(icon.to_string());
        }
        presentation
    }

    fn update(&self, event: &mut AnActionEvent<'_>) {
        let place = Place::from_action_place(event.place()).unwrap_or(Place::MainMenu);
        let Some(app) = event.native_host::<App>() else {
            let live = matches!(self.entry.kind, Kind::Live { .. });
            let presentation = event.presentation_mut();
            presentation.enabled = live && presentation.enabled;
            presentation.toggle = self.entry.toggle;
            return;
        };
        let availability = self.entry.availability(app, place);
        let live = matches!(self.entry.kind, Kind::Live { .. });
        let live_enabled = self.entry.enabled(app);
        let presentation = event.presentation_mut();
        presentation.visible = availability.visible;
        presentation.enabled = live && live_enabled && availability.enabled;
        presentation.checked = availability.checked;
        presentation.toggle = self.entry.toggle;
    }

    fn action_update_thread(&self) -> ActionUpdateThread {
        ActionUpdateThread::Ui
    }
}

fn first_unknown(group: &Group, entries: &HashMap<ActionId, Entry>) -> Option<ActionId> {
    for member in &group.children {
        match member {
            Member::Separator => {}
            Member::Action(id) => {
                if !entries.contains_key(id) {
                    return Some(id.clone());
                }
            }
            Member::Group(child) => {
                if let Some(id) = first_unknown(child, entries) {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// 呈现：纯函数、O(1)。未登记 id 一律不可见且置灰，但文本回得去。
pub fn present(id: ActionId, place: Place, cx: &App) -> Presentation {
    let registry = ActionRegistry::global(cx);
    if registry.entry(id.clone()).is_none() {
        return Presentation {
            text: SharedString::from(id.as_str()),
            enabled: false,
            visible: false,
            checked: false,
            toggle: CommandToggle::None,
        };
    }
    let context = action_host(cx)
        .map(|host| host.ui_context(cx, None))
        .unwrap_or_else(|| UiContext::from_snapshot(DataSink::new().into_snapshot(), 0));
    let platform = registry.manager.presentation(
        &platform_id(&id),
        place.action_place(),
        &context,
        Some(cx as &dyn Any),
    );
    Presentation {
        text: platform
            .text
            .map(SharedString::from)
            .unwrap_or_else(|| SharedString::from(id.as_str())),
        enabled: platform.enabled,
        visible: platform.visible,
        checked: platform.checked,
        toggle: platform.toggle,
    }
}

fn log_error(cx: &App, message: &str) {
    if let Some(host) = action_host(cx) {
        host.log_error(message);
    } else {
        eprintln!("{message}");
    }
}

/// 建表（组合根在插件装载后调用；失败逐条出声，零条目拒绝挂半成品表）。
pub fn install(cx: &mut App) {
    let (registry, failures, missing_panel_registry) = build_registry(cx);
    if missing_panel_registry {
        log_missing_panel_registry(cx);
    }
    if registry.entry_count() == 0 {
        log_error(
            cx,
            "动作表装配失败: 注册表里一条动作都没登记上，菜单栏将是空表",
        );
    }
    cx.set_global(registry);
    for failure in failures {
        log_error(cx, &format!("动作表登记失败: {failure}"));
    }
}

/// 运行时插件启停/崩溃后重建动作表。
pub fn refresh_application_actions(cx: &mut App) {
    let (registry, failures, missing_panel_registry) = build_registry(cx);
    if missing_panel_registry {
        log_missing_panel_registry(cx);
    }
    if registry.entry_count() == 0 {
        log_error(
            cx,
            "动作表重建失败: 注册表里一条动作都没登记上，菜单栏将是空表",
        );
    }
    cx.set_global(registry);
    crate::actions::state::bump(cx);
    cx.refresh_windows();
    for failure in failures {
        log_error(cx, &format!("动作表登记失败: {failure}"));
    }
}

fn log_missing_panel_registry(cx: &App) {
    log_error(
        cx,
        "动作表装配顺序: 动作表先于面板注册表装配，窗口组已退化为空槽；顺序要求见 src/app.rs:79→:90",
    );
}

fn build_registry(cx: &App) -> (ActionRegistry, Vec<String>, bool) {
    let mut registry = ActionRegistry::default();
    let mut failures = Vec::new();
    let Some(catalog) = action_catalog_provider(cx) else {
        failures.push("未安装动作目录提供者（ActionCatalogProvider）".to_string());
        return (registry, failures, false);
    };
    for (entry_id, entry) in catalog.entries() {
        if let Some(failure) = registry.register(entry_id, entry) {
            failures.push(failure);
        }
    }
    let application = host_application(cx);
    if let Some(application) = application.as_ref() {
        for entry in application.extensions().items(&ACTION_EP) {
            let contribution = &*entry.value;
            let id = ActionId::new(contribution.id.clone());
            let action_id = contribution.id.clone();
            let make = move || {
                Box::new(InvokePluginAction(SharedString::from(action_id.clone())))
                    as Box<dyn Action>
            };
            let adapted = Entry {
                text: SharedString::from(contribution.text.clone()),
                icon: contribution
                    .icon
                    .as_ref()
                    .map(|icon| SharedString::from(icon.clone())),
                shortcut: None,
                places: contribution.places,
                kind: Kind::Live {
                    make: Rc::new(make),
                    enabled: Rc::new(|_| true),
                },
                availability: plugin_availability(contribution),
                toggle: contribution.toggle,
                readiness: None,
            };
            match registry.register(id.clone(), adapted) {
                Some(failure) => failures.push(failure),
                None => registry.register_plugin_command(id, contribution.clone()),
            }
        }
    }
    let mut missing_panel_registry = false;
    let window_members = if let Some(panels) = cx.try_global::<ToolWindowRegistry>() {
        failures.extend(super::views::entries(panels, &mut registry));
        let mut members = super::views::members(panels);
        members.push(Member::Separator);
        members.push(Member::Action(ActionId::new("ResetToolWindowLayout")));
        members
    } else {
        missing_panel_registry = true;
        Vec::new()
    };
    for group in catalog.top_level(window_members) {
        if let Some(failure) = registry.contribute(group) {
            failures.push(failure);
        }
    }
    if let Some(application) = application.as_ref() {
        failures.extend(registry.manager.ingest_action_contributions(application));
        failures.extend(registry.manager.ingest_legacy_commands(application));
    }
    (registry, failures, missing_panel_registry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
    #[action(namespace = action, no_json)]
    struct Probe;

    struct ProbeCatalog;

    impl ActionCatalogProvider for ProbeCatalog {
        fn entries(&self) -> Vec<(ActionId, Entry)> {
            vec![(
                ActionId::new("Probe"),
                Entry::live("探测", crate::actions::builtin::MENU_SEARCH, || {
                    Box::new(Probe)
                }),
            )]
        }

        fn top_level(&self, _window_members: Vec<Member>) -> Vec<Group> {
            vec![Group::new(
                ActionId::new("Root"),
                "根",
                true,
                vec![Member::Action(ActionId::new("Probe"))],
            )]
        }
    }

    #[gpui_kit::test]
    fn missing_catalog_provider_degrades_and_installed_provider_builds_registry(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            assert!(action_catalog_provider(cx).is_none());
            assert!(catalog_action_contributions(cx).is_empty());
            install(cx);
            assert_eq!(ActionRegistry::global(cx).entry_count(), 0);
            assert!(!present(ActionId::new("Probe"), Place::MainMenu, cx).visible);
        });
        cx.update(|cx| {
            install_action_catalog_provider(cx, Rc::new(ProbeCatalog));
            assert!(action_catalog_provider(cx).is_some());
            assert_eq!(catalog_action_contributions(cx).len(), 1);
            assert_eq!(catalog_group_contributions(cx, Vec::new()).len(), 1);
            install(cx);
            let registry = ActionRegistry::global(cx);
            assert_eq!(registry.entry_count(), 1);
            assert_eq!(registry.groups().len(), 1);
            let presentation = present(ActionId::new("Probe"), Place::MainMenu, cx);
            assert!(presentation.visible);
            assert!(presentation.enabled);
        });
    }
}
