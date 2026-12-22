//! 旧契约与声明式 DTO 的动作适配器（UIF-1）：
//! - `LegacyCommandAction` 把平台 `CommandContribution` 适配为 `AnAction`（旧 `COMMAND_EP` 兼容）；
//! - `DeclarativeAction` 把 `ActionContribution` DTO 适配为 `AnAction`（无 Rust 处理器时用于
//!   展示/禁用/占位；静态插件/产品可另注册真实 `AnAction`）。

use std::any::Any;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::commands::{
    CommandAvailability, CommandContext, CommandContribution, CommandPlace, DATA_EDITOR_SELECTION,
    DATA_SELECTED_PATH, DATA_SELECTED_TEXT, DATA_TOOL_WINDOW,
};
use keyide_platform::ui::action::{
    ActionContribution, ActionUpdateThread, AnAction, AnActionEvent, Presentation,
};
use keyide_platform::ui::data::{SELECTED_PATH, SELECTION, TOOL_WINDOW};

struct EventCommandContext<'a> {
    application: &'a Application,
    project: Option<&'a Project>,
    place: Option<CommandPlace>,
    selected_path: Option<String>,
    selection: Option<String>,
    tool_window: Option<String>,
    host: Option<&'a mut dyn Any>,
}

impl CommandContext for EventCommandContext<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&Project> {
        self.project
    }

    fn place(&self) -> Option<CommandPlace> {
        self.place
    }

    fn data(&self, key: &str) -> Option<String> {
        match key {
            DATA_SELECTED_PATH => self.selected_path.clone(),
            DATA_EDITOR_SELECTION | DATA_SELECTED_TEXT => self.selection.clone(),
            DATA_TOOL_WINDOW => self.tool_window.clone(),
            _ => None,
        }
    }

    fn native_app_mut(&mut self) -> Option<&mut dyn Any> {
        self.host.as_deref_mut()
    }
}

fn snapshot_strings(event: &AnActionEvent<'_>) -> (Option<String>, Option<String>, Option<String>) {
    let selected_path = event
        .data(SELECTED_PATH)
        .map(|path| path.to_string_lossy().into_owned());
    let selection = event.value(SELECTION);
    let tool_window = event.value(TOOL_WINDOW);
    (selected_path, selection, tool_window)
}

/// 把平台 `CommandContribution` 适配为 `AnAction`（更新走 UI 线程，兼容旧 availability 闭包）。
pub struct LegacyCommandAction {
    contribution: CommandContribution,
}

impl LegacyCommandAction {
    pub fn new(contribution: CommandContribution) -> Self {
        Self { contribution }
    }

    pub fn contribution(&self) -> &CommandContribution {
        &self.contribution
    }
}

impl AnAction for LegacyCommandAction {
    fn template_presentation(&self) -> Presentation {
        let mut presentation = Presentation::default().with_text(self.contribution.text.clone());
        if let Some(icon) = &self.contribution.icon {
            presentation = presentation.with_icon(icon.clone());
        }
        presentation.toggle = self.contribution.toggle;
        presentation
    }

    fn update(&self, event: &mut AnActionEvent<'_>) {
        let Some(application) = event.application().cloned() else {
            event.presentation_mut().set_enabled(false);
            return;
        };
        let project = event.project().cloned();
        let (selected_path, selection, tool_window) = snapshot_strings(event);
        let place = CommandPlace::from_action_place(event.place());
        let context = EventCommandContext {
            application: &application,
            project: project.as_ref(),
            place,
            selected_path,
            selection,
            tool_window,
            host: None,
        };
        let availability: CommandAvailability = self.contribution.availability(&context);
        let presentation = event.presentation_mut();
        presentation.visible = availability.visible;
        presentation.enabled = availability.enabled;
        presentation.checked = availability.checked;
        presentation.toggle = self.contribution.toggle;
    }

    fn action_performed(&self, event: &mut AnActionEvent<'_>) {
        let Some(application) = event.application().cloned() else {
            return;
        };
        let project = event.project().cloned();
        let (selected_path, selection, tool_window) = snapshot_strings(event);
        let place = CommandPlace::from_action_place(event.place());
        let host = event.native_host_any_mut();
        let mut context = EventCommandContext {
            application: &application,
            project: project.as_ref(),
            place,
            selected_path,
            selection,
            tool_window,
            host,
        };
        self.contribution.execute(&mut context);
    }

    fn action_update_thread(&self) -> ActionUpdateThread {
        ActionUpdateThread::Ui
    }
}

/// 声明式动作 DTO 的默认 `AnAction` 实现（占位/无处理器；stub 恒禁用）。
pub struct DeclarativeAction {
    contribution: ActionContribution,
}

impl DeclarativeAction {
    pub fn new(contribution: ActionContribution) -> Self {
        Self { contribution }
    }

    pub fn contribution(&self) -> &ActionContribution {
        &self.contribution
    }
}

impl AnAction for DeclarativeAction {
    fn template_presentation(&self) -> Presentation {
        let mut presentation = Presentation::default()
            .with_text(self.contribution.text.clone())
            .with_enabled(!self.contribution.stub)
            .with_toggle(self.contribution.toggle);
        if let Some(description) = &self.contribution.description {
            presentation = presentation.with_description(description.clone());
        }
        if let Some(icon) = &self.contribution.icon {
            presentation = presentation.with_icon(icon.clone());
        }
        presentation
    }

    fn action_update_thread(&self) -> ActionUpdateThread {
        self.contribution.update_thread
    }

    fn is_dumb_aware(&self) -> bool {
        self.contribution.dumb_aware
    }
}

/// 把动作注册项所需的处理器包装成 `Rc<dyn AnAction>`。
pub fn legacy_command_action(contribution: CommandContribution) -> Rc<dyn AnAction> {
    Rc::new(LegacyCommandAction::new(contribution))
}
