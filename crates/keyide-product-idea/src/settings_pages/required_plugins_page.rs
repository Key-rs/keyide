//! 设置窗口「必需插件」页（`required-plugins`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的 `ExternalDependenciesConfigurable.java` /
//! `ExternalDependenciesManagerImpl.java` / `ExternalDependenciesManager.java` /
//! `DependencyOnPlugin.java`：
//! - 顶部两行说明（`settings.required.plugins.title`，中文取自本机 `localization-zh` 的
//!   `IdeBundle`，产品名占位为 IntelliJ IDEA）；
//! - 下方 596×497 边框盒（1px #26282C）：24px 工具栏（+ 添加 / − 移除 / ✎ 编辑，图标按参考
//!   像素独立绘制：+、− 13px 线条，编辑铅笔 13×13 像素点阵）+ 空态「没有要显示的内容」
//!   （JBList StatusText 上 1/3 位置，13px #73767C）；
//! - 列表行高 24：16px 插件图标 + 真实插件名（粗体）+ 版本约束后缀
//!   （`，版本 '1.0'` / `，'1.0' 和 '2.0' 之间的版本` / `，版本至少为 '1.0'` /
//!   `，版本最高为 '2.0'`，与 `DependencyOnPlugin` + `ExternalDependenciesConfigurable`
//!   的 getMin/getMax 分支一致）；
//! - 「必需插件」对话框（源码 `dialog.title.required.plugin` 在中文包与页名相同）：插件下拉
//!   （真实 `Application::plugin_catalog` 插件描述符，按名称忽略大小写排序，默认首项；支持
//!   搜索过滤）、最低/最高版本输入框（占位 `<any>`，保存前 trim，空串等价 null）、确定/取消；
//!   确认后移除同 plugin_id 旧项并追加新项（与源码 `replaceDependency` 一致），选中新项；
//! - 双击列表行/编辑按钮打开编辑对话框并预填该依赖；移除按钮删除选中项；
//! - Apply 持久化到 Project 作用域 `idea.settings.required-plugins.dependencies`（JSON 数组
//!   `{plugin_id, min_version, max_version}`，按 plugin_id/min/max 排序，等同 IDEA
//!   `ExternalDependenciesManagerImpl.setAllDependencies` 排序后的 `.idea/externalDependencies.xml`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/required-plugins.png`（884×692）与实时 IDEA Community
//! 添加依赖后的列表行（侧栏 286 时页面宽 562→ 参考宽 596 换算：框 596×497，行高 24，
//! 图标左距 7、文字间距 3，选中行 #2A4371）。

use keyide_platform::application::Application;
use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.required-plugins";
const KEY_DEPENDENCIES: &str = "dependencies";
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const BOX_TOP: f32 = 43.;
const BOX_HEIGHT: f32 = 497.;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;

const DIALOG_LEFT: f32 = 88.;
const DIALOG_TOP: f32 = 40.;
const DIALOG_WIDTH: f32 = 420.;
const DIALOG_HEIGHT: f32 = 236.;
const DIALOG_DROPDOWN_LEFT: f32 = 193.;
const DIALOG_DROPDOWN_TOP: f32 = 106.;
const DIALOG_DROPDOWN_WIDTH: f32 = 302.;
const DIALOG_DROPDOWN_HEIGHT: f32 = 168.;

const TITLE_LINE_1: &str = "指定项目所需的插件列表。";
const TITLE_LINE_2: &str = "如果缺少必需插件或需要更新，IntelliJ IDEA 将通知您。";
const EMPTY_TEXT: &str = "没有要显示的内容";
const DIALOG_TITLE: &str = "必需插件";
const DIALOG_PLUGIN_LABEL: &str = "插件:";
const DIALOG_MIN_LABEL: &str = "最低版本:";
const DIALOG_MAX_LABEL: &str = "最高版本:";
const DIALOG_VERSION_ANY: &str = "<any>";

