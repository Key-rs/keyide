//! Run configuration editor window (`Edit Configurations…`).
//!
//! Persists through `RunManager`; project Rust toolchain selection is stored in
//! `ImportOptions.env` (`RUSTUP_TOOLCHAIN`) so import, build, tests and Cargo run
//! configurations resolve the same toolchain.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use gpui_kit::TaskExt as _;
use keyide_platform::application::Project;
use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
use keyide_platform::external_system;

use crate::api::design::Settings;
use crate::api::kit::component::TitleBar;
use crate::api::kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, ClickEvent, Context, Entity,
    FocusHandle, Focusable, Global, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowKind,
    WindowOptions, div, point, px, size,
};

const WINDOW_WIDTH: f32 = 920.;
const WINDOW_HEIGHT: f32 = 640.;
const SIDEBAR_WIDTH: f32 = 232.;

struct RunConfigurationsWindowSlot(
    RefCell<Option<(AnyWindowHandle, WeakEntity<RunConfigurationsView>)>>,
);

impl Global for RunConfigurationsWindowSlot {}

#[derive(Clone)]
struct TargetChoice {
    package: String,
    bin: String,
    manifest: String,
    target_id: String,
    label: String,
    template: RunConfiguration,
}

pub struct RunConfigurationsView {
    project: Project,
    root: PathBuf,
    import: Option<Entity<crate::runtime::project_import::ProjectImportState>>,
    list: RunConfigurationList,
    selected: Option<usize>,
    draft: Option<RunConfiguration>,
    targets: Vec<TargetChoice>,
    toolchains: Vec<String>,
    name_input: Entity<InputState>,
    program_input: Entity<InputState>,
    args_input: Entity<TextareaState>,
    env_input: Entity<TextareaState>,
    cwd_input: Entity<InputState>,
    toolchain_input: Entity<InputState>,
    message: Option<String>,
    message_is_error: bool,
    focus_handle: FocusHandle,
    loading: bool,
    _subscriptions: Vec<Subscription>,
}

/// Open (or focus) the singleton run-configuration editor for the active window's project.
pub fn open(window: &mut Window, cx: &mut App) -> bool {
    let runtime = crate::runtime::workspace::runtime_for_window(window, cx);
    let Some(project) = runtime
        .as_ref()
        .map(|runtime| runtime.read(cx).project())
        .or_else(|| crate::runtime::workspace::active_project(cx))
    else {
        return false;
    };
    let Some(root) = project.root().map(Path::to_path_buf) else {
        return false;
    };
    let import = runtime.map(|runtime| runtime.read(cx).session.import());
    let existing = cx
        .try_global::<RunConfigurationsWindowSlot>()
        .and_then(|slot| slot.0.borrow().clone());
    if let Some((handle, weak)) = existing
        && cx.windows().contains(&handle)
    {
        let same_project = weak
            .update(cx, |view, _| view.project.id() == project.id())
            .unwrap_or(false);
        if same_project {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            return true;
        }
    }
    let title = "运行配置".to_string();
    let options = window_options(window.bounds(), title);
    crate::api::kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| RunConfigurationsView::new(project, root, import, window, cx));
        cx.set_global(RunConfigurationsWindowSlot(RefCell::new(Some((
            window.window_handle(),
            view.downgrade(),
        )))));
        view
    })
    .detach_and_log_err(cx);
    true
}

fn window_options(parent: Bounds<Pixels>, title: String) -> WindowOptions {
    let origin = point(
        parent.origin.x + px((f32::from(parent.size.width) - WINDOW_WIDTH) / 2.0),
        parent.origin.y + px((f32::from(parent.size.height) - WINDOW_HEIGHT) / 2.0),
    );
    let mut options = TitleBar::window_options();
    options.window_bounds = Some(WindowBounds::Windowed(Bounds {
        origin,
        size: size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
    }));
    options.titlebar = Some(TitlebarOptions {
        title: Some(title.into()),
        appears_transparent: true,
        traffic_light_position: Some(point(px(9.), px(9.))),
    });
    options.kind = WindowKind::Dialog;
    options.window_min_size = Some(size(px(760.), px(520.)));
    options
}

