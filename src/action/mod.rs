//! M5 动作内核：id 主键、呈现纯函数、载体无关的成员树（spec §4）。
//!
//! 借 IntelliJ Platform 的语义，不借它的机制：平台的 `UpdateSession` 与 fast-track 预算
//! 是为 EDT 阻塞设计的，gpui 单线程没有这个问题（spec §3）。反过来的约束更严——
//! `present()` 必须 O(1)，任何要算的东西都在登记时算完。
//!
//! 本片的产物是后面五片的输入：抄表（11·2）、键位表（11·3）、视图组（11·4）、载体层（11·5）。
//! keyide 是二进制 crate，`pub` 救不了未使用告警，所以那些**只写不读的缝**逐个
//! `#[allow(dead_code)]` 并注明留给谁（既有做法见 `src/plugin/mod.rs:49`）——
//! 按切片约束，不许在模块级别一把 `#![allow(dead_code)]` 蒙过去。`tree()` 与 `carrier.rs`
//! 落了之后，本目录共**两处**放行（2026-12-16 终审实测，基线是 11·4 收官的 9 处：`mod.rs` 6 + `rules.rs` 3）：
//! 为 `Place` 的两个弹层位留一条 `dead_code`，`tree.rs` 顶部一条
//! 覆盖 `Node` 的三格（两个 `icon` 加 `Submenu::id`）。
//! 曾经还有的第三条——模块根对 `rules::{tidy,has_content,group_enabled}` 的再出口配一条
//! `unused_imports`——已删：全仓没有一个读点走模块根（变异探针 P29 单跑 = 编译通过、0 失败），
//! 而本文件 `:27` 本就是 `pub mod rules;`，`rules::` 全路径随时可达，再出口不加能力只加死代码。

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{Action, App, Entity, Global, ReadGlobal, SharedString, Window};
use keyide_platform::commands::{
    self, CommandAvailability, CommandContext, CommandContribution, CommandToggle,
};
use keyide_platform::extensions::{ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;
use keyide_platform::ui::action::{
    ActionGroupContribution, ActionId as PlatformActionId, ActionMember, AnAction, AnActionEvent,
    Presentation as PlatformPresentation,
};
use keyide_platform::ui::data::{
    APPLICATION, PROJECT, READINESS, ReadinessInfo, SELECTED_PATH, SELECTION,
};
use keyide_platform::{Application, Project};
use keyide_ui::actions::{ActionManagerImpl, ActionRegistration};
use keyide_ui::context::UiContext;

pub mod carrier;
pub mod catalog;
pub mod expanded_menu;
pub mod keymap;
pub mod palette;
pub mod rules;
pub mod search;
pub mod state;
pub mod tree;
pub mod views;

/// 动作主键。spec §4 原写 `&'static str`，落地改 `SharedString`（文末「对 spec 的修正」第 1 条）：
/// `Activate<Id去空格>ToolWindow` 是运行时按面板名拼出来的，裸静态串闭不了这个长度。
/// 构造点：11·2 抄表的全部行，与 11·4 运行时拼出来的视图组 id。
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

/// 消费者位由平台命令契约定义（`CommandPlace` 的产品别名）。内核按位裁可见性，载体之间
/// 互不知情——这是"同一内核多个消费者"的支点。
pub use keyide_platform::commands::CommandPlace as Place;

/// 条目怎么产出动作值。11·5 的载体层按 `Kind` 决定菜单项是灰的还是可派发的。
#[derive(Clone)]
pub enum Kind {
    /// `Rc<dyn Fn>` 而非 spec 写的裸 `fn` 指针：裸指针闭不了数据，而 11·4 的视图组条目
    /// 每条都要把 `PanelName` 装进 `FocusToolWindow`。
    ///
    /// 契约：`make()` 必须是**纯构造**——只装箱、零副作用。同一条目在一次 `refresh` 里可能被
    /// 调用多次（`carrier::refresh` 为两条通路各投影一次），类型 `Rc<dyn Fn>` 不禁副作用，
    /// 故把这条写成约定；要往 `make` 里塞分配 id、写日志、改全局，先改 `carrier` 的双次投影。
    Live {
        make: Rc<dyn Fn() -> Box<dyn Action>>,
        enabled: Rc<dyn Fn(&App) -> bool>,
    },
    /// 只有名字。恒灰、不派发——"全列 + 未实现置灰"就是这一档（spec §1）。
    Stub,
}

/// 动态状态提供器：由平台命令贡献的状态契约适配到产品 `App` 上下文。
/// 第二位是当前载体位：同一命令可在菜单/工具栏/右键菜单返回不同状态。
pub type EntryAvailability = Rc<dyn Fn(&App, Place) -> CommandAvailability>;

/// 注册表里的一行。构造点：11·2 抄表逐条 `Entry::stub/live/shortcut_only`，以及插件命令适配。
#[derive(Clone)]
pub struct Entry {
    pub text: SharedString,
    /// 图标名。常驻条这条路用不上（`OwnedMenuItem::Action` 没有 icon 字段，
    /// gpui-0.3.0 `src/platform/app_menu.rs:261-277`），字段留着是给汉堡/工具栏投影用的。
    /// `tree::build_members` 在正式路径读它、抄进 `Node::Item`/`Node::Submenu` 的 `icon`，
    /// 故本行不需要放行；但本模块的三个构造函数一律把它写成 `None`，今天这个读点只会读出
    /// `None`——端到端仍是只写不读。没有读者的是 `Node` 那一侧的 `icon`，那条缝留在
    /// `tree.rs` 顶部（合并了 `Submenu::id`），切片 12 做汉堡/工具栏时一起收。
    pub icon: Option<SharedString>,
    pub places: &'static [Place],
    pub kind: Kind,
    pub availability: Option<EntryAvailability>,
    /// 勾选形态（复选/单选）；无 toggle 的普通命令不显示勾选态。
    pub toggle: CommandToggle,
    /// 依赖工程 Readiness 的动作：对应 kind 未就绪时 `present()` 自动禁用。
    pub readiness: Option<keyide_platform::readiness::ReadinessKind>,
}

impl Entry {
    pub fn stub(text: impl Into<SharedString>, places: &'static [Place]) -> Self {
        Self {
            text: text.into(),
            icon: None,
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

    /// 声明动作依赖的工程就绪类别；对应任务活动期间 `present().enabled` 为 false。
    pub fn with_readiness(mut self, kind: keyide_platform::readiness::ReadinessKind) -> Self {
        self.readiness = Some(kind);
        self
    }

    /// 只吃键位、不进任何菜单的库动作（`kit:` 前缀那条约定见 catalog）。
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

/// 组树的成员。构造点：11·2 抄表写出的每一行。
#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Action(ActionId),
    Group(Group),
    Separator,
}

/// 一组。构造点：11·2 的顶层 12 组与 `FileMenu` 子树，11·4 追加的视图组；
/// `title` 与 `popup` 两格本片只写不读，读点是 11·5 的 `tree()` 投影。
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: ActionId,
    pub title: SharedString,
    /// 是否"点开才填"的弹层子组（spec §4.1 的 `popup` 列）。
    pub popup: bool,
    pub children: Vec<Member>,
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
        }
    }
}

