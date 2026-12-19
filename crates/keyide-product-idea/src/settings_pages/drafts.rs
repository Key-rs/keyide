//! 产品设置草稿（F-5 迁入 keyide_product_idea::settings_pages）：运行配置/调试适配器/测试命令。

use std::path::PathBuf;

use keyide_platform::application::Project;
use keyide_platform::debugger::DebugAdapterConfig;
use keyide_platform::execution::{
    DEFAULT_RUN_CONFIGURATION_TYPE, RunConfiguration, RunConfigurationList,
};
use keyide_ui::kit::component::input::InputState;
use keyide_ui::kit::{Context, Entity, Window};
use keyide_ui::settings::ui::drafts::{TextField, format_env, parse_env, split_args};

use super::IdeaSettingsPages;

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
        cx: &mut Context<IdeaSettingsPages>,
        project: Option<&Project>,
    ) -> Self {
        let list = project
            .and_then(|project| keyide_ui::settings::schema::load_run_configurations(project).ok())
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

    pub fn is_dirty(&self, cx: &keyide_ui::kit::App) -> bool {
        self.name.is_dirty(cx)
            || self.program.is_dirty(cx)
            || self.args.is_dirty(cx)
            || self.workdir.is_dirty(cx)
    }

    pub fn build(&self, cx: &keyide_ui::kit::App) -> Result<RunConfiguration, String> {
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
        cx: &keyide_ui::kit::App,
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
        cx: &mut Context<IdeaSettingsPages>,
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
        cx: &mut Context<IdeaSettingsPages>,
        project: Option<&Project>,
    ) -> Self {
        let config = project
            .and_then(|project| keyide_ui::settings::schema::load_debug_adapter(project).ok())
            .unwrap_or_else(super::default_debug_adapter_config);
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

    pub fn is_dirty(&self, cx: &keyide_ui::kit::App) -> bool {
        self.command.is_dirty(cx) || self.args.is_dirty(cx) || self.env.is_dirty(cx)
    }

    pub fn build(&self, cx: &keyide_ui::kit::App) -> Result<DebugAdapterConfig, String> {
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

    pub fn mark_saved(&mut self, cx: &keyide_ui::kit::App) {
        self.command.mark_saved(cx);
        self.args.mark_saved(cx);
        self.env.mark_saved(cx);
    }

    pub fn reload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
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
        cx: &mut Context<IdeaSettingsPages>,
        project: Option<&Project>,
    ) -> Self {
        let existing = project.and_then(|project| {
            keyide_ui::settings::schema::load_test_command(project)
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

    pub fn is_dirty(&self, cx: &keyide_ui::kit::App) -> bool {
        self.name.is_dirty(cx)
            || self.program.is_dirty(cx)
            || self.args.is_dirty(cx)
            || self.workdir.is_dirty(cx)
    }

    pub fn build(&self, cx: &keyide_ui::kit::App) -> Result<RunConfiguration, String> {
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

    pub fn mark_saved(&mut self, cx: &keyide_ui::kit::App, config: &RunConfiguration) {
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
        cx: &mut Context<IdeaSettingsPages>,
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