impl RunConfigurationsView {
    fn new(
        project: Project,
        root: PathBuf,
        import: Option<Entity<crate::runtime::project_import::ProjectImportState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let manager = project.run_manager();
        let list = manager
            .reload()
            .unwrap_or_else(|_| manager.configurations());
        let toolchain = load_toolchain(&project);
        let targets = discover_targets(&project, &root, &list);
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("配置名称"));
        let program_input = cx.new(|cx| InputState::new(window, cx).placeholder("可执行程序"));
        let args_input = cx.new(|cx| TextareaState::new(window, cx).rows(3));
        let env_input = cx.new(|cx| TextareaState::new(window, cx).rows(3));
        let cwd_input = cx.new(|cx| InputState::new(window, cx).placeholder("$PROJECT_DIR$"));
        let toolchain_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(toolchain.clone())
                .placeholder("自动（rust-toolchain / 默认工具链）")
        });
        let focus_handle = cx.focus_handle();
        let subscriptions: Vec<Subscription> = vec![
            watch_input(&name_input, window, cx),
            watch_input(&program_input, window, cx),
            watch_input(&cwd_input, window, cx),
            watch_input(&toolchain_input, window, cx),
            watch_textarea(&args_input, window, cx),
            watch_textarea(&env_input, window, cx),
        ];
        let mut view = Self {
            project,
            root,
            import,
            list,
            selected: None,
            draft: None,
            targets,
            toolchains: available_rust_toolchains(),
            name_input,
            program_input,
            args_input,
            env_input,
            cwd_input,
            toolchain_input,
            message: None,
            message_is_error: false,
            focus_handle: focus_handle.clone(),
            loading: false,
            _subscriptions: subscriptions,
        };
        if !view.list.configurations.is_empty() {
            view.select_index(0, window, cx);
        }
        window.focus(&focus_handle, cx);
        view
    }

    fn select_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            return;
        }
        let Some(configuration) = self.list.configurations.get(index).cloned() else {
            self.selected = None;
            self.draft = None;
            return;
        };
        self.selected = Some(index);
        self.draft = Some(configuration.clone());
        self.loading = true;
        self.name_input.update(cx, |input, cx| {
            input.set_value(configuration.name.clone(), window, cx)
        });
        self.program_input.update(cx, |input, cx| {
            input.set_value(configuration.program.clone(), window, cx)
        });
        self.args_input.update(cx, |input, cx| {
            input.set_value(configuration.args.join("\n"), window, cx)
        });
        self.env_input.update(cx, |input, cx| {
            input.set_value(format_env(&configuration.env), window, cx)
        });
        self.cwd_input.update(cx, |input, cx| {
            let cwd = configuration
                .working_directory
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            input.set_value(cwd, window, cx)
        });
        self.loading = false;
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    fn store_current(&mut self, cx: &mut Context<Self>) -> bool {
        if self.loading {
            return true;
        }
        let Some(draft) = self.draft.as_mut() else {
            return true;
        };
        let env_text = self.env_input.read(cx).value().to_string();
        let env = match parse_env(&env_text) {
            Ok(env) => env,
            Err(error) => {
                self.message = Some(error);
                self.message_is_error = true;
                return false;
            }
        };
        draft.name = self.name_input.read(cx).value().to_string();
        if draft.configuration_type() == "program" {
            draft.program = self.program_input.read(cx).value().to_string();
        }
        draft.args = parse_args(&self.args_input.read(cx).value());
        draft.env = env;
        let cwd = self.cwd_input.read(cx).value().to_string();
        draft.working_directory = if cwd.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(cwd))
        };
        if let Some(index) = self.selected
            && let Some(target) = self.list.configurations.get_mut(index)
        {
            *target = draft.clone();
        }
        true
    }

    fn sync_inputs(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        draft.name = self.name_input.read(cx).value().to_string();
        if draft.configuration_type() == "program" {
            draft.program = self.program_input.read(cx).value().to_string();
        }
        draft.args = parse_args(&self.args_input.read(cx).value());
        match parse_env(&self.env_input.read(cx).value()) {
            Ok(env) => {
                draft.env = env;
                if self.message_is_error {
                    self.message = None;
                    self.message_is_error = false;
                }
            }
            Err(error) => {
                self.message = Some(error);
                self.message_is_error = true;
            }
        }
        let cwd = self.cwd_input.read(cx).value().to_string();
        draft.working_directory = if cwd.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(cwd))
        };
        if let Some(index) = self.selected
            && let Some(target) = self.list.configurations.get_mut(index)
        {
            *target = draft.clone();
        }
    }

    fn new_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            cx.notify();
            return;
        }
        let id = unique_id(&self.list, "run");
        let configuration =
            RunConfiguration::new(id, "运行程序", "").with_working_directory(self.root.clone());
        self.list.configurations.push(configuration);
        let index = self.list.configurations.len() - 1;
        if self.list.active.is_none() {
            self.list.active = Some(self.list.configurations[index].id.clone());
        }
        self.select_index(index, window, cx);
    }

    fn new_cargo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            cx.notify();
            return;
        }
        let selected_target = self.project.model().selected_target();
        let chosen = self
            .targets
            .iter()
            .find(|target| selected_target.as_deref() == Some(target.target_id.as_str()))
            .or_else(|| self.targets.first());
        let mut configuration = chosen
            .map(|target| target.template.clone())
            .unwrap_or_else(|| {
                RunConfiguration::new("", "Cargo 配置", "")
                    .with_type_id(crate::api::runtime::run::CARGO_CONFIGURATION_TYPE)
            });
        configuration.id = unique_id(&self.list, "cargo:run");
        configuration.options.remove("keyide.auto");
        configuration =
            configuration.with_type_id(crate::api::runtime::run::CARGO_CONFIGURATION_TYPE);
        self.list.configurations.push(configuration);
        let index = self.list.configurations.len() - 1;
        if self.list.active.is_none() {
            self.list.active = Some(self.list.configurations[index].id.clone());
        }
        self.select_index(index, window, cx);
    }

    fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected else {
            return;
        };
        if index >= self.list.configurations.len() {
            return;
        }
        let removed = self.list.configurations.remove(index);
        if self.list.active.as_deref() == Some(removed.id.as_str()) {
            self.list.active = self
                .list
                .configurations
                .first()
                .map(|config| config.id.clone());
        }
        self.selected = None;
        self.draft = None;
        if self.list.configurations.is_empty() {
            self.name_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.program_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.args_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.env_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.cwd_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.message = Some("已删除配置，保存后生效".into());
            self.message_is_error = false;
        } else {
            self.select_index(index.min(self.list.configurations.len() - 1), window, cx);
        }
        cx.notify();
    }

    fn set_active(&mut self, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            cx.notify();
            return;
        }
        let Some(draft) = &self.draft else {
            return;
        };
        self.list.active = Some(draft.id.clone());
        self.message = Some("已设为当前运行配置，保存后生效".into());
        self.message_is_error = false;
        cx.notify();
    }

    fn choose_target(&mut self, target: &TargetChoice, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            cx.notify();
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        draft.type_id = crate::api::runtime::run::CARGO_CONFIGURATION_TYPE.into();
        draft.options.insert(
            crate::api::runtime::run::CARGO_OPTION_PACKAGE.into(),
            target.package.clone(),
        );
        draft.options.insert(
            crate::api::runtime::run::CARGO_OPTION_BIN.into(),
            target.bin.clone(),
        );
        draft.options.insert(
            crate::api::runtime::run::CARGO_OPTION_MANIFEST.into(),
            target.manifest.clone(),
        );
        draft
            .options
            .insert("keyide.target".into(), target.target_id.clone());
        draft.options.remove("keyide.auto");
        if draft.name.trim().is_empty() {
            draft.name = target.label.clone();
        }
        if let Some(index) = self.selected
            && let Some(configuration) = self.list.configurations.get_mut(index)
        {
            *configuration = draft.clone();
        }
        cx.notify();
    }

    fn set_toolchain(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.toolchain_input.update(cx, |input, cx| {
            input.set_value(name.to_string(), window, cx)
        });
        self.message = None;
        cx.notify();
    }

    fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.store_current(cx) {
            cx.notify();
            return;
        }
        let toolchain = self.toolchain_input.read(cx).value().trim().to_string();
        for configuration in &mut self.list.configurations {
            if configuration.configuration_type()
                == crate::api::runtime::run::CARGO_CONFIGURATION_TYPE
            {
                if toolchain.is_empty() {
                    configuration
                        .options
                        .remove(crate::api::runtime::run::CARGO_OPTION_TOOLCHAIN);
                } else {
                    configuration.options.insert(
                        crate::api::runtime::run::CARGO_OPTION_TOOLCHAIN.into(),
                        toolchain.clone(),
                    );
                }
            }
        }
        if let Some(index) = self.selected
            && let Some(configuration) = self.list.configurations.get_mut(index)
        {
            configuration.options.remove("keyide.auto");
        }
        let project = self.project.clone();
        match save_toolchain(&project, &toolchain, self.import.as_ref(), cx) {
            Ok(()) => {}
            Err(error) => {
                self.message = Some(error);
                self.message_is_error = true;
                cx.notify();
                return;
            }
        }
        match project.run_manager().save(self.list.clone()) {
            Ok(()) => {
                self.list = project.run_manager().configurations();
                self.selected = self.draft.as_ref().and_then(|draft| {
                    self.list
                        .configurations
                        .iter()
                        .position(|c| c.id == draft.id)
                });
                if let Some(index) = self.selected {
                    self.draft = self.list.configurations.get(index).cloned();
                    self.loading = true;
                    if let Some(draft) = &self.draft {
                        self.name_input.update(cx, |input, cx| {
                            input.set_value(draft.name.clone(), _window, cx)
                        });
                    }
                    self.loading = false;
                }
                self.message = Some("已保存运行配置和 Rust 工具链".into());
                self.message_is_error = false;
            }
            Err(error) => {
                self.message = Some(error.to_string());
                self.message_is_error = true;
            }
        }
        cx.notify();
    }
}