const PLUGIN_LOGO_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8 1.8L14 5L8 8.2L2 5Z" fill="#000000"/><path d="M2 7.7L8 10.9L14 7.7" stroke="#000000" stroke-width="1.4" stroke-linejoin="round"/><path d="M2 10.4L8 13.6L14 10.4" stroke="#000000" stroke-width="1.4" stroke-linejoin="round"/></svg>"##;
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="10" height="6" viewBox="0 0 10 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.5 1.5L5 5L8.5 1.5" stroke="#000000" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// 参考图中编辑铅笔图标的核心像素（相对 16×16 图标盒，由参考截图逐像素测量）。
const PENCIL_PIXELS: [(f32, f32); 28] = [
    (10., 2.),
    (12., 2.),
    (9., 3.),
    (13., 3.),
    (8., 4.),
    (13., 4.),
    (7., 5.),
    (9., 5.),
    (13., 5.),
    (6., 6.),
    (10., 6.),
    (12., 6.),
    (5., 7.),
    (11., 7.),
    (4., 8.),
    (10., 8.),
    (3., 9.),
    (9., 9.),
    (2., 10.),
    (8., 10.),
    (2., 11.),
    (7., 11.),
    (2., 12.),
    (6., 12.),
    (2., 13.),
    (3., 13.),
    (4., 13.),
    (5., 13.),
];

fn hsla(hex: u32) -> Hsla {
    Hsla::from(Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    })
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn slug(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RequiredPluginDependency {
    plugin_id: String,
    min_version: Option<String>,
    max_version: Option<String>,
}

impl RequiredPluginDependency {
    fn sort_key(&self) -> (&str, &str, &str) {
        (
            self.plugin_id.as_str(),
            self.min_version.as_deref().unwrap_or(""),
            self.max_version.as_deref().unwrap_or(""),
        )
    }

    fn version_suffix(&self) -> Option<String> {
        match (&self.min_version, &self.max_version) {
            (Some(min), Some(max)) if min == max => Some(format!("，版本 '{min}'")),
            (Some(min), Some(max)) => Some(format!("，'{min}' 和 '{max}' 之间的版本")),
            (Some(min), None) => Some(format!("，版本至少为 '{min}'")),
            (None, Some(max)) => Some(format!("，版本最高为 '{max}'")),
            _ => None,
        }
    }
}

fn normalize_dependencies(
    dependencies: &[RequiredPluginDependency],
) -> Vec<RequiredPluginDependency> {
    let mut sorted = dependencies.to_vec();
    sorted.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    sorted
}

fn parse_dependency(value: &Value) -> Option<RequiredPluginDependency> {
    let object = value.as_object()?;
    let plugin_id = object.get("plugin_id")?.as_str()?.to_string();
    let min_version = object
        .get("min_version")
        .and_then(Value::as_str)
        .map(str::to_string);
    let max_version = object
        .get("max_version")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(RequiredPluginDependency {
        plugin_id,
        min_version,
        max_version,
    })
}

fn load_dependencies(settings: Option<&SettingsService>) -> Vec<RequiredPluginDependency> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_DEPENDENCIES)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| entries.iter().filter_map(parse_dependency).collect())
        .unwrap_or_default()
}