/// 占位条目垫底用的动作值。`MenuItem::Action` 没有"无动作"变体，只能塞一个永不被派发的值。
/// 消费点在 11·5 的 `to_menus`：`Kind::Stub` 与查不到的 id 都垫它。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct Unimplemented;

/// 插件动作的通用派发载体：按 id 到 `ActionRegistry` 的 handler 表里取出回调执行。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct InvokePluginAction(pub SharedString);

/// 一条动作在某个位上该长什么样。构造点：11·5 投影时逐条调 `present()`。
#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    pub text: SharedString,
    pub enabled: bool,
    pub visible: bool,
    pub checked: bool,
    pub toggle: keyide_platform::commands::CommandToggle,
}

/// 产品 UI 适配层给平台命令提供执行上下文；GPUI 类型只在这里出现。
///
/// 命令数据/工程取自命令派发窗口的运行时（`ActionContext::for_window`），保证多窗口下
/// 插件命令读到的是本窗口工程与活动编辑器，而不是其它窗口的兼容全局。
pub struct ActionContext<'a> {
    app: &'a mut App,
    application: Application,
    project: Option<Project>,
    editor: Option<Entity<crate::editor_session::EditorSession>>,
}

impl<'a> ActionContext<'a> {
    pub fn for_window(window: &Window, app: &'a mut App) -> Self {
        Self::resolve(Some(window), app)
    }