fn watch_input(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<RunConfigurationsView>,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        |view: &mut RunConfigurationsView, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) && !view.loading {
                view.sync_inputs(cx);
                cx.notify();
            }
        },
    )
}

fn watch_textarea(
    input: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut Context<RunConfigurationsView>,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        |view: &mut RunConfigurationsView, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) && !view.loading {
                view.sync_inputs(cx);
                cx.notify();
            }
        },
    )
}

fn parse_args(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn format_env(env: &[(String, String)]) -> String {
    env.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut env = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("环境变量第 {} 行格式应为 KEY=VALUE", index + 1));
        };
        if key.is_empty() || key.chars().any(|ch| ch.is_whitespace() || ch == '\0') {
            return Err(format!("环境变量第 {} 行名称无效", index + 1));
        }
        if env.iter().any(|(existing, _)| existing == key) {
            return Err(format!("环境变量 `{key}` 重复"));
        }
        env.push((key.to_string(), value.to_string()));
    }
    Ok(env)
}

fn unique_id(list: &RunConfigurationList, base: &str) -> String {
    if list.find(base).is_none() {
        return base.to_string();
    }
    let mut suffix = 2;
    loop {
        let candidate = format!("{base}-{suffix}");
        if list.find(&candidate).is_none() {
            return candidate;
        }
        suffix += 1;
    }
}

