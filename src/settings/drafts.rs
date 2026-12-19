//! 设置页草稿（P6.2）：把工程设置里的运行配置 / 调试适配器 / 测试命令加载为可编辑表单草稿。

use std::path::PathBuf;

use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext as _, Context, Entity, SharedString, Window};
use keyide_platform::application::Project;
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::execution::{
    DEFAULT_RUN_CONFIGURATION_TYPE, RunConfiguration, RunConfigurationList,
};

use super::SettingsView;

#[derive(Clone)]
pub(super) struct TextField {
    pub input: Entity<InputState>,
    pub initial: SharedString,
}

impl TextField {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        value: &str,
        placeholder: &'static str,
    ) -> Self {
        let initial: SharedString = value.to_string().into();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial.clone())
                .placeholder(placeholder)
        });
        Self { input, initial }
    }

    pub fn value(&self, cx: &gpui_kit::App) -> SharedString {
        self.input.read(cx).value()
    }

    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.value(cx) != self.initial
    }

    pub fn mark_saved(&mut self, cx: &gpui_kit::App) {
        self.initial = self.value(cx);
    }

    pub fn set_value(&mut self, window: &mut Window, cx: &mut Context<SettingsView>, value: &str) {
        let next: SharedString = value.to_string().into();
        if self.initial == next && self.input.read(cx).value() == next {
            return;
        }
        self.initial = next.clone();
        self.input.update(cx, |input, cx| {
            input.set_value(next, window, cx);
        });
    }
}

pub(super) fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in text.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
                has_token = true;
            }
            Some(_) => {
                current.push(ch);
                has_token = true;
            }
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                has_token = true;
            }
            None if ch.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            None => {
                current.push(ch);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(current);
    }
    out
}

pub(super) fn format_env(env: &[(String, String)]) -> String {
    env.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            return Err(format!("环境变量格式应为 KEY=VALUE：{part}"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("环境变量名不能为空：{part}"));
        }
        out.push((key.to_string(), value.to_string()));
    }
    Ok(out)
}

pub(super) struct RunDraft {
    pub id: String,
    pub type_id: String,
    pub name: TextField,
    pub program: TextField,
    pub args: TextField,
    pub workdir: TextField,
    pub env: Vec<(String, String)>,
    pub list: RunConfigurationList,
    pub existed: bool,
}

