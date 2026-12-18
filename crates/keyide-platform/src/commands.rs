//! 平台命令/动作贡献契约：不依赖 GPUI、Window 或产品 UI 壳。
//!
//! 插件只描述命令的 id、文本、图标、出现位置、可用/可见状态与平台上下文里的执行回调；
//! 产品 UI 层把 [`CommandContribution`] 适配成自己的动作表、菜单与快捷键载体。

use std::any::Any;
use std::rc::Rc;

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 命令可出现的位置；产品层可把它映射到自己的载体（菜单栏、命令面板、右键菜单等）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandPlace {
    MainMenu,
    ActionSearch,
    EditorPopup,
    ToolwindowPopup,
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

/// 命令执行/状态求值时的宿主上下文；产品 UI 适配器实现它，平台契约本身不认识 UI 类型。
pub trait CommandContext {
    fn application(&self) -> &Application;

    fn project(&self) -> Option<&Project>;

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
}