fn load_toolchain(project: &Project) -> String {
    crate::settings::schema::load_import_options(project)
        .ok()
        .and_then(|options| {
            options
                .env
                .iter()
                .rev()
                .find(|(key, _)| key == "RUSTUP_TOOLCHAIN")
                .map(|(_, value)| value.clone())
        })
        .unwrap_or_default()
}

fn save_toolchain(
    project: &Project,
    toolchain: &str,
    import: Option<&Entity<crate::runtime::project_import::ProjectImportState>>,
    cx: &mut App,
) -> Result<(), String> {
    let mut options =
        crate::settings::schema::load_import_options(project).map_err(|error| error.to_string())?;
    let previous = options.env.clone();
    options.env.retain(|(key, _)| key != "RUSTUP_TOOLCHAIN");
    if !toolchain.trim().is_empty() {
        options
            .env
            .push(("RUSTUP_TOOLCHAIN".into(), toolchain.trim().to_string()));
    }
    if options.env == previous {
        return Ok(());
    }
    crate::settings::schema::save_import_options(project, &options)
        .map_err(|error| error.to_string())?;
    if let Some(import) = import {
        import.update(cx, |import, cx| import.reimport(project, cx));
    }
    Ok(())
}

fn discover_targets(
    project: &Project,
    root: &Path,
    list: &RunConfigurationList,
) -> Vec<TargetChoice> {
    let mut choices = Vec::new();
    if let Some(system) = external_system::detect(project.application(), root) {
        for config in system.suggested_run_configurations(root) {
            let (Some(package), Some(bin), Some(manifest)) = (
                config.option(crate::api::runtime::run::CARGO_OPTION_PACKAGE),
                config.option(crate::api::runtime::run::CARGO_OPTION_BIN),
                config.option(crate::api::runtime::run::CARGO_OPTION_MANIFEST),
            ) else {
                continue;
            };
            let target_id = config.option("keyide.target").unwrap_or("").to_string();
            choices.push(TargetChoice {
                package: package.to_string(),
                bin: bin.to_string(),
                manifest: manifest.to_string(),
                target_id,
                label: format!("{package} / {bin}"),
                template: config,
            });
        }
    }
    for config in &list.configurations {
        if config.configuration_type() != crate::api::runtime::run::CARGO_CONFIGURATION_TYPE {
            continue;
        }
        let (Some(package), Some(bin), Some(manifest)) = (
            config.option(crate::api::runtime::run::CARGO_OPTION_PACKAGE),
            config.option(crate::api::runtime::run::CARGO_OPTION_BIN),
            config.option(crate::api::runtime::run::CARGO_OPTION_MANIFEST),
        ) else {
            continue;
        };
        if choices
            .iter()
            .any(|choice| choice.package == package && choice.bin == bin)
        {
            continue;
        }
        choices.push(TargetChoice {
            package: package.to_string(),
            bin: bin.to_string(),
            manifest: manifest.to_string(),
            target_id: config.option("keyide.target").unwrap_or("").to_string(),
            label: format!("{package} / {bin}"),
            template: config.clone(),
        });
    }
    choices
}