fn serialize_dependencies(dependencies: &[RequiredPluginDependency]) -> Value {
    Value::Array(
        dependencies
            .iter()
            .map(|dependency| {
                let mut object = Map::new();
                object.insert(
                    "plugin_id".to_string(),
                    Value::String(dependency.plugin_id.clone()),
                );
                object.insert(
                    "min_version".to_string(),
                    dependency
                        .min_version
                        .as_ref()
                        .map(|value| Value::String(value.clone()))
                        .unwrap_or(Value::Null),
                );
                object.insert(
                    "max_version".to_string(),
                    dependency
                        .max_version
                        .as_ref()
                        .map(|value| Value::String(value.clone()))
                        .unwrap_or(Value::Null),
                );
                Value::Object(object)
            })
            .collect(),
    )
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_DEPENDENCIES),
        owner,
        SettingScope::Project,
        Value::Array(Vec::new()),
        |value| {
            let Some(entries) = value.as_array() else {
                return Err("必需插件依赖需要数组".to_string());
            };
            for (index, entry) in entries.iter().enumerate() {
                let Some(object) = entry.as_object() else {
                    return Err(format!("必需插件第 {} 项需要对象", index + 1));
                };
                let Some(plugin_id) = object.get("plugin_id").and_then(Value::as_str) else {
                    return Err(format!("必需插件第 {} 项缺少 plugin_id", index + 1));
                };
                if plugin_id.trim().is_empty() {
                    return Err(format!("必需插件第 {} 项 plugin_id 不能为空", index + 1));
                }
                for field in ["min_version", "max_version"] {
                    match object.get(field) {
                        None | Some(Value::Null) => {}
                        Some(value) if value.is_string() => {}
                        Some(_) => {
                            return Err(format!(
                                "必需插件第 {} 项的 {field} 需要字符串或 null",
                                index + 1
                            ));
                        }
                    }
                }
            }
            Ok(())
        },
    );
}

