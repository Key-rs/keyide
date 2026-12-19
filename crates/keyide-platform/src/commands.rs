//! 平台命令/动作贡献契约：不依赖 GPUI、Window 或产品 UI 壳。
//!
//! 插件只描述命令的 id、文本、图标、出现位置、可用/可见状态与平台上下文里的执行回调；
//! 产品 UI 层把 [`CommandContribution`] 适配成自己的动作表、菜单与快捷键载体。

use std::any::Any;
use std::rc::Rc;

use crate::application::{Application, Project};
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 命令可出现的位置；产品层可把它映射到自己的载体（菜单栏、工具栏、右键菜单等）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandPlace {
    MainMenu,
    /// 主工具栏（标题栏右侧工具组 / 工具窗口工具栏）。无贡献时载体不占位，默认外观不变。
    MainToolbar,
    ActionSearch,
    EditorPopup,
    ToolwindowPopup,
}

/// 动作的勾选形态，对应 IntelliJ `Presentation` + `Toggleable` / 单选组语义：
/// 普通命令、复选命令（显示勾）与单选命令（一组中恰选一项，由状态提供器保证互斥）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CommandToggle {
    #[default]
    None,
    Checkbox,
    Radio,
}

/// 命令动态状态：可见、可执行、是否勾选。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandAvailability {
    pub visible: bool,
    pub enabled: bool,
    pub checked: bool,
}

impl CommandAvailability {
    pub const ENABLED: Self = Self {
        visible: true,
        enabled: true,
        checked: false,
    };

    pub const DISABLED: Self = Self {
        visible: true,
        enabled: false,
        checked: false,
    };

    pub const HIDDEN: Self = Self {
        visible: false,
        enabled: false,
        checked: false,
    };

    pub const CHECKED: Self = Self {
        visible: true,
        enabled: true,
        checked: true,
    };
}

impl Default for CommandAvailability {
    fn default() -> Self {
        Self::ENABLED
    }
}

/// 动作上下文数据键（IntelliJ `DataKey` 的最小中性对应）。
pub const DATA_SELECTED_PATH: &str = "editor.selectedPath";
pub const DATA_EDITOR_SELECTION: &str = "editor.selectedText";
pub const DATA_TOOL_WINDOW: &str = "toolwindow.id";
pub const DATA_SELECTED_TEXT: &str = "selection.text";

/// 命令执行/状态求值时的宿主上下文；产品 UI 适配器实现它，平台契约本身不认识 UI 类型。
pub trait CommandContext {
    fn application(&self) -> &Application;

    fn project(&self) -> Option<&Project>;

    /// 当前命令出现在哪个载体位；同一命令在不同位可以返回不同的可见/可用/勾选状态。
    fn place(&self) -> Option<CommandPlace> {
        None
    }

    /// 读取动作上下文键（[`DATA_SELECTED_PATH`] 等）。缺省无数据，插件 provider 必须容忍缺失。
    fn data(&self, _key: &str) -> Option<String> {
        None
    }

    /// 产品适配层可选暴露的原生应用句柄，供内置产品命令做 UI 宿主操作；
    /// 平台核心与第三方插件契约不应依赖这一格。
    fn native_app_mut(&mut self) -> Option<&mut dyn Any> {
        None
    }
}

pub type CommandHandler = Rc<dyn Fn(&mut dyn CommandContext)>;
pub type CommandAvailabilityProvider = Rc<dyn Fn(&dyn CommandContext) -> CommandAvailability>;

/// 插件贡献的一条命令。文本/id 用拥有所有权的字符串，方便后续运行时插件宿主复用。
#[derive(Clone)]
pub struct CommandContribution {
    pub id: String,
    pub text: String,
    pub icon: Option<String>,
    pub places: &'static [CommandPlace],
    pub availability: Option<CommandAvailabilityProvider>,
    pub handler: CommandHandler,
    pub toggle: CommandToggle,
}