fn available_rust_toolchains() -> Vec<String> {
    let rustup = std::env::var("RUSTUP").unwrap_or_else(|_| "rustup".into());
    let Ok(output) = std::process::Command::new(rustup)
        .args(["toolchain", "list"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

impl RunConfigurationsView {
    #[doc(hidden)]
    pub fn name_input(&self) -> Entity<InputState> {
        self.name_input.clone()
    }

    #[doc(hidden)]
    pub fn program_input(&self) -> Entity<InputState> {
        self.program_input.clone()
    }

    #[doc(hidden)]
    pub fn args_input(&self) -> Entity<TextareaState> {
        self.args_input.clone()
    }

    #[doc(hidden)]
    pub fn env_input(&self) -> Entity<TextareaState> {
        self.env_input.clone()
    }

    #[doc(hidden)]
    pub fn cwd_input(&self) -> Entity<InputState> {
        self.cwd_input.clone()
    }

    #[doc(hidden)]
    pub fn toolchain_input(&self) -> Entity<InputState> {
        self.toolchain_input.clone()
    }

    #[doc(hidden)]
    pub fn target_labels(&self) -> Vec<String> {
        self.targets
            .iter()
            .map(|target| target.label.clone())
            .collect()
    }
}

/// Currently open editor view (used by integration tests).
pub fn active_view(cx: &App) -> Option<Entity<RunConfigurationsView>> {
    cx.try_global::<RunConfigurationsWindowSlot>()
        .and_then(|slot| slot.0.borrow().clone())
        .and_then(|(handle, weak)| cx.windows().contains(&handle).then_some(weak))
        .and_then(|weak| weak.upgrade())
}

/// Currently open editor window handle (used by integration tests).
pub fn active_window(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<RunConfigurationsWindowSlot>()
        .and_then(|slot| slot.0.borrow().clone())
        .map(|(handle, _)| handle)
        .filter(|handle| cx.windows().contains(handle))
}

impl Focusable for RunConfigurationsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl RunConfigurationsView {
    fn render_input(
        &self,
        id: &'static str,
        label: &'static str,
        input: &Entity<InputState>,
        s: &Settings,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child(label),
            )
            .child(
                div().id(id).test_support().h(px(28.)).w_full().child(
                    Input::new(input)
                        .aria_label(label)
                        .cleanable(false)
                        .focus_bordered(false)
                        .w_full()
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .text_size(px(13.))
                        .rounded(px(4.)),
                ),
            )
            .into_any_element()
    }

    fn render_textarea(
        &self,
        id: &'static str,
        label: &'static str,
        input: &Entity<TextareaState>,
        s: &Settings,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child(label),
            )
            .child(
                div().id(id).test_support().h(px(82.)).w_full().child(
                    Textarea::new(input)
                        .aria_label(label)
                        .w_full()
                        .h(px(82.))
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .text_size(px(13.)),
                ),
            )
            .into_any_element()
    }

    fn action_button(
        &self,
        id: &'static str,
        label: &str,
        enabled: bool,
        s: &Settings,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let mut button = div()
            .id(id)
            .aria_label(label.to_string())
            .test_support()
            .h(px(26.))
            .px(px(10.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(s.control_border)
            .text_size(px(12.))
            .text_color(s.text)
            .child(label.to_string());
        if enabled {
            let hover = s.row_hover_bg;
            button = button
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                    action(view, window, cx);
                }));
        } else {
            button = button.opacity(0.45);
        }
        button.into_any_element()
    }
}