    fn resolve(window: Option<&Window>, app: &'a mut App) -> Self {
        let runtime = match window {
            Some(window) => crate::workspace_runtime::runtime_for_window(window, app),
            None => crate::workspace_runtime::current_runtime(app),
        };
        if let Some(runtime) = runtime {
            let (application, project, editor) = {
                let runtime = runtime.read(app);
                (
                    runtime.application(),
                    runtime.project(),
                    runtime.session.editor.clone(),
                )
            };
            return Self {
                app,
                application,
                project: Some(project),
                editor: Some(editor),
            };
        }
        let application = crate::kernel::application(app)
            .cloned()
            .unwrap_or_else(|| Application::new(keyide_platform::paths::config_dir()));
        let project = crate::kernel::project(app).cloned();
        let editor = crate::workspace_session::editor(app);
        Self {
            app,
            application,
            project,
            editor,
        }
    }

    fn editor(&self) -> Option<&Entity<crate::editor_session::EditorSession>> {
        self.editor.as_ref()
    }
}

/// 从产品工作区状态读取平台命令上下文数据（`CommandContext::data`）。
pub(crate) fn context_data(cx: &App, key: &str) -> Option<String> {
    let editor = crate::workspace_session::editor(cx);
    context_data_with(editor.as_ref(), cx, key)
}

fn context_data_with(
    editor: Option<&Entity<crate::editor_session::EditorSession>>,
    cx: &App,
    key: &str,
) -> Option<String> {
    match key {
        commands::DATA_SELECTED_PATH => editor.and_then(|editor| {
            editor
                .read(cx)
                .active_tab()
                .map(|tab| tab.path().to_string_lossy().into_owned())
        }),
        commands::DATA_EDITOR_SELECTION | commands::DATA_SELECTED_TEXT => {
            editor.and_then(|editor| {
                let session = editor.read(cx);
                let tab = session.active_tab()?;
                let selection = tab.editor().read(cx);
                let text = selection.selected_text().to_string();
                (!text.is_empty()).then_some(text)
            })
        }
        _ => None,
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
        context_data_with(self.editor(), self.app, key)
    }

    fn native_app_mut(&mut self) -> Option<&mut dyn Any> {
        Some(&mut *self.app)
    }
}

struct AppAvailabilityContext<'a> {
    application: &'a Application,
    project: Option<&'a Project>,
    app: &'a App,
    place: Place,
}

impl CommandContext for AppAvailabilityContext<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project
    }

    fn place(&self) -> Option<Place> {
        Some(self.place)
    }

    fn data(&self, key: &str) -> Option<String> {
        context_data(self.app, key)
    }
}

fn plugin_availability(contribution: &CommandContribution) -> Option<EntryAvailability> {
    let provider = contribution.availability.clone()?;
    Some(Rc::new(move |cx, place| {
        let Some(application) = crate::kernel::application(cx) else {
            return CommandAvailability::ENABLED;
        };
        let context = AppAvailabilityContext {
            application,
            project: crate::kernel::project(cx),
            app: cx,
            place,
        };
        provider(&context)
    }))
}

/// 产品侧动作扩展点：直接复用平台命令契约扩展点，插件经 [`contribute_plugin_action`] 贡献。
pub const ACTION_EP: ExtensionPoint<CommandContribution> = commands::COMMAND_EP;

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    commands::declare_extensions(application)
}

#[allow(dead_code)] // P1 验收（假插件）与后续插件动作贡献入口。
pub fn contribute_plugin_action(host: &mut PluginHost<'_>, contribution: CommandContribution) {
    commands::contribute(host, contribution);
}

/// 全局动作表。11·2 在 `app::init` 里 `set_global` 填好的那份，11·5 只读。
#[derive(Default)]
pub struct ActionRegistry {
    entries: HashMap<ActionId, Entry>,
    top_level: Vec<Group>,
    plugin_commands: HashMap<ActionId, CommandContribution>,
    /// UIF-1 通用动作管理器：登记与呈现由 keyide-ui 实现，旧表字段保留兼容。
    manager: ActionManagerImpl,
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