impl CommandContribution {
    pub fn new(
        id: impl Into<String>,
        text: impl Into<String>,
        places: &'static [CommandPlace],
        handler: impl Fn(&mut dyn CommandContext) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            icon: None,
            places,
            availability: None,
            handler: Rc::new(handler),
            toggle: CommandToggle::None,
        }
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_availability(
        mut self,
        provider: impl Fn(&dyn CommandContext) -> CommandAvailability + 'static,
    ) -> Self {
        self.availability = Some(Rc::new(provider));
        self
    }

    /// IntelliJ `update()` 的等价入口：按当前上下文（含 [`CommandContext::place`] 与数据键）
    /// 重新求可见、可用、勾选状态。与 [`Self::with_availability`] 同一存储，语义更贴近动作用法。
    pub fn with_update(
        self,
        provider: impl Fn(&dyn CommandContext) -> CommandAvailability + 'static,
    ) -> Self {
        self.with_availability(provider)
    }

    /// 把命令声明为复选动作（`checked` 由 availability/update 返回）。
    pub fn with_checkbox(mut self) -> Self {
        self.toggle = CommandToggle::Checkbox;
        self
    }

    /// 把命令声明为单选动作（同组内由 provider 保证恰选一项）。
    pub fn with_radio(mut self) -> Self {
        self.toggle = CommandToggle::Radio;
        self
    }

    pub fn with_toggle(mut self, toggle: CommandToggle) -> Self {
        self.toggle = toggle;
        self
    }

    /// 求当前状态；未提供 provider 时默认为可见且可用。
    pub fn availability(&self, context: &dyn CommandContext) -> CommandAvailability {
        self.availability
            .as_ref()
            .map_or(CommandAvailability::ENABLED, |provider| provider(context))
    }

    pub fn execute(&self, context: &mut dyn CommandContext) {
        (self.handler)(context);
    }
}

/// 平台命令扩展点（应用级）。
pub const COMMAND_EP: ExtensionPoint<CommandContribution> =
    ExtensionPoint::new("keyide.command", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&COMMAND_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, contribution: CommandContribution) {
    host.register_extension(&COMMAND_EP, 0, contribution);
}

const COMMAND_CONTRIBUTION_ORDER: i32 = 100;

struct CommandSink;