impl Render for RunConfigurationsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_inner(window, cx)
    }
}

impl RunConfigurationsView {
    fn render_inner(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(theme) = crate::api::design::current_ide_theme(cx) else {
            return div()
                .id("run-config-dialog-root")
                .size_full()
                .into_any_element();
        };
        let s = theme.active.settings.clone();
        let titlebar = TitleBar::new()
            .h(px(36.))
            .pl_0()
            .border_b_1()
            .border_color(s.border)
            .bg(s.titlebar_bg)
            .text_color(s.text)
            .child(
                div()
                    .id("run-config-title")
                    .test_support()
                    .h_full()
                    .pl_4()
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .child("运行配置"),
            );

        let mut sidebar = div()
            .id("run-config-sidebar")
            .test_support()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(s.border)
            .bg(s.sidebar_bg)
            .p(px(10.))
            .gap_1();
        sidebar = sidebar.child(
            div()
                .flex()
                .gap_1()
                .pb_1()
                .child(self.action_button(
                    "run-config-new-program",
                    "新建程序",
                    true,
                    &s,
                    cx,
                    |view, window, cx| view.new_program(window, cx),
                ))
                .child(self.action_button(
                    "run-config-new-cargo",
                    "新建 Cargo",
                    true,
                    &s,
                    cx,
                    |view, window, cx| view.new_cargo(window, cx),
                )),
        );
        for (index, configuration) in self.list.configurations.iter().enumerate() {
            let selected = self.selected == Some(index);
            let active = self.list.active.as_deref() == Some(configuration.id.as_str());
            let config_id = configuration.id.clone();
            let row = div()
                .id(("run-config-row", index))
                .aria_label(configuration.name.clone())
                .test_support()
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(4.))
                .text_size(px(12.))
                .text_color(s.text)
                .bg(if selected {
                    s.row_selected_bg
                } else {
                    s.sidebar_bg
                })
                .hover({
                    let hover = s.row_hover_bg;
                    move |style| style.bg(hover)
                })
                .cursor_pointer()
                .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                    let index = view
                        .list
                        .configurations
                        .iter()
                        .position(|config| config.id == config_id)
                        .unwrap_or(0);
                    view.select_index(index, window, cx);
                }))
                .child(
                    div()
                        .min_w(px(0.))
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(configuration.name.clone()),
                );
            sidebar = sidebar.child(if active {
                row.child(
                    div()
                        .text_size(px(10.))
                        .text_color(s.text_muted)
                        .child("当前"),
                )
            } else {
                row
            });
        }

        let mut content = div()
            .id("run-config-content")
            .test_support()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .bg(s.content_bg)
            .p(px(16.))
            .gap(px(10.))
            .overflow_y_scroll();
        if let Some(draft) = self.draft.clone() {
            content =
                content.child(self.render_input("run-config-name", "名称", &self.name_input, &s));
            if draft.configuration_type() == crate::api::runtime::run::CARGO_CONFIGURATION_TYPE {
                let package = draft
                    .option(crate::api::runtime::run::CARGO_OPTION_PACKAGE)
                    .unwrap_or("未选择包")
                    .to_string();
                let bin = draft
                    .option(crate::api::runtime::run::CARGO_OPTION_BIN)
                    .unwrap_or("未选择二进制目标")
                    .to_string();
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(s.text_secondary)
                                .child("配置类型：Cargo"),
                        )
                        .child(
                            div()
                                .id("run-config-cargo-selection")
                                .test_support()
                                .text_size(px(12.))
                                .text_color(s.text)
                                .child(format!("包：{package}  二进制：{bin}")),
                        ),
                );
                if self.targets.is_empty() {
                    content = content.child(
                        div()
                            .id("run-config-no-targets")
                            .test_support()
                            .text_size(px(12.))
                            .text_color(s.text_secondary)
                            .child("先导入 Cargo 工程，再选择要运行的 workspace 包和二进制目标。"),
                    );
                } else {
                    let mut target_buttons = div().flex().flex_wrap().gap_1();
                    for (index, target) in self.targets.iter().enumerate() {
                        let target = target.clone();
                        let selected = draft.option(crate::api::runtime::run::CARGO_OPTION_PACKAGE)
                            == Some(target.package.as_str())
                            && draft.option(crate::api::runtime::run::CARGO_OPTION_BIN)
                                == Some(target.bin.as_str());
                        let mut button = div()
                            .id(("run-config-target", index))
                            .aria_label(target.label.clone())
                            .test_support()
                            .h(px(24.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if selected { s.accent } else { s.control_border })
                            .bg(if selected {
                                s.row_selected_bg
                            } else {
                                s.input_bg
                            })
                            .text_size(px(12.))
                            .text_color(s.text)
                            .child(target.label.clone())
                            .cursor_pointer()
                            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| {
                                view.choose_target(&target, cx);
                            }));
                        if selected {
                            button = button.border_color(s.accent);
                        }
                        target_buttons = target_buttons.child(button);
                    }
                    content = content.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(s.text_secondary)
                                    .child("选择包与二进制目标"),
                            )
                            .child(target_buttons),
                    );
                }
            } else {
                content = content.child(self.render_input(
                    "run-config-program",
                    "程序",
                    &self.program_input,
                    &s,
                ));
            }
            content = content
                .child(self.render_textarea(
                    "run-config-args",
                    "程序参数（每行一个，保留行内空格）",
                    &self.args_input,
                    &s,
                ))
                .child(self.render_textarea(
                    "run-config-env",
                    "环境变量（每行 KEY=VALUE）",
                    &self.env_input,
                    &s,
                ))
                .child(self.render_input("run-config-cwd", "工作目录", &self.cwd_input, &s))
                .child(div().h(px(1.)).w_full().bg(s.border))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(12.)).text_color(s.text_secondary).child(
                            "Rust 工具链（项目级；留空使用 rust-toolchain 文件或默认工具链）",
                        ))
                        .child(self.render_input(
                            "run-config-toolchain",
                            "工具链名称",
                            &self.toolchain_input,
                            &s,
                        ))
                        .child({
                            let mut row = div().flex().flex_wrap().gap_1().child(
                                div()
                                    .id("run-config-toolchain-auto")
                                    .test_support()
                                    .h(px(24.))
                                    .px(px(8.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(s.control_border)
                                    .text_size(px(12.))
                                    .text_color(s.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|view, _: &ClickEvent, window, cx| {
                                        view.set_toolchain("", window, cx);
                                    }))
                                    .child("自动"),
                            );
                            for (index, toolchain) in
                                self.toolchains.clone().into_iter().enumerate()
                            {
                                let name = toolchain.clone();
                                row = row.child(
                                    div()
                                        .id(("run-config-toolchain-option", index))
                                        .test_support()
                                        .h(px(24.))
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(s.control_border)
                                        .text_size(px(12.))
                                        .text_color(s.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(
                                            move |view, _: &ClickEvent, window, cx| {
                                                view.set_toolchain(&name, window, cx);
                                            },
                                        ))
                                        .child(toolchain),
                                );
                            }
                            row
                        }),
                );
        } else {
            content = content.child(
                div()
                    .id("run-config-empty")
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child("没有运行配置。点击左侧「新建程序」或「新建 Cargo」创建。"),
            );
        }

        let mut footer = div()
            .id("run-config-footer")
            .test_support()
            .h(px(42.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(s.border)
            .bg(s.footer_bg);
        if let Some(message) = &self.message {
            footer = footer.child(
                div()
                    .id("run-config-message")
                    .test_support()
                    .min_w(px(0.))
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .text_color(if self.message_is_error {
                        s.error
                    } else {
                        s.text_muted
                    })
                    .child(message.clone()),
            );
        } else {
            footer = footer.child(div().flex_1());
        }
        footer = footer
            .child(self.action_button(
                "run-config-delete",
                "删除",
                self.selected.is_some(),
                &s,
                cx,
                |view, window, cx| view.delete_selected(window, cx),
            ))
            .child(self.action_button(
                "run-config-activate",
                "设为当前",
                self.selected.is_some(),
                &s,
                cx,
                |view, _, cx| view.set_active(cx),
            ))
            .child(self.action_button(
                "run-config-save",
                "保存",
                true,
                &s,
                cx,
                |view, window, cx| view.save(window, cx),
            ))
            .child(self.action_button(
                "run-config-close",
                "关闭",
                true,
                &s,
                cx,
                |_, window, _| window.remove_window(),
            ));

        div()
            .id("run-config-dialog-root")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(s.sidebar_bg)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|_, event: &gpui_kit::KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(sidebar)
                    .child(content),
            )
            .child(footer)
            .into_any_element()
    }
}