    pub(crate) fn register_plugin_command(&mut self, id: ActionId, command: CommandContribution) {
        self.plugin_commands.insert(id, command);
    }

    pub(crate) fn plugin_command(&self, id: &ActionId) -> Option<CommandContribution> {
        self.plugin_commands.get(id).cloned()
    }

    /// 表里登记了多少条动作。与 `groups()` 成对：`groups()` 数顶层组，这个数条目。
    /// 生产读点是本文件 `install` 末尾那句健全性闸门（条目数为 0 就不挂半成品表）；
    /// 测试读点在 `catalog::ids_are_unique_across_the_whole_table`——那里断的是**绝对条数**，
    /// 把"`entries` 与 `members` 将来分叉"这条缝变成会响的断言。
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// 登记条目。同 id 二次登记返回人话，由调用方出声（CONVENTIONS §4 不许静默吞掉）。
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

    /// 挂一棵组。子项引用了未登记的 id 也要出声——抄表错位是这一层最贵的错。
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

fn member_to_contribution(member: &Member) -> ActionMember {
    match member {
        Member::Action(id) => ActionMember::Action(platform_id(id)),
        Member::Group(group) => ActionMember::Group(Box::new(group_contribution(group))),
        Member::Separator => ActionMember::Separator,
    }
}

/// 旧产品动作表条目适配为 UIF-1 `AnAction`：呈现由 `keyide-ui::actions::ActionManagerImpl`
/// 计算，`update` 读取 gpui-kit `App` 宿主上的旧 availability/enabled 闭包。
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

    fn action_update_thread(&self) -> keyide_platform::ui::action::ActionUpdateThread {
        keyide_platform::ui::action::ActionUpdateThread::Ui
    }
}

fn product_ui_context(cx: &App) -> UiContext {
    let mut sink = keyide_platform::ui::data::DataSink::new();
    if let Some(application) = crate::kernel::application(cx) {
        sink.put(APPLICATION, application.clone());
    }
    if let Some(project) = crate::kernel::project(cx) {
        sink.put(PROJECT, project.clone());
        sink.put(
            READINESS,
            ReadinessInfo::from_state(project.readiness().state()),
        );
    }
    if let Some(editor) = crate::workspace_session::editor(cx) {
        let session = editor.read(cx);
        if let Some(tab) = session.active_tab() {
            sink.put(SELECTED_PATH, tab.path().to_path_buf());
            let selection = tab.editor().read(cx).selected_text().to_string();
            if !selection.is_empty() {
                sink.put(SELECTION, selection);
            }
        }
    }
    UiContext::from_snapshot(sink.into_snapshot(), 0)
}

/// 只服务 `ActionRegistry::contribute`：11·2 的 `install` 挂每组时逐棵走它。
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

/// 呈现：纯函数、O(1)。未登记 id 一律不可见且置灰，但文本回得去，方便载体出声定位抄漏的行。
/// 消费点在 11·5 的投影。UIF-1 起委托 `keyide-ui::actions::ActionManagerImpl` 计算。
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
    let context = product_ui_context(cx);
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

/// 建表。装配顺序：条目先注册、组后挂（`contribute` 要校验子项 id 存在）。
///
/// 调用点在 `app::init`：必须在 `plugin::install` 之后，窗口组的成员才拿得到
/// 面板注册表（见 `src/app.rs:78-86` 的既有顺序注释，spec §5.1）。失败逐条
/// `eprintln!` 出声，不许静默吞掉（CONVENTIONS §4）。
pub fn install(cx: &mut App) {
    let (registry, failures, missing_panel_registry) = build_registry(cx);
    if missing_panel_registry {
        log_missing_panel_registry();
    }
    // `entry_count()` 的生产读点：条目全没登记上时，`contribute` 会逐棵被打回（子项 id 查不到），
    // `failures` 非空而表却是空的。这种半成品表挂上去，画面是"12 个灰壳、一行都点不动"，
    // 与"抄表还没抄完"长得一样，看不出是装配炸了。故在挂全局前用绝对条数兜一道：
    // 零条目就是装配失败，不许静默降级成空表。阈值只取"一条都没有"这个下限——
    // 具体条数由 `catalog::ids_are_unique_across_the_whole_table` 断绝对值，不在生产里写死。
    if registry.entry_count() == 0 {
        crate::debug_log::error("动作表装配失败: 注册表里一条动作都没登记上，菜单栏将是空表");
    }
    cx.set_global(registry);
    for failure in failures {
        crate::debug_log::error(format!("动作表登记失败: {failure}"));
    }
}