impl ContributionSink for CommandSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::Command
    }

    fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let existing = application.extensions().items(&COMMAND_EP);
        let mut ids = std::collections::BTreeSet::new();
        for command in &batch.commands {
            if command.id.trim().is_empty() {
                return Err("命令 id 不能为空".to_string());
            }
            if command.text.trim().is_empty() {
                return Err(format!("命令 {} 的文本不能为空", command.id));
            }
            if !ids.insert(command.id.as_str()) {
                return Err(format!("命令 id 重复: {}", command.id));
            }
            if existing
                .iter()
                .any(|entry| entry.value.id == command.id && entry.plugin != owner.plugin)
            {
                return Err(format!("命令 id 已存在: {}", command.id));
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        for command in &batch.commands {
            application
                .extensions()
                .register(
                    &COMMAND_EP,
                    owner.plugin,
                    COMMAND_CONTRIBUTION_ORDER,
                    command.clone(),
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        application
            .extensions()
            .remove_plugin_from(&COMMAND_EP, owner.plugin)
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(std::rc::Rc::new(CommandSink));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor, PluginId};
    use std::cell::Cell;
    use std::path::PathBuf;

    struct TestContext {
        application: Application,
        project: Project,
    }

    impl CommandContext for TestContext {
        fn application(&self) -> &Application {
            &self.application
        }

        fn project(&self) -> Option<&Project> {
            Some(&self.project)
        }
    }

    struct CommandPlugin {
        calls: Rc<Cell<u32>>,
    }

    impl Plugin for CommandPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("command-plugin", "Command Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            let calls = Rc::clone(&self.calls);
            let contribution = CommandContribution::new(
                "Example.Hello",
                "Say Hello",
                &[CommandPlace::ActionSearch],
                move |ctx| {
                    assert_eq!(
                        ctx.application()
                            .config_dir()
                            .file_name()
                            .and_then(|name| name.to_str()),
                        Some("cfg")
                    );
                    assert!(ctx.project().is_some());
                    calls.set(calls.get() + 1);
                },
            )
            .with_icon("hello.svg")
            .with_availability(|ctx| CommandAvailability {
                visible: ctx.project().is_some(),
                enabled: true,
                checked: true,
            });
            contribute(host, contribution);
        }
    }

    #[test]
    fn command_contribution_round_trips_through_extension_point_and_context() {
        let base = std::env::temp_dir().join(format!(
            "keyide-platform-command-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let app = Application::new(base.join("cfg"));
        declare_extensions(&app).expect("声明命令扩展点");
        let calls = Rc::new(Cell::new(0));
        let plugin = CommandPlugin {
            calls: Rc::clone(&calls),
        };
        let report = app.load_plugins(&[&plugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let entries = app.extensions().items(&COMMAND_EP);
        assert_eq!(entries.len(), 1);
        let command = &*entries[0].value;
        assert_eq!(entries[0].plugin, PluginId("command-plugin"));
        assert_eq!(command.id, "Example.Hello");
        assert_eq!(command.text, "Say Hello");
        assert_eq!(command.icon.as_deref(), Some("hello.svg"));
        assert_eq!(command.places, &[CommandPlace::ActionSearch]);

        let project = app.open_project("demo");
        let mut context = TestContext {
            application: app.clone(),
            project,
        };
        assert_eq!(
            command.availability(&context),
            CommandAvailability {
                visible: true,
                enabled: true,
                checked: true,
            }
        );
        command.execute(&mut context);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn command_availability_defaults_to_enabled_and_can_hide() {
        let base = PathBuf::from("target/test-tmp/platform-command-defaults");
        let app = Application::new(base);
        let project = app.open_project("demo");
        let context = TestContext {
            application: app,
            project,
        };
        let plain = CommandContribution::new("A", "A", &[], |_| {});
        assert_eq!(plain.availability(&context), CommandAvailability::ENABLED);
        let hidden = CommandContribution::new("B", "B", &[], |_| {})
            .with_availability(|_| CommandAvailability::HIDDEN);
        assert!(!hidden.availability(&context).visible);
    }

    struct DataContext {
        application: Application,
        project: Project,
        place: CommandPlace,
    }

    impl CommandContext for DataContext {
        fn application(&self) -> &Application {
            &self.application
        }

        fn project(&self) -> Option<&Project> {
            Some(&self.project)
        }

        fn place(&self) -> Option<CommandPlace> {
            Some(self.place)
        }

        fn data(&self, key: &str) -> Option<String> {
            (key == DATA_SELECTED_PATH).then(|| "src/main.rs".to_string())
        }
    }

    #[test]
    fn update_provider_sees_place_and_data_and_toggle_gates_checked() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-command-update"));
        let project = app.open_project("demo");
        let checkbox =
            CommandContribution::new("Toggle", "开关", &[CommandPlace::MainToolbar], |_| {})
                .with_update(|ctx| {
                    let selected = ctx.data(DATA_SELECTED_PATH).is_some();
                    CommandAvailability {
                        visible: ctx.place() == Some(CommandPlace::MainToolbar),
                        enabled: selected,
                        checked: selected,
                    }
                })
                .with_checkbox();
        assert_eq!(checkbox.toggle, CommandToggle::Checkbox);
        let toolbar = DataContext {
            application: app.clone(),
            project: project.clone(),
            place: CommandPlace::MainToolbar,
        };
        let state = checkbox.availability(&toolbar);
        assert_eq!(
            state,
            CommandAvailability {
                visible: true,
                enabled: true,
                checked: true,
            }
        );
        let menu = DataContext {
            application: app,
            project,
            place: CommandPlace::MainMenu,
        };
        assert!(!checkbox.availability(&menu).visible);
        let plain = CommandContribution::new("Plain", "普通", &[], |_| {});
        let checked = plain
            .clone()
            .with_availability(|_| CommandAvailability::CHECKED)
            .availability(&toolbar);
        assert!(checked.checked, "availability.checked 保持兼容直通");
        assert_eq!(plain.toggle, CommandToggle::None);
        let radio = plain.with_radio();
        assert_eq!(radio.toggle, CommandToggle::Radio);
        assert!(
            radio
                .with_availability(|_| CommandAvailability::CHECKED)
                .availability(&toolbar)
                .checked
        );
    }
}