/// 真实插件目录（内置 + 已加载的运行时插件描述符）按名称忽略大小写排序；编辑时若原 id
/// 不在目录中，按源码 `editPluginDependency` 语义补入原始 id。
fn plugin_choices(
    application: Option<&Application>,
    extra_plugin_id: Option<&str>,
) -> Vec<(String, String)> {
    let mut choices: Vec<(String, String)> = Vec::new();
    if let Some(application) = application {
        for descriptor in application.plugin_catalog().descriptors() {
            let id = descriptor.id.0.to_string();
            if choices.iter().any(|(existing, _)| existing == &id) {
                continue;
            }
            choices.push((id, descriptor.name.clone()));
        }
        for descriptor in application.extension_hosts().descriptors() {
            if choices
                .iter()
                .any(|(existing, _)| existing == &descriptor.id)
            {
                continue;
            }
            choices.push((descriptor.id, descriptor.name));
        }
    }
    if let Some(extra_id) = extra_plugin_id
        && !extra_id.is_empty()
        && !choices.iter().any(|(existing, _)| existing == extra_id)
    {
        choices.push((extra_id.to_string(), extra_id.to_string()));
    }
    choices.sort_by(|a, b| {
        a.1.to_lowercase()
            .cmp(&b.1.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    choices
}

fn plugin_display_name(application: Option<&Application>, plugin_id: &str) -> String {
    application
        .and_then(|application| {
            application
                .plugin_catalog()
                .descriptors()
                .iter()
                .find(|descriptor| descriptor.id.0 == plugin_id)
                .map(|descriptor| descriptor.name.clone())
                .or_else(|| {
                    application
                        .extension_hosts()
                        .descriptors()
                        .into_iter()
                        .find(|descriptor| descriptor.id == plugin_id)
                        .map(|descriptor| descriptor.name)
                })
        })
        .unwrap_or_else(|| plugin_id.to_string())
}

struct RequiredPluginDialogState {
    choices: Vec<(String, String)>,
    selected_plugin_id: Option<String>,
    plugin_open: bool,
    min_input: Entity<InputState>,
    max_input: Entity<InputState>,
}

/// 必需插件页草稿状态。
pub(super) struct RequiredPluginsUiState {
    dependencies: Vec<RequiredPluginDependency>,
    baseline_dependencies: Vec<RequiredPluginDependency>,
    selected: Option<usize>,
    dialog: Option<RequiredPluginDialogState>,
    list_scroll: keyide_ui::api::kit::ScrollHandle,
    dialog_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl RequiredPluginsUiState {
    pub(super) fn new(settings: Option<&SettingsService>) -> Self {
        register_schema(settings);
        let dependencies = load_dependencies(settings);
        let baseline_dependencies = normalize_dependencies(&dependencies);
        Self {
            dependencies,
            baseline_dependencies,
            selected: None,
            dialog: None,
            list_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            dialog_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        match &self.dialog {
            Some(dialog) => vec![dialog.min_input.clone(), dialog.max_input.clone()],
            None => Vec::new(),
        }
    }

    fn normalized(&self) -> Vec<RequiredPluginDependency> {
        normalize_dependencies(&self.dependencies)
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.normalized() != self.baseline_dependencies
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let normalized = self.normalized();
        if normalized == self.baseline_dependencies {
            return Vec::new();
        }
        vec![(
            storage_key(KEY_DEPENDENCIES),
            SettingScope::Project,
            serialize_dependencies(&normalized),
        )]
    }

    pub(super) fn mark_saved(&mut self) {
        let selected_dependency = self
            .selected
            .and_then(|index| self.dependencies.get(index).cloned());
        let normalized = self.normalized();
        self.dependencies = normalized.clone();
        self.baseline_dependencies = normalized;
        self.selected = selected_dependency.and_then(|dependency| {
            self.dependencies
                .iter()
                .position(|entry| *entry == dependency)
        });
        self.dialog = None;
    }

    pub(super) fn reload(&mut self, settings: Option<&SettingsService>) {
        let dependencies = load_dependencies(settings);
        self.baseline_dependencies = normalize_dependencies(&dependencies);
        self.dependencies = dependencies;
        self.selected = None;
        self.dialog = None;
    }
}

impl IdeaSettingsPages {
    pub(super) fn required_plugins_init(
        settings: Option<&SettingsService>,
    ) -> RequiredPluginsUiState {
        RequiredPluginsUiState::new(settings)
    }

    fn required_plugins_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn required_plugins_discard(&mut self) {
        let settings = self.required_plugins_settings();
        self.required_plugins_ui.reload(settings.as_ref());
    }

    pub(super) fn required_plugins_updates(&self) -> Vec<(String, SettingScope, Value)> {
        self.required_plugins_ui.build_updates()
    }

    pub(super) fn required_plugins_mark_saved(&mut self) {
        self.required_plugins_ui.mark_saved();
    }

    pub(super) fn required_plugins_dirty(&self) -> bool {
        self.required_plugins_ui.is_dirty()
    }

    pub fn required_plugins_is_dirty(&self) -> bool {
        self.required_plugins_ui.is_dirty()
    }

    pub fn required_plugins_len(&self) -> usize {
        self.required_plugins_ui.dependencies.len()
    }

    pub fn required_plugins_item(
        &self,
        index: usize,
    ) -> Option<(String, Option<String>, Option<String>)> {
        self.required_plugins_ui
            .dependencies
            .get(index)
            .map(|dependency| {
                (
                    dependency.plugin_id.clone(),
                    dependency.min_version.clone(),
                    dependency.max_version.clone(),
                )
            })
    }

    pub fn required_plugins_row_text(&self, index: usize) -> Option<String> {
        self.required_plugins_ui
            .dependencies
            .get(index)
            .map(|dependency| {
                let name = plugin_display_name(self.application.as_ref(), &dependency.plugin_id);
                match dependency.version_suffix() {
                    Some(suffix) => format!("{name}{suffix}"),
                    None => name,
                }
            })
    }

    pub fn required_plugins_selected(&self) -> Option<usize> {
        self.required_plugins_ui.selected
    }

    pub fn required_plugins_dialog_open(&self) -> bool {
        self.required_plugins_ui.dialog.is_some()
    }

    pub fn required_plugins_dialog_selected_plugin(&self) -> Option<String> {
        self.required_plugins_ui
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.selected_plugin_id.clone())
    }

    pub fn required_plugins_input(&self, field: &str) -> Option<Entity<InputState>> {
        let dialog = self.required_plugins_ui.dialog.as_ref()?;
        match field {
            "min" => Some(dialog.min_input.clone()),
            "max" => Some(dialog.max_input.clone()),
            _ => None,
        }
    }

    fn required_plugins_create_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        extra_plugin_id: Option<&str>,
        selected_plugin_id: Option<String>,
        min_value: &str,
        max_value: &str,
    ) {
        let choices = plugin_choices(self.application.as_ref(), extra_plugin_id);
        let selected_plugin_id = selected_plugin_id
            .or_else(|| choices.first().map(|(id, _)| id.clone()))
            .filter(|_| !choices.is_empty());
        let min_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(min_value.to_string()))
                .placeholder(SharedString::from(DIALOG_VERSION_ANY))
        });
        let max_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(max_value.to_string()))
                .placeholder(SharedString::from(DIALOG_VERSION_ANY))
        });
        self.required_plugins_ui.dialog = Some(RequiredPluginDialogState {
            choices,
            selected_plugin_id,
            plugin_open: false,
            min_input,
            max_input,
        });
        cx.notify();
    }

    fn required_plugins_open_add_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.required_plugins_ui.dialog.is_some() {
            return;
        }
        self.required_plugins_create_dialog(window, cx, None, None, "", "");
    }

    fn required_plugins_open_edit_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.required_plugins_ui.dialog.is_some() {
            return;
        }
        let Some(index) = self.required_plugins_ui.selected else {
            return;
        };
        let Some(dependency) = self.required_plugins_ui.dependencies.get(index).cloned() else {
            return;
        };
        let min_value = dependency.min_version.clone().unwrap_or_default();
        let max_value = dependency.max_version.clone().unwrap_or_default();
        let plugin_id = dependency.plugin_id.clone();
        self.required_plugins_create_dialog(
            window,
            cx,
            Some(&plugin_id),
            Some(plugin_id.clone()),
            &min_value,
            &max_value,
        );
    }

    fn required_plugins_cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.required_plugins_ui.dialog = None;
        cx.notify();
    }

    fn required_plugins_toggle_plugin_dropdown(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.required_plugins_ui.dialog {
            dialog.plugin_open = !dialog.plugin_open;
        }
        cx.notify();
    }

    fn required_plugins_pick_plugin(&mut self, plugin_id: String, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.required_plugins_ui.dialog {
            dialog.selected_plugin_id = Some(plugin_id);
            dialog.plugin_open = false;
        }
        cx.notify();
    }

    fn required_plugins_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.required_plugins_ui.dialog.take() else {
            return;
        };
        let Some(plugin_id) = dialog.selected_plugin_id else {
            cx.notify();
            return;
        };
        let min_version = {
            let value = dialog.min_input.read(cx).value().trim().to_string();
            if value.is_empty() { None } else { Some(value) }
        };
        let max_version = {
            let value = dialog.max_input.read(cx).value().trim().to_string();
            if value.is_empty() { None } else { Some(value) }
        };
        self.required_plugins_ui
            .dependencies
            .retain(|dependency| dependency.plugin_id != plugin_id);
        self.required_plugins_ui
            .dependencies
            .push(RequiredPluginDependency {
                plugin_id,
                min_version,
                max_version,
            });
        self.required_plugins_ui.selected = Some(self.required_plugins_ui.dependencies.len() - 1);
        cx.notify();
    }

    fn required_plugins_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.required_plugins_ui.selected else {
            return;
        };
        if index >= self.required_plugins_ui.dependencies.len() {
            return;
        }
        self.required_plugins_ui.dependencies.remove(index);
        self.required_plugins_ui.selected = if self.required_plugins_ui.dependencies.is_empty() {
            None
        } else {
            Some(index.min(self.required_plugins_ui.dependencies.len() - 1))
        };
        cx.notify();
    }

    fn required_plugins_row_click(
        &mut self,
        index: usize,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.required_plugins_ui.dependencies.len() {
            return;
        }
        self.required_plugins_ui.selected = Some(index);
        if click_count >= 2 {
            self.required_plugins_open_edit_dialog(window, cx);
        } else {
            cx.notify();
        }
    }

    fn required_plugins_icon_button(
        id: &'static str,
        aria: &'static str,
        left: f32,
        enabled: bool,
        s: &Settings,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        icon: AnyElement,
    ) -> AnyElement {
        div()
            .id(id)
            .aria_label(aria)
            .test_support()
            .absolute()
            .left(px(left))
            .top(px(0.))
            .size(px(24.))
            .rounded(px(3.))
            .flex()
            .items_center()
            .justify_center()
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(on_click)
            })
            .child(icon)
            .into_any_element()
    }

    fn required_plugins_plus_icon(color: Hsla) -> AnyElement {
        div()
            .relative()
            .size(px(13.))
            .child(
                div()
                    .absolute()
                    .left(px(6.))
                    .top(px(0.))
                    .w(px(1.))
                    .h(px(13.))
                    .bg(color),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(6.))
                    .w(px(13.))
                    .h(px(1.))
                    .bg(color),
            )
            .into_any_element()
    }

    fn required_plugins_minus_icon(color: Hsla) -> AnyElement {
        div()
            .relative()
            .size(px(13.))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(6.))
                    .w(px(13.))
                    .h(px(1.))
                    .bg(color),
            )
            .into_any_element()
    }

    fn required_plugins_pencil_icon(color: Hsla) -> AnyElement {
        let mut icon = div().relative().size(px(16.));
        for (x, y) in PENCIL_PIXELS {
            icon = icon.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .size(px(1.))
                    .bg(color),
            );
        }
        icon.into_any_element()
    }

    fn required_plugins_plugin_icon(s: &Settings) -> AnyElement {
        div()
            .w(px(16.))
            .h(px(16.))
            .flex_none()
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(PLUGIN_LOGO_SVG)
                    .size(px(16.))
                    .text_color(s.link),
            )
            .into_any_element()
    }

    pub(super) fn required_plugins_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.required_plugins_ui;
        let selected = state.selected;
        let has_selection = selected.is_some_and(|index| index < state.dependencies.len());

        // ---------- 顶部两行说明 ----------
        let title = div()
            .id("settings-required-plugins-title")
            .test_support()
            .absolute()
            .left(px(1.))
            .top(px(1.))
            .w(px(PAGE_WIDTH))
            .flex()
            .flex_col()
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(s.text)
            .child(TITLE_LINE_1)
            .child(TITLE_LINE_2);

        // ---------- 列表盒工具栏 +/−/✎ ----------
        let add_button = {
            let weak = cx.weak_entity();
            Self::required_plugins_icon_button(
                "settings-required-plugins-add",
                "添加必需插件",
                1.,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.required_plugins_open_add_dialog(window, cx);
                    });
                },
                Self::required_plugins_plus_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            Self::required_plugins_icon_button(
                "settings-required-plugins-remove",
                "移除必需插件",
                27.,
                has_selection,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.required_plugins_remove_selected(cx);
                    });
                },
                Self::required_plugins_minus_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let edit_button = {
            let weak = cx.weak_entity();
            Self::required_plugins_icon_button(
                "settings-required-plugins-edit",
                "编辑必需插件",
                53.,
                has_selection,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.required_plugins_open_edit_dialog(window, cx);
                    });
                },
                Self::required_plugins_pencil_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let toolbar = div()
            .id("settings-required-plugins-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button)
            .child(edit_button);

        let list_body: AnyElement = if state.dependencies.is_empty() {
            div()
                .id("settings-required-plugins-list")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .top(px(152.))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("settings-required-plugins-empty")
                                .test_support()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text_secondary)
                                .child(EMPTY_TEXT),
                        ),
                )
                .into_any_element()
        } else {
            let mut rows = div().flex().flex_col().w_full();
            for (index, dependency) in state.dependencies.iter().enumerate() {
                let is_selected = selected == Some(index);
                let plugin_name =
                    plugin_display_name(self.application.as_ref(), &dependency.plugin_id);
                let suffix = dependency.version_suffix();
                let weak = cx.weak_entity();
                let mut text_line = div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(plugin_name.clone()),
                    );
                let mut row_text = plugin_name;
                if let Some(suffix) = suffix {
                    row_text.push_str(&suffix);
                    text_line = text_line.child(div().flex_none().child(suffix));
                }
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-required-plugins-row-{index}"
                        )))
                        .aria_label(row_text)
                        .test_support()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .pl(px(7.))
                        .pr(px(8.))
                        .cursor_pointer()
                        .when(is_selected, |this| this.bg(s.row_selected_bg))
                        .when(!is_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |event: &ClickEvent, window, cx| {
                            let clicks = event.click_count();
                            let _ = weak.update(cx, |this, cx| {
                                this.required_plugins_row_click(index, clicks, window, cx);
                            });
                        })
                        .child(Self::required_plugins_plugin_icon(s))
                        .child(text_line),
                );
            }
            div()
                .id("settings-required-plugins-list")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .id("settings-required-plugins-scroll")
                        .test_support()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&state.list_scroll)
                        .pt(px(4.))
                        .pb(px(4.))
                        .child(rows),
                )
                .child(
                    keyide_ui::api::kit::component::scroll::Scrollbar::vertical(&state.list_scroll)
                        .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                        .styles(|styles| {
                            styles
                                .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                                .thumb(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_hover(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                                .thumb_active(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .inset(px(2.))
                                        .radius(px(3.5))
                                })
                        }),
                )
                .into_any_element()
        };

        let list_box = div()
            .id("settings-required-plugins-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(BOX_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(BOX_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(list_body);

        // ---------- 「必需插件」对话框 ----------
        let dialog_overlay: Option<AnyElement> = state.dialog.as_ref().map(|dialog| {
            let selected_name = dialog.selected_plugin_id.as_deref().map(|id| {
                dialog
                    .choices
                    .iter()
                    .find(|(choice_id, _)| choice_id == id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| plugin_display_name(self.application.as_ref(), id))
            });
            let min_input = Input::new(&dialog.min_input)
                .aria_label("最低版本")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let max_input = Input::new(&dialog.max_input)
                .aria_label("最高版本")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));

            let weak_plugin = cx.weak_entity();
            let weak_cancel = cx.weak_entity();
            let weak_ok = cx.weak_entity();
            let ok_enabled = dialog.selected_plugin_id.is_some();
            let combo = div()
                .id("settings-required-plugins-dialog-plugin")
                .aria_label("插件")
                .test_support()
                .relative()
                .flex_1()
                .h(px(28.))
                .rounded(px(4.))
                .border_1()
                .border_color(if dialog.plugin_open {
                    s.accent
                } else {
                    s.input_border
                })
                .bg(s.input_bg)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .px(px(8.))
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak_plugin.update(cx, |this, cx| {
                        this.required_plugins_toggle_plugin_dropdown(cx);
                    });
                })
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(selected_name.clone().unwrap_or_default()),
                )
                .child(
                    keyide_ui::api::kit::component::Icon::default()
                        .data(CHEVRON_DOWN_SVG)
                        .size(px(10.))
                        .text_color(s.text_secondary),
                );

            let label = |id: &'static str, text: &'static str| {
                div()
                    .id(id)
                    .test_support()
                    .w(px(84.))
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(text)
                    .into_any_element()
            };
            let row = |label_el: AnyElement, control: AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(28.))
                    .child(label_el)
                    .child(control)
            };

            let dialog_panel = div()
                .id("settings-required-plugins-dialog")
                .test_support()
                .absolute()
                .left(px(DIALOG_LEFT))
                .top(px(DIALOG_TOP))
                .w(px(DIALOG_WIDTH))
                .h(px(DIALOG_HEIGHT))
                .p(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .gap(px(8.))
                .occlude()
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(DIALOG_TITLE),
                )
                .child(row(
                    label(
                        "settings-required-plugins-dialog-plugin-label",
                        DIALOG_PLUGIN_LABEL,
                    ),
                    combo.into_any_element(),
                ))
                .child(row(
                    label(
                        "settings-required-plugins-dialog-min-label",
                        DIALOG_MIN_LABEL,
                    ),
                    div()
                        .id("settings-required-plugins-dialog-min-version")
                        .test_support()
                        .flex_1()
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(min_input, px(28.)))
                        .into_any_element(),
                ))
                .child(row(
                    label(
                        "settings-required-plugins-dialog-max-label",
                        DIALOG_MAX_LABEL,
                    ),
                    div()
                        .id("settings-required-plugins-dialog-max-version")
                        .test_support()
                        .flex_1()
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(max_input, px(28.)))
                        .into_any_element(),
                ))
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-required-plugins-dialog-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.required_plugins_cancel_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-required-plugins-dialog-ok",
                            "确定",
                            72.,
                            ok_enabled,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.required_plugins_confirm_dialog(cx);
                                });
                            },
                        )),
                );

            let dropdown: Option<AnyElement> = if dialog.plugin_open {
                let mut option_rows = div().flex().flex_col().w_full();
                for (id, name) in &dialog.choices {
                    let is_selected = dialog.selected_plugin_id.as_deref() == Some(id.as_str());
                    let weak = cx.weak_entity();
                    let option_id = id.clone();
                    option_rows = option_rows.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-required-plugins-dialog-plugin-option-{}",
                                slug(id)
                            )))
                            .aria_label(name.clone())
                            .test_support()
                            .h(px(ROW_HEIGHT))
                            .w_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .px(px(8.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .when(is_selected, |this| this.bg(s.menu_border))
                            .when(!is_selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.required_plugins_pick_plugin(option_id.clone(), cx);
                                });
                            })
                            .child(name.clone()),
                    );
                }
                Some(
                    div()
                        .id("settings-required-plugins-dialog-plugin-dropdown")
                        .test_support()
                        .absolute()
                        .left(px(DIALOG_DROPDOWN_LEFT))
                        .top(px(DIALOG_DROPDOWN_TOP))
                        .w(px(DIALOG_DROPDOWN_WIDTH))
                        .h(px(DIALOG_DROPDOWN_HEIGHT))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(s.menu_border)
                        .bg(s.menu_bg)
                        .p(px(4.))
                        .occlude()
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("settings-required-plugins-dialog-plugin-list")
                                        .test_support()
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&state.dialog_scroll)
                                        .child(option_rows),
                                )
                                .child(
                                    keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                                        &state.dialog_scroll,
                                    )
                                    .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                                    .styles(|styles| {
                                        styles
                                            .track(|track| {
                                                track.bg(Hsla::transparent_black()).width(px(9.))
                                            })
                                            .thumb(|thumb| {
                                                thumb
                                                    .bg(s.scrollbar_thumb)
                                                    .width(px(7.))
                                                    .inset(px(2.))
                                                    .radius(px(3.5))
                                            })
                                            .thumb_hover(|thumb| {
                                                thumb
                                                    .bg(s.scrollbar_thumb)
                                                    .width(px(7.))
                                                    .inset(px(2.))
                                                    .radius(px(3.5))
                                            })
                                            .thumb_active(|thumb| {
                                                thumb
                                                    .bg(s.scrollbar_thumb)
                                                    .width(px(7.))
                                                    .inset(px(2.))
                                                    .radius(px(3.5))
                                            })
                                    }),
                                ),
                        )
                        .into_any_element(),
                )
            } else {
                None
            };

            let weak_backdrop = cx.weak_entity();
            let mut layer = div()
                .id("settings-required-plugins-dialog-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-required-plugins-dialog-backdrop")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .occlude()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_backdrop.update(cx, |this, cx| {
                                this.required_plugins_cancel_dialog(cx);
                            });
                        }),
                )
                .child(dialog_panel);
            if let Some(dropdown) = dropdown {
                layer = layer.child(dropdown);
            }
            layer.into_any_element()
        });

        let mut page = div()
            .id("settings-required-plugins-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(title)
            .child(list_box);
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