/// 运行时插件启停/崩溃后重建动作表（INF-P2.2b）：重新从 `COMMAND_EP` 投影插件命令，
/// 通知 `ActionState` 让菜单载体重算并重绘窗口（命令面板/设置按键映射页读取新表）。
pub fn refresh_application_actions(cx: &mut App) {
    let (registry, failures, missing_panel_registry) = build_registry(cx);
    if missing_panel_registry {
        log_missing_panel_registry();
    }
    if registry.entry_count() == 0 {
        crate::debug_log::error("动作表重建失败: 注册表里一条动作都没登记上，菜单栏将是空表");
    }
    cx.set_global(registry);
    state::bump(cx);
    cx.refresh_windows();
    for failure in failures {
        crate::debug_log::error(format!("动作表登记失败: {failure}"));
    }
}

fn log_missing_panel_registry() {
    // 这条降级不许静默（CONVENTIONS §4）：空槽和"注册表里一块面板都没有"在画面上长得一样，
    // 而装配顺序一旦被改，整条窗口菜单会变空却不报错。
    // 不 panic：单独建动作表是内核测试有意支持的路径（catalog 里三条单调 install 的用例）。
    // 也不走 failures：调用方只记"动作表登记失败"前缀，会把装配顺序问题误标成登记失败。
    // 不许用 `#[cfg(not(test))]` 收窄这条出声：`catalog.rs` 的
    // `stubs_are_visible_in_the_bar_and_the_search_but_grey`（`:396-400` 那条断言）依赖的正是
    // "单独 install 时窗口组退化为空槽"这条路径，收窄它等于把那条断言的落点抽掉。
    crate::debug_log::error(
        "动作表装配顺序: 动作表先于面板注册表装配，窗口组已退化为空槽；顺序要求见 src/app.rs:79→:90",
    );
}