impl RunDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        project: Option<&Project>,
    ) -> Self {
        let list = project
            .and_then(|project| crate::settings_schema::load_run_configurations(project).ok())
            .unwrap_or_default();
        let active = list.active_configuration().cloned();
        let id = active
            .as_ref()
            .map(|config| config.id.clone())
            .unwrap_or_else(|| "run".to_string());
        let name = active.as_ref().map(|c| c.name.as_str()).unwrap_or("");
        let program = active.as_ref().map(|c| c.program.as_str()).unwrap_or("");
        let args = active
            .as_ref()
            .map(|c| c.args.join(" "))
            .unwrap_or_default();
        let workdir = active
            .as_ref()
            .and_then(|c| c.working_directory.as_ref())
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let env = active.as_ref().map(|c| c.env.clone()).unwrap_or_default();
        let type_id = active
            .as_ref()
            .map(|c| c.configuration_type().to_string())
            .unwrap_or_else(|| DEFAULT_RUN_CONFIGURATION_TYPE.to_string());
        Self {
            id,
            type_id,
            name: TextField::new(window, cx, name, "配置名称"),
            program: TextField::new(window, cx, program, "例如 python / demo.exe"),
            args: TextField::new(window, cx, &args, "以空格分隔，例如 main.py"),
            workdir: TextField::new(window, cx, &workdir, "留空则使用工程根目录"),
            env,
            existed: active.is_some(),
            list,
        }
    }

    pub fn inputs(&self) -> [Entity<InputState>; 4] {
        [
            self.name.input.clone(),
            self.program.input.clone(),
            self.args.input.clone(),
            self.workdir.input.clone(),
        ]
    }

    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.name.is_dirty(cx)
            || self.program.is_dirty(cx)
            || self.args.is_dirty(cx)
            || self.workdir.is_dirty(cx)
    }

    pub fn build(&self, cx: &gpui_kit::App) -> Result<RunConfiguration, String> {
        let name = self.name.value(cx).trim().to_string();
        if name.is_empty() {
            return Err("运行配置名称不能为空".to_string());
        }
        let program = self.program.value(cx).trim().to_string();
        if program.is_empty() {
            return Err("运行程序不能为空".to_string());
        }
        let workdir = self.workdir.value(cx).trim().to_string();
        Ok(RunConfiguration {
            id: self.id.clone(),
            name,
            type_id: self.type_id.clone(),
            program,
            args: split_args(&self.args.value(cx)),
            working_directory: (!workdir.is_empty()).then(|| PathBuf::from(workdir)),
            env: self.env.clone(),
        })
    }

    pub fn updated_list(&self, config: RunConfiguration) -> RunConfigurationList {
        let mut list = self.list.clone();
        if let Some(existing) = list
            .configurations
            .iter_mut()
            .find(|existing| existing.id == config.id)
        {
            *existing = config.clone();
        } else {
            list.configurations.push(config.clone());
        }
        if list.active.is_none() {
            list.set_active(config.id.clone());
        }
        list
    }

    pub fn mark_saved(
        &mut self,
        cx: &gpui_kit::App,
        config: &RunConfiguration,
        list: RunConfigurationList,
    ) {
        self.name.mark_saved(cx);
        self.program.mark_saved(cx);
        self.args.mark_saved(cx);
        self.workdir.mark_saved(cx);
        self.env = config.env.clone();
        self.list = list;
        self.existed = true;
    }

    pub fn reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        list: RunConfigurationList,
    ) {
        let active = list.active_configuration().cloned();
        if let Some(config) = &active {
            self.id = config.id.clone();
            self.type_id = config.configuration_type().to_string();
            self.name.set_value(window, cx, &config.name);
            self.program.set_value(window, cx, &config.program);
            self.args.set_value(window, cx, &config.args.join(" "));
            let workdir = config
                .working_directory
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.workdir.set_value(window, cx, &workdir);
            self.env = config.env.clone();
            self.existed = true;
        } else {
            self.id = "run".to_string();
            self.type_id = DEFAULT_RUN_CONFIGURATION_TYPE.to_string();
            self.name.set_value(window, cx, "");
            self.program.set_value(window, cx, "");
            self.args.set_value(window, cx, "");
            self.workdir.set_value(window, cx, "");
            self.env.clear();
            self.existed = false;
        }
        self.list = list;
    }
}

pub(super) struct DebugDraft {
    pub command: TextField,
    pub args: TextField,
    pub env: TextField,
}

impl DebugDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        project: Option<&Project>,
    ) -> Self {
        let config = project
            .and_then(|project| crate::settings_schema::load_debug_adapter(project).ok())
            .unwrap_or_else(crate::debug::default_debug_adapter_config);
        Self {
            command: TextField::new(window, cx, &config.command, "默认 gdb"),
            args: TextField::new(window, cx, &config.args.join(" "), "例如 --interpreter=dap"),
            env: TextField::new(
                window,
                cx,
                &format_env(&config.env),
                "KEY=VALUE; KEY2=VALUE2",
            ),
        }
    }

    pub fn inputs(&self) -> [Entity<InputState>; 3] {
        [
            self.command.input.clone(),
            self.args.input.clone(),
            self.env.input.clone(),
        ]
    }

    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.command.is_dirty(cx) || self.args.is_dirty(cx) || self.env.is_dirty(cx)
    }

    pub fn build(&self, cx: &gpui_kit::App) -> Result<DebugAdapterConfig, String> {
        let command = self.command.value(cx).trim().to_string();
        if command.is_empty() {
            return Err("调试适配器命令不能为空".to_string());
        }
        Ok(DebugAdapterConfig {
            command,
            args: split_args(&self.args.value(cx)),
            env: parse_env(&self.env.value(cx))?,
        })
    }

    pub fn mark_saved(&mut self, cx: &gpui_kit::App) {
        self.command.mark_saved(cx);
        self.args.mark_saved(cx);
        self.env.mark_saved(cx);
    }

    pub fn reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        config: &DebugAdapterConfig,
    ) {
        self.command.set_value(window, cx, &config.command);
        self.args.set_value(window, cx, &config.args.join(" "));
        self.env.set_value(window, cx, &format_env(&config.env));
    }
}