fn build_registry(cx: &App) -> (ActionRegistry, Vec<String>, bool) {
    let mut registry = ActionRegistry::default();
    let mut failures = Vec::new();
    for (entry_id, entry) in catalog::entries() {
        if let Some(failure) = registry.register(entry_id, entry) {
            failures.push(failure);
        }
    }
    if let Some(application) = crate::kernel::application(cx) {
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
    // 视图层先登记条目，再把窗口组成员交给 catalog 的第 11 号槽位。
    // 顺序要求：条目先于组——成员引用的 id 必须已存在（ActionRegistry::contribute 校验）。
    // 面板注册表用 try_global 取（gpui-0.3.0 `src/app.rs:2810`，brief 写的 `get_global` 不存在；
    // 本机 gpui 克隆那份已挪到 `:2812`）：
    // 生产装配里 `plugin::install` 一定先跑（src/app.rs:79），
    // 但内核测试允许单独建动作表，此时窗口组退化成空槽，与 11·2 那条"空组照画不消失"吻合。
    let mut missing_panel_registry = false;
    let window_members = if let Some(panels) = cx.try_global::<crate::plugin::Registry>() {
        failures.extend(views::entries(panels, &mut registry));
        let mut members = views::members(panels);
        members.push(Member::Separator);
        members.push(Member::Action(catalog::id("ResetToolWindowLayout")));
        members
    } else {
        missing_panel_registry = true;
        Vec::new()
    };
    for group in catalog::top_level(window_members) {
        if let Some(failure) = registry.contribute(group) {
            failures.push(failure);
        }
    }
    if let Some(application) = crate::kernel::application(cx) {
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

    fn with_registry(cx: &mut TestAppContext, build: impl FnOnce(&mut ActionRegistry)) {
        cx.update(|cx| {
            let mut registry = ActionRegistry::default();
            build(&mut registry);
            cx.set_global(registry);
        });
    }

    #[gpui_kit::test]
    fn product_catalog_dtos_are_registered_and_presented_through_action_manager(
        cx: &mut TestAppContext,
    ) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let application = crate::kernel::application(cx).expect("application");
            let action_entries = application
                .extensions()
                .items(&keyide_platform::ui::action::ACTION_EP);
            assert!(
                action_entries
                    .iter()
                    .any(|entry| entry.value.id.as_str() == "Exit"),
                "产品目录动作应注册到 ACTION_EP"
            );
            let group_entries = application
                .extensions()
                .items(&keyide_platform::ui::action::ACTION_GROUP_EP);
            assert!(
                group_entries
                    .iter()
                    .any(|entry| entry.value.id.as_str() == "FileMenu"),
                "产品目录组应注册到 ACTION_GROUP_EP"
            );
            let registry = ActionRegistry::global(cx);
            assert!(registry.manager.contains(&PlatformActionId::new("Exit")));
            assert!(
                registry
                    .manager
                    .contains_group(&PlatformActionId::new("FileMenu"))
            );
            let menu = present(ActionId::new("Exit"), Place::MainMenu, cx);
            let search = present(ActionId::new("Exit"), Place::ActionSearch, cx);
            assert!(menu.visible && !menu.enabled, "占位动作可见且恒灰");
            assert_eq!(search.text, menu.text);
            assert!(search.visible);
        });
    }

    #[gpui_kit::test]
    fn readiness_gate_disables_run_and_test_actions_until_ready(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.update(|cx| {
            let project = crate::kernel::project(cx).expect("工程").clone();
            let guard = project
                .readiness()
                .begin(keyide_platform::readiness::ReadinessKind::Importing);
            assert!(
                !present(
                    ActionId::new("RunActiveConfigAction"),
                    Place::ActionSearch,
                    cx
                )
                .enabled,
                "工程未就绪时运行动作禁用"
            );
            assert!(
                !present(ActionId::new("RunTestsAction"), Place::ActionSearch, cx).enabled,
                "工程未就绪时测试动作禁用"
            );
            assert!(
                present(ActionId::new("SaveAll"), Place::ActionSearch, cx).enabled,
                "未声明就绪要求的动作不受影响"
            );
            drop(guard);
            assert!(
                present(
                    ActionId::new("RunActiveConfigAction"),
                    Place::ActionSearch,
                    cx
                )
                .enabled
            );
            assert!(present(ActionId::new("RunTestsAction"), Place::ActionSearch, cx).enabled);
        });
    }

    #[gpui_kit::test]
    fn present_hides_an_unregistered_id_but_still_returns_its_text(cx: &mut TestAppContext) {
        with_registry(cx, |_| {});
        cx.read(|cx| {
            let p = present(ActionId::new("Nope"), Place::MainMenu, cx);
            assert!(!p.visible);
            assert!(!p.enabled);
            assert_eq!(p.text, "Nope");
        });
    }

    #[gpui_kit::test]
    fn a_stub_is_grey_but_visible_only_where_its_places_say(cx: &mut TestAppContext) {
        with_registry(cx, |r| {
            r.register(
                ActionId::new("Exit"),
                Entry::stub("退出(X)", &[Place::MainMenu]),
            );
        });
        cx.read(|cx| {
            let bar = present(ActionId::new("Exit"), Place::MainMenu, cx);
            assert!(bar.visible);
            assert!(!bar.enabled, "Stub 永远点不动");
            let search = present(ActionId::new("Exit"), Place::ActionSearch, cx);
            assert!(!search.visible, "places 里没有的位不该出现");
        });
    }

    #[gpui_kit::test]
    fn a_live_entry_is_enabled_and_makes_its_action(cx: &mut TestAppContext) {
        with_registry(cx, |r| {
            r.register(
                ActionId::new("Probe"),
                Entry::live("探测", &[Place::MainMenu], || Box::new(Probe)),
            );
        });
        cx.read(|cx| {
            assert!(present(ActionId::new("Probe"), Place::MainMenu, cx).enabled);
        });
        let made = cx.read(|cx| {
            let entry = ActionRegistry::global(cx)
                .entry(ActionId::new("Probe"))
                .unwrap();
            match &entry.kind {
                Kind::Live { make, .. } => make(),
                Kind::Stub => panic!("上面登记的是 Live"),
            }
        });
        assert!(made.as_any().is::<Probe>());
    }

    #[gpui_kit::test]
    fn register_rejects_a_duplicate_id_out_loud(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            assert!(
                r.register(ActionId::new("X"), Entry::stub("一", &[]))
                    .is_none()
            );
            let failure = r.register(ActionId::new("X"), Entry::stub("二", &[]));
            assert_eq!(failure, Some("动作 id 重复登记: X".to_string()));
            cx.set_global(r);
        });
    }

    #[gpui_kit::test]
    fn contribute_refuses_a_group_that_references_an_unregistered_id(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            let failure = r.contribute(Group::new(
                ActionId::new("FileMenu"),
                "文件(F)",
                true,
                vec![Member::Action(ActionId::new("Ghost"))],
            ));
            assert_eq!(
                failure,
                Some("组 FileMenu 引用了未登记的动作 id: Ghost".to_string())
            );
            assert!(r.groups().is_empty(), "失败的组不该留在表里");
            cx.set_global(r);
        });
    }

    #[gpui_kit::test]
    fn contribute_recurses_into_a_child_group_and_names_the_unknown_id(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            // 未登记的 id 埋在子组里：平铺那例一次进不了 `first_unknown` 的递归分支，专测它。
            let failure = r.contribute(Group::new(
                ActionId::new("FileMenu"),
                "文件(F)",
                true,
                vec![Member::Group(Group::new(
                    ActionId::new("NewDir"),
                    "新建(N)",
                    true,
                    vec![
                        Member::Separator,
                        Member::Action(ActionId::new("GhostDeep")),
                    ],
                ))],
            ));
            let message = failure.expect("子组里的未登记 id 也要检出");
            assert!(
                message.contains("GhostDeep"),
                "原因里要点名那个 id，实际是：{message}"
            );
            assert!(r.groups().is_empty(), "检出的组不该留在表里");
            cx.set_global(r);
        });
    }

    #[gpui_kit::test]
    fn contribute_lands_a_fully_registered_group_on_the_top_level(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            let registered = r.register(
                ActionId::new("Exit"),
                Entry::stub("退出(X)", &[Place::MainMenu]),
            );
            assert!(registered.is_none());
            let group = Group::new(
                ActionId::new("FileMenu"),
                "文件(F)",
                true,
                vec![Member::Separator, Member::Action(ActionId::new("Exit"))],
            );
            assert!(r.contribute(group.clone()).is_none(), "子项全登记就该收下");
            assert_eq!(r.groups().len(), 1, "收下的组要落到顶层");
            assert_eq!(r.groups()[0].id, group.id, "落的正是这一棵");
            cx.set_global(r);
        });
    }

    #[gpui_kit::test]
    fn a_live_entry_asks_its_enabled_closure_instead_of_hardcoded_true(cx: &mut TestAppContext) {
        // `Entry::live` 把 enabled 写死成恒真闭包，光靠正向断言分不出"跑了闭包"与"直接返回 true"，
        // 故这里绕过构造函数直接拼一行 Live 让闭包回假（构造函数签名不动，11·2/11·4 照现签名抄表）。
        with_registry(cx, |r| {
            r.register(
                ActionId::new("Gated"),
                Entry {
                    text: "受控".into(),
                    icon: None,
                    places: &[Place::MainMenu],
                    kind: Kind::Live {
                        make: Rc::new(|| Box::new(Probe)),
                        enabled: Rc::new(|_| false),
                    },
                    availability: None,
                    toggle: CommandToggle::None,
                    readiness: None,
                },
            );
        });
        cx.read(|cx| {
            let p = present(ActionId::new("Gated"), Place::MainMenu, cx);
            assert!(!p.enabled, "enabled 闭包必须真的被调用");
            assert_eq!(p.text, "受控", "同一行的其余字段不受影响");
            assert!(p.visible, "places 命中就该可见");
        });
    }
}