pub(super) struct TestDraft {
    pub id: String,
    pub type_id: String,
    pub name: TextField,
    pub program: TextField,
    pub args: TextField,
    pub workdir: TextField,
    pub env: Vec<(String, String)>,
    pub existed: bool,
}

impl TestDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        project: Option<&Project>,
    ) -> Self {
        let existing = project.and_then(|project| {
            crate::settings_schema::load_test_command(project)
                .ok()
                .flatten()
        });
        let id = existing
            .as_ref()
            .map(|config| config.id.clone())
            .unwrap_or_else(|| "tests".to_string());
        let name = existing
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("测试命令");
        let program = existing.as_ref().map(|c| c.program.as_str()).unwrap_or("");
        let args = existing
            .as_ref()
            .map(|c| c.args.join(" "))
            .unwrap_or_default();
        let workdir = existing
            .as_ref()
            .and_then(|c| c.working_directory.as_ref())
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let env = existing.as_ref().map(|c| c.env.clone()).unwrap_or_default();
        let type_id = existing
            .as_ref()
            .map(|c| c.configuration_type().to_string())
            .unwrap_or_else(|| DEFAULT_RUN_CONFIGURATION_TYPE.to_string());
        Self {
            id,
            type_id,
            name: TextField::new(window, cx, name, "测试命令名称"),
            program: TextField::new(window, cx, program, "例如 python / cargo"),
            args: TextField::new(window, cx, &args, "例如 -m unittest -v"),
            workdir: TextField::new(window, cx, &workdir, "留空则使用工程根目录"),
            env,
            existed: existing.is_some(),
        }
    }

    pub fn inputs(&self) -> [Entity<InputState>; 4] {
        [
            self.name.input.clone(),
            self.program.input.clone(),
            self.args.input.clone(),
            self.workdir.input.clone(),
        ]
    }

    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.name.is_dirty(cx)
            || self.program.is_dirty(cx)
            || self.args.is_dirty(cx)
            || self.workdir.is_dirty(cx)
    }

    pub fn build(&self, cx: &gpui_kit::App) -> Result<RunConfiguration, String> {
        let name = self.name.value(cx).trim().to_string();
        if name.is_empty() {
            return Err("测试命令名称不能为空".to_string());
        }
        let program = self.program.value(cx).trim().to_string();
        if program.is_empty() {
            return Err("测试命令程序不能为空".to_string());
        }
        let workdir = self.workdir.value(cx).trim().to_string();
        Ok(RunConfiguration {
            id: self.id.clone(),
            name,
            type_id: self.type_id.clone(),
            program,
            args: split_args(&self.args.value(cx)),
            working_directory: (!workdir.is_empty()).then(|| PathBuf::from(workdir)),
            env: self.env.clone(),
        })
    }

    pub fn mark_saved(&mut self, cx: &gpui_kit::App, config: &RunConfiguration) {
        self.name.mark_saved(cx);
        self.program.mark_saved(cx);
        self.args.mark_saved(cx);
        self.workdir.mark_saved(cx);
        self.env = config.env.clone();
        self.existed = true;
    }

    pub fn reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
        config: Option<&RunConfiguration>,
    ) {
        if let Some(config) = config {
            self.id = config.id.clone();
            self.type_id = config.configuration_type().to_string();
            self.name.set_value(window, cx, &config.name);
            self.program.set_value(window, cx, &config.program);
            self.args.set_value(window, cx, &config.args.join(" "));
            let workdir = config
                .working_directory
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.workdir.set_value(window, cx, &workdir);
            self.env = config.env.clone();
            self.existed = true;
        } else {
            self.id = "tests".to_string();
            self.type_id = DEFAULT_RUN_CONFIGURATION_TYPE.to_string();
            self.name.set_value(window, cx, "测试命令");
            self.program.set_value(window, cx, "");
            self.args.set_value(window, cx, "");
            self.workdir.set_value(window, cx, "");
            self.env.clear();
            self.existed = false;
        }
    }
}
