//! 设置窗口「外观」页（逐页像素对齐，IDEA Community 2026.3 `AppearanceConfigurable`）。
//!
//! 布局/几何/颜色对照 `.scratch/idea-ref/settings/look-feel.png`（客户区 884×692）：
//! 内容区左上 (272,85) 起：主题下拉 180×28、同步系统复选框、编辑器配色方案下拉 194×28、
//! 工具窗口背景说明、自定义字体与字号（未勾选时禁用）、UI 选项分组标题分隔线、双列复选框、
//! 主菜单下拉 221×28、背景图像按钮 150×28，以及下方树视图/工具窗口/演示模式/抗锯齿分组。
//! 选项语义/默认值来自 `AppearanceConfigurable.kt` + `UISettingsState.kt`；界面文案取自
//! IDEA 2026.3 中文语言包（标签/名称参考数据）。主题/配色方案与 UI 选项草稿在应用时提交，
//! 重置/放弃恢复已保存值；主题切换经既有外观运行时立即刷新界面，其余选项持久化到
//! `idea.settings.look-feel.*`（运行时未接线项在逐页总账登记）。

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.look-feel";

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

const THEME_DARK: &str = "IDEA Islands Dark";
const THEME_LIGHT: &str = "IDEA Islands Light";
const DEFAULT_FONT_FACE: &str = "Microsoft YaHei UI";
const DEFAULT_FONT_SIZE: &str = "12";
const MENU_UNDER_HAMBURGER: &str = "UNDER_HAMBURGER_BUTTON";
const MENU_MERGED: &str = "MERGED_WITH_MAIN_TOOLBAR";
const MENU_SEPARATE: &str = "SEPARATE_TOOLBAR";
const AA_SUBPIXEL: &str = "SUBPIXEL";
const AA_GREYSCALE: &str = "GREYSCALE";
const AA_OFF: &str = "OFF";

/// 外观页可持久化/可草稿值（默认值对齐 `UISettingsState`：项目颜色/图标/切换弹窗/平滑滚动/
/// 菜单与控件助记符默认开启，其余默认关闭；字体默认系统 UI 字体 12）。
#[derive(Clone, Debug, PartialEq)]
struct AppearanceValues {
    theme: String,
    syntax_theme: Option<String>,
    sync_with_os: bool,
    different_tool_window_background: bool,
    use_custom_font: bool,
    font_face: String,
    font_size: String,
    compact_mode: bool,
    full_path_in_window_header: bool,
    project_colors_in_main_toolbar: bool,
    keep_popups_open_for_toggles: bool,
    main_menu_display_mode: String,
    dnd_with_alt_only: bool,
    smooth_scrolling: bool,
    mnemonics_in_controls: bool,
    mnemonics_in_menu: bool,
    display_icons_in_menu_items: bool,
    show_tree_indent_guides: bool,
    compact_tree_indents: bool,
    expand_nodes_with_single_click: bool,
    show_tool_window_bars: bool,
    show_tool_window_names: bool,
    left_horizontal_split: bool,
    right_horizontal_split: bool,
    widescreen_tool_window_layout: bool,
    remember_size_for_each_tool_window: bool,
    show_tool_window_numbers: bool,
    presentation_mode_scale: String,
    ide_antialiasing: String,
    editor_antialiasing: String,
    background_image_path: String,
}

impl Default for AppearanceValues {
    fn default() -> Self {
        Self {
            theme: THEME_DARK.to_string(),
            syntax_theme: None,
            sync_with_os: false,
            different_tool_window_background: false,
            use_custom_font: false,
            font_face: DEFAULT_FONT_FACE.to_string(),
            font_size: DEFAULT_FONT_SIZE.to_string(),
            compact_mode: false,
            full_path_in_window_header: false,
            project_colors_in_main_toolbar: true,
            keep_popups_open_for_toggles: true,
            main_menu_display_mode: MENU_UNDER_HAMBURGER.to_string(),
            dnd_with_alt_only: false,
            smooth_scrolling: true,
            mnemonics_in_controls: true,
            mnemonics_in_menu: true,
            display_icons_in_menu_items: true,
            show_tree_indent_guides: false,
            compact_tree_indents: false,
            expand_nodes_with_single_click: false,
            show_tool_window_bars: true,
            show_tool_window_names: false,
            left_horizontal_split: false,
            right_horizontal_split: false,
            widescreen_tool_window_layout: false,
            remember_size_for_each_tool_window: false,
            show_tool_window_numbers: false,
            presentation_mode_scale: "100%".to_string(),
            ide_antialiasing: AA_GREYSCALE.to_string(),
            editor_antialiasing: AA_GREYSCALE.to_string(),
            background_image_path: String::new(),
        }
    }
}

#[derive(Clone, Copy)]
enum RawKind {
    Bool,
    Text,
}

fn raw_definitions() -> Vec<(&'static str, RawKind, Value)> {
    let d = AppearanceValues::default();
    vec![
        ("sync_with_os", RawKind::Bool, Value::Bool(d.sync_with_os)),
        (
            "different_tool_window_background",
            RawKind::Bool,
            Value::Bool(d.different_tool_window_background),
        ),
        (
            "use_custom_font",
            RawKind::Bool,
            Value::Bool(d.use_custom_font),
        ),
        (
            "font_face",
            RawKind::Text,
            Value::String(d.font_face.clone()),
        ),
        (
            "font_size",
            RawKind::Text,
            Value::String(d.font_size.clone()),
        ),
        ("compact_mode", RawKind::Bool, Value::Bool(d.compact_mode)),
        (
            "full_path_in_window_header",
            RawKind::Bool,
            Value::Bool(d.full_path_in_window_header),
        ),
        (
            "project_colors_in_main_toolbar",
            RawKind::Bool,
            Value::Bool(d.project_colors_in_main_toolbar),
        ),
        (
            "keep_popups_open_for_toggles",
            RawKind::Bool,
            Value::Bool(d.keep_popups_open_for_toggles),
        ),
        (
            "main_menu_display_mode",
            RawKind::Text,
            Value::String(d.main_menu_display_mode.clone()),
        ),
        (
            "dnd_with_alt_only",
            RawKind::Bool,
            Value::Bool(d.dnd_with_alt_only),
        ),
        (
            "smooth_scrolling",
            RawKind::Bool,
            Value::Bool(d.smooth_scrolling),
        ),
        (
            "mnemonics_in_controls",
            RawKind::Bool,
            Value::Bool(d.mnemonics_in_controls),
        ),
        (
            "mnemonics_in_menu",
            RawKind::Bool,
            Value::Bool(d.mnemonics_in_menu),
        ),
        (
            "display_icons_in_menu_items",
            RawKind::Bool,
            Value::Bool(d.display_icons_in_menu_items),
        ),
        (
            "show_tree_indent_guides",
            RawKind::Bool,
            Value::Bool(d.show_tree_indent_guides),
        ),
        (
            "compact_tree_indents",
            RawKind::Bool,
            Value::Bool(d.compact_tree_indents),
        ),
        (
            "expand_nodes_with_single_click",
            RawKind::Bool,
            Value::Bool(d.expand_nodes_with_single_click),
        ),
        (
            "show_tool_window_bars",
            RawKind::Bool,
            Value::Bool(d.show_tool_window_bars),
        ),
        (
            "show_tool_window_names",
            RawKind::Bool,
            Value::Bool(d.show_tool_window_names),
        ),
        (
            "left_horizontal_split",
            RawKind::Bool,
            Value::Bool(d.left_horizontal_split),
        ),
        (
            "right_horizontal_split",
            RawKind::Bool,
            Value::Bool(d.right_horizontal_split),
        ),
        (
            "widescreen_tool_window_layout",
            RawKind::Bool,
            Value::Bool(d.widescreen_tool_window_layout),
        ),
        (
            "remember_size_for_each_tool_window",
            RawKind::Bool,
            Value::Bool(d.remember_size_for_each_tool_window),
        ),
        (
            "show_tool_window_numbers",
            RawKind::Bool,
            Value::Bool(d.show_tool_window_numbers),
        ),
        (
            "presentation_mode_scale",
            RawKind::Text,
            Value::String(d.presentation_mode_scale.clone()),
        ),
        (
            "ide_antialiasing",
            RawKind::Text,
            Value::String(d.ide_antialiasing.clone()),
        ),
        (
            "editor_antialiasing",
            RawKind::Text,
            Value::String(d.editor_antialiasing.clone()),
        ),
        (
            "background_image_path",
            RawKind::Text,
            Value::String(d.background_image_path.clone()),
        ),
    ]
}

fn apply_raw(values: &mut AppearanceValues, key: &str, value: &Value) {
    fn bool_of(value: &Value) -> Option<bool> {
        value.as_bool()
    }
    fn text_of(value: &Value) -> Option<String> {
        value.as_str().map(str::to_string)
    }
    match key {
        "sync_with_os" => values.sync_with_os = bool_of(value).unwrap_or(values.sync_with_os),
        "different_tool_window_background" => {
            values.different_tool_window_background =
                bool_of(value).unwrap_or(values.different_tool_window_background)
        }
        "use_custom_font" => {
            values.use_custom_font = bool_of(value).unwrap_or(values.use_custom_font)
        }
        "font_face" => values.font_face = text_of(value).unwrap_or(values.font_face.clone()),
        "font_size" => values.font_size = text_of(value).unwrap_or(values.font_size.clone()),
        "compact_mode" => values.compact_mode = bool_of(value).unwrap_or(values.compact_mode),
        "full_path_in_window_header" => {
            values.full_path_in_window_header =
                bool_of(value).unwrap_or(values.full_path_in_window_header)
        }
        "project_colors_in_main_toolbar" => {
            values.project_colors_in_main_toolbar =
                bool_of(value).unwrap_or(values.project_colors_in_main_toolbar)
        }
        "keep_popups_open_for_toggles" => {
            values.keep_popups_open_for_toggles =
                bool_of(value).unwrap_or(values.keep_popups_open_for_toggles)
        }
        "main_menu_display_mode" => {
            values.main_menu_display_mode =
                text_of(value).unwrap_or(values.main_menu_display_mode.clone())
        }
        "dnd_with_alt_only" => {
            values.dnd_with_alt_only = bool_of(value).unwrap_or(values.dnd_with_alt_only)
        }
        "smooth_scrolling" => {
            values.smooth_scrolling = bool_of(value).unwrap_or(values.smooth_scrolling)
        }
        "mnemonics_in_controls" => {
            values.mnemonics_in_controls = bool_of(value).unwrap_or(values.mnemonics_in_controls)
        }
        "mnemonics_in_menu" => {
            values.mnemonics_in_menu = bool_of(value).unwrap_or(values.mnemonics_in_menu)
        }
        "display_icons_in_menu_items" => {
            values.display_icons_in_menu_items =
                bool_of(value).unwrap_or(values.display_icons_in_menu_items)
        }
        "show_tree_indent_guides" => {
            values.show_tree_indent_guides =
                bool_of(value).unwrap_or(values.show_tree_indent_guides)
        }
        "compact_tree_indents" => {
            values.compact_tree_indents = bool_of(value).unwrap_or(values.compact_tree_indents)
        }
        "expand_nodes_with_single_click" => {
            values.expand_nodes_with_single_click =
                bool_of(value).unwrap_or(values.expand_nodes_with_single_click)
        }
        "show_tool_window_bars" => {
            values.show_tool_window_bars = bool_of(value).unwrap_or(values.show_tool_window_bars)
        }
        "show_tool_window_names" => {
            values.show_tool_window_names = bool_of(value).unwrap_or(values.show_tool_window_names)
        }
        "left_horizontal_split" => {
            values.left_horizontal_split = bool_of(value).unwrap_or(values.left_horizontal_split)
        }
        "right_horizontal_split" => {
            values.right_horizontal_split = bool_of(value).unwrap_or(values.right_horizontal_split)
        }
        "widescreen_tool_window_layout" => {
            values.widescreen_tool_window_layout =
                bool_of(value).unwrap_or(values.widescreen_tool_window_layout)
        }
        "remember_size_for_each_tool_window" => {
            values.remember_size_for_each_tool_window =
                bool_of(value).unwrap_or(values.remember_size_for_each_tool_window)
        }
        "show_tool_window_numbers" => {
            values.show_tool_window_numbers =
                bool_of(value).unwrap_or(values.show_tool_window_numbers)
        }
        "presentation_mode_scale" => {
            values.presentation_mode_scale =
                text_of(value).unwrap_or(values.presentation_mode_scale.clone())
        }
        "ide_antialiasing" => {
            values.ide_antialiasing = text_of(value).unwrap_or(values.ide_antialiasing.clone())
        }
        "editor_antialiasing" => {
            values.editor_antialiasing =
                text_of(value).unwrap_or(values.editor_antialiasing.clone())
        }
        "background_image_path" => {
            values.background_image_path =
                text_of(value).unwrap_or(values.background_image_path.clone())
        }
        _ => {}
    }
}

fn raw_value_of(values: &AppearanceValues, key: &str) -> Value {
    match key {
        "sync_with_os" => Value::Bool(values.sync_with_os),
        "different_tool_window_background" => Value::Bool(values.different_tool_window_background),
        "use_custom_font" => Value::Bool(values.use_custom_font),
        "font_face" => Value::String(values.font_face.clone()),
        "font_size" => Value::String(values.font_size.clone()),
        "compact_mode" => Value::Bool(values.compact_mode),
        "full_path_in_window_header" => Value::Bool(values.full_path_in_window_header),
        "project_colors_in_main_toolbar" => Value::Bool(values.project_colors_in_main_toolbar),
        "keep_popups_open_for_toggles" => Value::Bool(values.keep_popups_open_for_toggles),
        "main_menu_display_mode" => Value::String(values.main_menu_display_mode.clone()),
        "dnd_with_alt_only" => Value::Bool(values.dnd_with_alt_only),
        "smooth_scrolling" => Value::Bool(values.smooth_scrolling),
        "mnemonics_in_controls" => Value::Bool(values.mnemonics_in_controls),
        "mnemonics_in_menu" => Value::Bool(values.mnemonics_in_menu),
        "display_icons_in_menu_items" => Value::Bool(values.display_icons_in_menu_items),
        "show_tree_indent_guides" => Value::Bool(values.show_tree_indent_guides),
        "compact_tree_indents" => Value::Bool(values.compact_tree_indents),
        "expand_nodes_with_single_click" => Value::Bool(values.expand_nodes_with_single_click),
        "show_tool_window_bars" => Value::Bool(values.show_tool_window_bars),
        "show_tool_window_names" => Value::Bool(values.show_tool_window_names),
        "left_horizontal_split" => Value::Bool(values.left_horizontal_split),
        "right_horizontal_split" => Value::Bool(values.right_horizontal_split),
        "widescreen_tool_window_layout" => Value::Bool(values.widescreen_tool_window_layout),
        "remember_size_for_each_tool_window" => {
            Value::Bool(values.remember_size_for_each_tool_window)
        }
        "show_tool_window_numbers" => Value::Bool(values.show_tool_window_numbers),
        "presentation_mode_scale" => Value::String(values.presentation_mode_scale.clone()),
        "ide_antialiasing" => Value::String(values.ide_antialiasing.clone()),
        "editor_antialiasing" => Value::String(values.editor_antialiasing.clone()),
        "background_image_path" => Value::String(values.background_image_path.clone()),
        _ => Value::Null,
    }
}

/// 外观页草稿状态机（挂在 `IdeaSettingsPages`）。
pub(super) struct AppearanceUiState {
    current: AppearanceValues,
    baseline: AppearanceValues,
    open_combo: Option<&'static str>,
    background_dialog_open: bool,
    background_input: Option<Entity<InputState>>,
}

impl AppearanceUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        current_theme_name: String,
    ) -> Self {
        register_schema(settings);
        let mut baseline = AppearanceValues {
            theme: current_theme_name,
            ..AppearanceValues::default()
        };
        if let Some(application) = application {
            let saved = keyide_ui::api::design::appearance::current_settings(application);
            if let Some(theme) = saved.theme {
                baseline.theme = theme;
            }
            baseline.syntax_theme = saved.syntax_theme;
        }
        if let Some(settings) = settings {
            for (key, _, _) in raw_definitions() {
                if let Ok(value) = settings.get_raw(&storage_key(key)) {
                    apply_raw(&mut baseline, key, &value);
                }
            }
        }
        let background_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("图像文件路径")
                .default_value(SharedString::from(baseline.background_image_path.clone()))
        });
        Self {
            current: baseline.clone(),
            baseline,
            open_combo: None,
            background_dialog_open: false,
            background_input: Some(background_input),
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub(super) fn background_input_for_settings(&self) -> Option<Entity<InputState>> {
        self.background_input.clone()
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut out = Vec::new();
        for (key, _, _) in raw_definitions() {
            if raw_value_of(&self.current, key) != raw_value_of(&self.baseline, key) {
                out.push((
                    storage_key(key),
                    SettingScope::Application,
                    raw_value_of(&self.current, key),
                ));
            }
        }
        out
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline = self.current.clone();
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        application: Option<&Application>,
        current_theme_name: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut next = AppearanceValues {
            theme: current_theme_name,
            ..AppearanceValues::default()
        };
        if let Some(application) = application {
            let saved = keyide_ui::api::design::appearance::current_settings(application);
            if let Some(theme) = saved.theme {
                next.theme = theme;
            }
            next.syntax_theme = saved.syntax_theme;
        }
        if let Some(settings) = settings {
            for (key, _, _) in raw_definitions() {
                if let Ok(value) = settings.get_raw(&storage_key(key)) {
                    apply_raw(&mut next, key, &value);
                }
            }
        }
        if let Some(input) = &self.background_input {
            input.update(cx, |input, cx| {
                input.set_value(next.background_image_path.clone(), window, cx)
            });
        }
        self.current = next.clone();
        self.baseline = next;
        self.open_combo = None;
        self.background_dialog_open = false;
    }

    fn set_bool(&mut self, key: &str, value: bool) {
        let raw = Value::Bool(value);
        apply_raw(&mut self.current, key, &raw);
    }

    fn text(&mut self, key: &str, value: impl Into<String>) {
        let raw = Value::String(value.into());
        apply_raw(&mut self.current, key, &raw);
    }
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for (key, kind, default) in raw_definitions() {
        let validator = match kind {
            RawKind::Bool => {
                (|value: &Value| {
                    if value.is_boolean() {
                        Ok(())
                    } else {
                        Err("需要布尔值".to_string())
                    }
                }) as fn(&Value) -> Result<(), String>
            }
            RawKind::Text => {
                (|value: &Value| {
                    if value.is_string() {
                        Ok(())
                    } else {
                        Err("需要字符串".to_string())
                    }
                }) as fn(&Value) -> Result<(), String>
            }
        };
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            validator,
        );
    }
}

fn theme_display(name: &str) -> &str {
    match name {
        THEME_DARK => "Islands Dark",
        THEME_LIGHT => "Islands Light",
        other => other,
    }
}

fn menu_mode_key(mode: &str) -> &'static str {
    match mode {
        MENU_MERGED => MENU_MERGED,
        MENU_SEPARATE => MENU_SEPARATE,
        _ => MENU_UNDER_HAMBURGER,
    }
}

fn menu_mode_label(mode: &str) -> &'static str {
    match mode {
        MENU_MERGED => "与主工具栏合并",
        MENU_SEPARATE => "显示在主工具栏上方",
        _ => "隐藏在汉堡按钮下方",
    }
}

fn aa_key(value: &str) -> &'static str {
    match value {
        AA_SUBPIXEL => AA_SUBPIXEL,
        AA_OFF => AA_OFF,
        _ => AA_GREYSCALE,
    }
}

fn aa_label(value: &str) -> &'static str {
    match value {
        AA_SUBPIXEL => "子像素",
        AA_OFF => "无抗锯齿",
        _ => "灰度",
    }
}

struct ComboItem {
    id: String,
    label: String,
    selected: bool,
    value: String,
}

fn dropdown(
    s: &Settings,
    width: f32,
    items: Vec<ComboItem>,
    combo_key: &'static str,
    on_pick: impl Fn(&ClickEvent, String, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let mut menu = div()
        .id(SharedString::from(format!(
            "settings-appearance-menu-{combo_key}"
        )))
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(29.))
        .w(px(width))
        .rounded(px(4.))
        .border_1()
        .border_color(s.menu_border)
        .bg(s.menu_bg)
        .p(px(4.))
        .flex()
        .flex_col()
        .occlude();
    for item in items {
        let on_pick = on_pick.clone();
        let value = item.value.clone();
        menu = menu.child(
            div()
                .id(SharedString::from(item.id))
                .aria_label(item.label.clone())
                .test_support()
                .h(px(24.))
                .w_full()
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(2.))
                .text_size(px(13.))
                .text_color(s.text)
                .cursor_pointer()
                .when(item.selected, |this| this.bg(s.row_selected_bg))
                .when(!item.selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
                .on_click(
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_pick(event, value.clone(), window, cx);
                    },
                )
                .child(item.label),
        );
    }
    menu.into_any_element()
}

impl IdeaSettingsPages {
    fn appearance_toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        let current = match key {
            "sync_with_os" => self.appearance_ui.current.sync_with_os,
            "different_tool_window_background" => {
                self.appearance_ui.current.different_tool_window_background
            }
            "use_custom_font" => self.appearance_ui.current.use_custom_font,
            "compact_mode" => self.appearance_ui.current.compact_mode,
            "full_path_in_window_header" => self.appearance_ui.current.full_path_in_window_header,
            "project_colors_in_main_toolbar" => {
                self.appearance_ui.current.project_colors_in_main_toolbar
            }
            "keep_popups_open_for_toggles" => {
                self.appearance_ui.current.keep_popups_open_for_toggles
            }
            "dnd_with_alt_only" => self.appearance_ui.current.dnd_with_alt_only,
            "smooth_scrolling" => self.appearance_ui.current.smooth_scrolling,
            "mnemonics_in_controls" => self.appearance_ui.current.mnemonics_in_controls,
            "mnemonics_in_menu" => self.appearance_ui.current.mnemonics_in_menu,
            "display_icons_in_menu_items" => self.appearance_ui.current.display_icons_in_menu_items,
            "show_tree_indent_guides" => self.appearance_ui.current.show_tree_indent_guides,
            "compact_tree_indents" => self.appearance_ui.current.compact_tree_indents,
            "expand_nodes_with_single_click" => {
                self.appearance_ui.current.expand_nodes_with_single_click
            }
            "show_tool_window_bars" => self.appearance_ui.current.show_tool_window_bars,
            "show_tool_window_names" => self.appearance_ui.current.show_tool_window_names,
            "left_horizontal_split" => self.appearance_ui.current.left_horizontal_split,
            "right_horizontal_split" => self.appearance_ui.current.right_horizontal_split,
            "widescreen_tool_window_layout" => {
                self.appearance_ui.current.widescreen_tool_window_layout
            }
            "remember_size_for_each_tool_window" => {
                self.appearance_ui
                    .current
                    .remember_size_for_each_tool_window
            }
            "show_tool_window_numbers" => self.appearance_ui.current.show_tool_window_numbers,
            _ => return,
        };
        self.appearance_ui.set_bool(key, !current);
        cx.notify();
    }

    fn appearance_open_combo(&mut self, combo: &'static str, cx: &mut Context<Self>) {
        let next = if self.appearance_ui.open_combo == Some(combo) {
            None
        } else {
            Some(combo)
        };
        self.appearance_ui.open_combo = next;
        cx.notify();
    }

    fn appearance_pick(&mut self, combo: &'static str, value: String, cx: &mut Context<Self>) {
        self.appearance_ui.open_combo = None;
        match combo {
            "theme" => self.appearance_ui.current.theme = value,
            "syntax" => {
                self.appearance_ui.current.syntax_theme =
                    if value == "follow" { None } else { Some(value) }
            }
            "font_face" => self.appearance_ui.current.font_face = value,
            "font_size" => self.appearance_ui.current.font_size = value,
            "main_menu" => self.appearance_ui.current.main_menu_display_mode = value,
            "pres_scale" => self.appearance_ui.current.presentation_mode_scale = value,
            "ide_aa" => self.appearance_ui.current.ide_antialiasing = value,
            "editor_aa" => self.appearance_ui.current.editor_antialiasing = value,
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn appearance_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        let current_theme = crate::theme::theme(cx).name.clone();
        let application = self.application.clone();
        self.appearance_ui.reload(
            settings.as_ref(),
            application.as_ref(),
            current_theme,
            window,
            cx,
        );
        cx.notify();
    }

    pub(super) fn appearance_apply_theme(
        &mut self,
        application: &Application,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let values = self.appearance_ui.current.clone();
        let baseline = self.appearance_ui.baseline.clone();
        if values.theme != baseline.theme {
            keyide_ui::api::design::appearance::set_theme(application, &values.theme, cx)?;
        }
        if values.syntax_theme != baseline.syntax_theme {
            keyide_ui::api::design::appearance::set_syntax_theme(
                application,
                values.syntax_theme.as_deref(),
                cx,
            )?;
        }
        self.appearance_ui.mark_saved();
        Ok(())
    }

    pub(super) fn appearance_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let Some(application) = keyide_ui::api::host::host_application(cx) else {
            return div()
                .id("settings-appearance-missing")
                .test_support()
                .text_size(px(13.))
                .text_color(s.text)
                .child("没有应用内核，无法读取外观设置")
                .into_any_element();
        };
        let _ = application;
        let themes = keyide_ui::api::design::appearance::available_themes(cx);
        let values = &self.appearance_ui.current;
        let sync_os = values.sync_with_os;
        let theme_enabled = !sync_os;
        let syntax_enabled = !sync_os;
        let weak = cx.weak_entity();

        // ---------- 行 1：主题 + 同步系统 + 齿轮 ----------
        let theme_items: Vec<ComboItem> = themes
            .iter()
            .map(|(name, _)| ComboItem {
                id: format!("settings-appearance-theme-{}", slug(name)),
                label: theme_display(name).to_string(),
                selected: *name == values.theme,
                value: name.clone(),
            })
            .collect();
        let weak_theme_pick = weak.clone();
        let theme_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ = weak_theme_pick.update(cx, |this, cx| this.appearance_pick("theme", value, cx));
        };
        let theme_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-theme-combo",
                theme_display(&values.theme),
                None,
                180.,
                theme_enabled,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| this.appearance_open_combo("theme", cx)),
            ))
            .when(
                self.appearance_ui.open_combo == Some("theme") && theme_enabled,
                |this| this.child(dropdown(s, 180., theme_items, "theme", theme_pick)),
            );
        let weak_sync = weak.clone();
        let sync_row = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .child(controls::checkbox_row(
                "settings-appearance-sync-os",
                "与操作系统同步",
                sync_os,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ =
                        weak_sync.update(cx, |this, cx| this.appearance_toggle("sync_with_os", cx));
                },
            ))
            .child(controls::gear_button(
                "settings-appearance-theme-settings",
                theme_enabled,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.view_message("主题设置由当前主题包提供", cx)
                }),
            ));
        let row1 = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(
                div()
                    .w(px(41.))
                    .flex_none()
                    .child(controls::label("主题:", s)),
            )
            .child(div().w(px(7.)).flex_none())
            .child(theme_combo)
            .child(div().w(px(16.)).flex_none())
            .child(sync_row);

        // ---------- 行 2：编辑器配色方案 ----------
        let syntax_items = {
            let mut items = vec![ComboItem {
                id: "settings-appearance-syntax-follow".to_string(),
                label: "主题默认".to_string(),
                selected: values.syntax_theme.is_none(),
                value: "follow".to_string(),
            }];
            for (name, _) in &themes {
                items.push(ComboItem {
                    id: format!("settings-appearance-syntax-{}", slug(name)),
                    label: theme_display(name).to_string(),
                    selected: values.syntax_theme.as_deref() == Some(name.as_str()),
                    value: name.clone(),
                });
            }
            items
        };
        let weak_syntax_pick = weak.clone();
        let syntax_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ =
                weak_syntax_pick.update(cx, |this, cx| this.appearance_pick("syntax", value, cx));
        };
        let syntax_display = values
            .syntax_theme
            .as_deref()
            .unwrap_or(&values.theme)
            .to_string();
        let syntax_suffix = if values.syntax_theme.is_none() {
            Some("主题默认".to_string())
        } else {
            None
        };
        let syntax_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-syntax-combo",
                theme_display(&syntax_display),
                syntax_suffix,
                194.,
                syntax_enabled,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| this.appearance_open_combo("syntax", cx)),
            ))
            .when(
                self.appearance_ui.open_combo == Some("syntax") && syntax_enabled,
                |this| this.child(dropdown(s, 194., syntax_items, "syntax", syntax_pick)),
            );
        let row2 = div()
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(24.))
            .pt(px(0.))
            .child(
                div()
                    .w(px(121.))
                    .flex_none()
                    .child(controls::label("编辑器配色方案:", s)),
            )
            .child(div().w(px(12.)).flex_none())
            .child(syntax_combo)
            .child(div().w(px(13.)).flex_none())
            .child(controls::gear_button(
                "settings-appearance-syntax-settings",
                syntax_enabled,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.view_message("配色方案详细设置位于 编辑器 › 配色方案", cx)
                }),
            ));

        // ---------- 行 3：不同工具窗口背景 + 说明 ----------
        let weak_bg = weak.clone();
        let row3 = div()
            .pl(px(24.))
            .flex()
            .flex_col()
            .child(controls::checkbox_row(
                "settings-appearance-different-toolwindow-background",
                "不同的工具窗口背景",
                values.different_tool_window_background,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_bg.update(cx, |this, cx| {
                        this.appearance_toggle("different_tool_window_background", cx)
                    });
                },
            ));

        // ---------- 行 4：自定义字体 + 字号 ----------
        let use_custom_font = values.use_custom_font;
        let weak_font = weak.clone();
        let font_checkbox = controls::checkbox_box(
            "settings-appearance-use-custom-font",
            use_custom_font,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_font.update(cx, |this, cx| this.appearance_toggle("use_custom_font", cx));
            },
        );
        let font_faces = [
            "Microsoft YaHei UI",
            "Segoe UI",
            "Consolas",
            "JetBrains Mono",
        ];
        let font_items: Vec<ComboItem> = font_faces
            .iter()
            .map(|name| ComboItem {
                id: format!("settings-appearance-font-face-{}", slug(name)),
                label: (*name).to_string(),
                selected: values.font_face == *name,
                value: (*name).to_string(),
            })
            .collect();
        let weak_font_pick = weak.clone();
        let font_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ =
                weak_font_pick.update(cx, |this, cx| this.appearance_pick("font_face", value, cx));
        };
        let font_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-font-face-combo",
                values.font_face.clone(),
                None,
                266.,
                use_custom_font,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.appearance_open_combo("font_face", cx)
                }),
            ))
            .when(
                self.appearance_ui.open_combo == Some("font_face") && use_custom_font,
                |this| this.child(dropdown(s, 266., font_items, "font_face", font_pick)),
            );
        let size_values = ["12", "13", "14", "16", "18", "20"];
        let size_items: Vec<ComboItem> = size_values
            .iter()
            .map(|size| ComboItem {
                id: format!("settings-appearance-font-size-{size}"),
                label: (*size).to_string(),
                selected: values.font_size == *size,
                value: (*size).to_string(),
            })
            .collect();
        let weak_size_pick = weak.clone();
        let size_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ =
                weak_size_pick.update(cx, |this, cx| this.appearance_pick("font_size", value, cx));
        };
        let size_combo = div()
            .relative()
            .child(split_combo(
                "settings-appearance-font-size-combo",
                &values.font_size,
                86.,
                use_custom_font,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.appearance_open_combo("font_size", cx)
                }),
            ))
            .when(
                self.appearance_ui.open_combo == Some("font_size") && use_custom_font,
                |this| this.child(dropdown(s, 86., size_items, "font_size", size_pick)),
            );
        let row4 = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(font_checkbox)
            .child(div().w(px(8.)).flex_none())
            .child(
                div()
                    .w(px(104.))
                    .flex_none()
                    .child(controls::label("使用自定义字体:", s)),
            )
            .child(font_combo)
            .child(div().w(px(16.)).flex_none())
            .child(
                div()
                    .w(px(32.))
                    .flex_none()
                    .child(controls::label("大小:", s)),
            )
            .child(size_combo);

        // ---------- UI 选项分组 ----------
        let checkbox = |id: &'static str, key: &'static str, label: &'static str, checked: bool| {
            let weak = weak.clone();
            controls::checkbox_row(id, label, checked, true, s, move |_: &ClickEvent, _, cx| {
                let _ = weak.update(cx, |this, cx| this.appearance_toggle(key, cx));
            })
        };
        let left_column = div()
            .w(px(315.))
            .flex_none()
            .flex()
            .flex_col()
            .child(checkbox(
                "settings-appearance-compact-mode",
                "compact_mode",
                "紧凑模式",
                values.compact_mode,
            ))
            .child(div().mt(px(9.)).pl(px(24.)).child(controls::secondary_text(
                "settings-appearance-compact-mode-desc",
                "UI 元素占用更少的屏幕空间",
                s,
            )))
            .child(div().mt(px(12.)).child(checkbox(
                "settings-appearance-full-path-in-window-header",
                "full_path_in_window_header",
                "始终在窗口标题中显示完整路径",
                values.full_path_in_window_header,
            )))
            .child(div().mt(px(13.)).child(checkbox(
                "settings-appearance-project-colors",
                "project_colors_in_main_toolbar",
                "在主工具栏中使用项目颜色",
                values.project_colors_in_main_toolbar,
            )))
            .child(
                div()
                    .mt(px(10.))
                    .pl(px(24.))
                    .h(px(45.))
                    .child(controls::secondary_text(
                        "settings-appearance-project-colors-desc",
                        "使用不同的工具栏颜色一目了然地区分项目。",
                        s,
                    )),
            )
            .child(div().mt(px(11.)).child(checkbox(
                "settings-appearance-keep-popups-open",
                "keep_popups_open_for_toggles",
                "切换条目时保持弹出窗口打开",
                values.keep_popups_open_for_toggles,
            )));
        let right_column = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(checkbox(
                "settings-appearance-dnd-with-alt",
                "dnd_with_alt_only",
                "仅按下 Alt 时拖放",
                values.dnd_with_alt_only,
            ))
            .child(
                div().mt(px(13.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(checkbox(
                            "settings-appearance-smooth-scrolling",
                            "smooth_scrolling",
                            "平滑滚动",
                            values.smooth_scrolling,
                        ))
                        .child(help_circle(s)),
                ),
            )
            .child(div().mt(px(13.)).child(checkbox(
                "settings-appearance-mnemonics-controls",
                "mnemonics_in_controls",
                "在控件中启用助记键",
                values.mnemonics_in_controls,
            )))
            .child(div().mt(px(13.)).child(checkbox(
                "settings-appearance-mnemonics-menu",
                "mnemonics_in_menu",
                "在菜单中启用助记键",
                values.mnemonics_in_menu,
            )))
            .child(div().mt(px(13.)).child(checkbox(
                "settings-appearance-display-icons-in-menu-items",
                "display_icons_in_menu_items",
                "在菜单项显示图标",
                values.display_icons_in_menu_items,
            )));
        let columns = div()
            .flex()
            .items_start()
            .pl(px(24.))
            .child(left_column)
            .child(right_column);

        // ---------- 主菜单 ----------
        let menu_items = vec![
            ComboItem {
                id: "settings-appearance-main-menu-under-hamburger".to_string(),
                label: "隐藏在汉堡按钮下方".to_string(),
                selected: values.main_menu_display_mode == MENU_UNDER_HAMBURGER,
                value: MENU_UNDER_HAMBURGER.to_string(),
            },
            ComboItem {
                id: "settings-appearance-main-menu-merged".to_string(),
                label: "与主工具栏合并".to_string(),
                selected: values.main_menu_display_mode == MENU_MERGED,
                value: MENU_MERGED.to_string(),
            },
            ComboItem {
                id: "settings-appearance-main-menu-separate".to_string(),
                label: "显示在主工具栏上方".to_string(),
                selected: values.main_menu_display_mode == MENU_SEPARATE,
                value: MENU_SEPARATE.to_string(),
            },
        ];
        let weak_menu_pick = weak.clone();
        let menu_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ =
                weak_menu_pick.update(cx, |this, cx| this.appearance_pick("main_menu", value, cx));
        };
        let main_menu_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-main-menu-combo",
                menu_mode_label(menu_mode_key(&values.main_menu_display_mode)),
                None,
                221.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.appearance_open_combo("main_menu", cx)
                }),
            ))
            .when(self.appearance_ui.open_combo == Some("main_menu"), |this| {
                this.child(dropdown(s, 221., menu_items, "main_menu", menu_pick))
            });
        let main_menu_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(24.))
            .child(
                div()
                    .w(px(68.))
                    .flex_none()
                    .child(controls::label("主菜单:", s)),
            )
            .child(div().w(px(6.)).flex_none())
            .child(main_menu_combo);

        // ---------- 背景图像按钮 ----------
        let background_button = div().pl(px(24.)).child(controls::outline_button(
            "settings-appearance-background-image",
            "背景图像…",
            150.,
            true,
            s,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                let open = !this.appearance_ui.background_dialog_open;
                this.appearance_ui.background_dialog_open = open;
                cx.notify();
            }),
        ));

        // ---------- 下方分组：树视图 / 工具窗口 / 演示模式 / 抗锯齿 ----------
        let trees_section = div()
            .flex()
            .flex_col()
            .pt(px(30.))
            .child(controls::section_header("树视图", s))
            .child(
                div()
                    .flex()
                    .gap(px(160.))
                    .pl(px(24.))
                    .pt(px(14.))
                    .child(checkbox(
                        "settings-appearance-show-tree-indent-guides",
                        "show_tree_indent_guides",
                        "显示缩进参考线",
                        values.show_tree_indent_guides,
                    ))
                    .child(checkbox(
                        "settings-appearance-compact-tree-indents",
                        "compact_tree_indents",
                        "使用较小的缩进",
                        values.compact_tree_indents,
                    )),
            )
            .child(div().pl(px(24.)).pt(px(12.)).child(checkbox(
                "settings-appearance-expand-with-single-click",
                "expand_nodes_with_single_click",
                "单击展开节点",
                values.expand_nodes_with_single_click,
            )))
            .child(div().pl(px(48.)).pt(px(4.)).child(controls::secondary_text(
                "settings-appearance-expand-with-single-click-desc",
                "某些树可能会忽略此设置",
                s,
            )));

        let window_section = div()
            .flex()
            .flex_col()
            .pt(px(14.))
            .child(controls::section_header("工具窗口", s))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(40.))
                    .pl(px(24.))
                    .pt(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(checkbox(
                                "settings-appearance-show-tool-window-bars",
                                "show_tool_window_bars",
                                "显示工具窗口栏",
                                values.show_tool_window_bars,
                            ))
                            .child(checkbox(
                                "settings-appearance-show-tool-window-names",
                                "show_tool_window_names",
                                "显示工具窗口名称",
                                values.show_tool_window_names,
                            ))
                            .child(checkbox(
                                "settings-appearance-left-horizontal-split",
                                "left_horizontal_split",
                                "左侧并排布局",
                                values.left_horizontal_split,
                            ))
                            .child(checkbox(
                                "settings-appearance-right-horizontal-split",
                                "right_horizontal_split",
                                "右侧并排布局",
                                values.right_horizontal_split,
                            ))
                            .child(checkbox(
                                "settings-appearance-widescreen-tool-window-layout",
                                "widescreen_tool_window_layout",
                                "宽屏工具窗口布局",
                                values.widescreen_tool_window_layout,
                            ))
                            .child(controls::secondary_text(
                                "settings-appearance-widescreen-layout-desc",
                                "通过限制水平工具窗口的宽度，使垂直工具窗口的高度最大化",
                                s,
                            ))
                            .child(checkbox(
                                "settings-appearance-remember-size-for-each-tool-window",
                                "remember_size_for_each_tool_window",
                                "记住每个工具窗口的大小",
                                values.remember_size_for_each_tool_window,
                            ))
                            .child(checkbox(
                                "settings-appearance-show-tool-window-numbers",
                                "show_tool_window_numbers",
                                "显示工具窗口编号",
                                values.show_tool_window_numbers,
                            )),
                    )
                    .child(tool_window_preview(s, values)),
            );

        let pres_values = ["100%", "125%", "150%", "175%", "200%"];
        let pres_items: Vec<ComboItem> = pres_values
            .iter()
            .map(|value| ComboItem {
                id: format!("settings-appearance-pres-scale-{}", slug(value)),
                label: (*value).to_string(),
                selected: values.presentation_mode_scale == *value,
                value: (*value).to_string(),
            })
            .collect();
        let weak_pres_pick = weak.clone();
        let pres_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ =
                weak_pres_pick.update(cx, |this, cx| this.appearance_pick("pres_scale", value, cx));
        };
        let pres_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-presentation-scale-combo",
                values.presentation_mode_scale.clone(),
                None,
                120.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.appearance_open_combo("pres_scale", cx)
                }),
            ))
            .when(
                self.appearance_ui.open_combo == Some("pres_scale"),
                |this| this.child(dropdown(s, 120., pres_items, "pres_scale", pres_pick)),
            );
        let presentation_section = div()
            .flex()
            .flex_col()
            .pt(px(10.))
            .child(controls::section_header("演示模式", s))
            .child(
                div()
                    .flex()
                    .items_center()
                    .pl(px(24.))
                    .pt(px(10.))
                    .child(
                        div()
                            .w(px(56.))
                            .flex_none()
                            .child(controls::label("缩放:", s)),
                    )
                    .child(pres_combo),
            );

        let aa_values = [AA_SUBPIXEL, AA_GREYSCALE, AA_OFF];
        let aa_items = |field: &'static str, current: &str| -> Vec<ComboItem> {
            aa_values
                .iter()
                .map(|value| ComboItem {
                    id: format!("settings-appearance-{field}-aa-{}", slug(value)),
                    label: aa_label(value).to_string(),
                    selected: aa_key(current) == *value,
                    value: (*value).to_string(),
                })
                .collect()
        };
        let weak_ide_pick = weak.clone();
        let ide_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ = weak_ide_pick.update(cx, |this, cx| this.appearance_pick("ide_aa", value, cx));
        };
        let weak_editor_pick = weak.clone();
        let editor_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ = weak_editor_pick
                .update(cx, |this, cx| this.appearance_pick("editor_aa", value, cx));
        };
        let ide_aa_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-ide-aa-combo",
                aa_label(aa_key(&values.ide_antialiasing)),
                None,
                150.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| this.appearance_open_combo("ide_aa", cx)),
            ))
            .when(self.appearance_ui.open_combo == Some("ide_aa"), |this| {
                this.child(dropdown(
                    s,
                    150.,
                    aa_items("ide", &values.ide_antialiasing),
                    "ide_aa",
                    ide_pick,
                ))
            });
        let editor_aa_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-appearance-editor-aa-combo",
                aa_label(aa_key(&values.editor_antialiasing)),
                None,
                150.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.appearance_open_combo("editor_aa", cx)
                }),
            ))
            .when(self.appearance_ui.open_combo == Some("editor_aa"), |this| {
                this.child(dropdown(
                    s,
                    150.,
                    aa_items("editor", &values.editor_antialiasing),
                    "editor_aa",
                    editor_pick,
                ))
            });
        let antialiasing_section = div()
            .flex()
            .flex_col()
            .pt(px(10.))
            .child(controls::section_header("抗锯齿", s))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(32.))
                    .pl(px(24.))
                    .pt(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(controls::label("IDE:", s))
                            .child(ide_aa_combo),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(controls::label("编辑器:", s))
                            .child(editor_aa_combo),
                    ),
            );

        let background_dialog = self.appearance_ui.background_dialog_open.then(|| {
            let input = self
                .appearance_ui
                .background_input
                .as_ref()
                .map(|input| {
                    keyide_ui::api::kit::component::input::Input::new(input)
                        .w_full()
                        .h(px(28.))
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .text_size(px(13.))
                        .rounded(px(4.))
                        .into_any_element()
                })
                .unwrap_or_else(|| div().into_any_element());
            div()
                .id("settings-appearance-background-dialog")
                .test_support()
                .absolute()
                .top(px(40.))
                .left(px(150.))
                .w(px(360.))
                .p(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .occlude()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(controls::label("背景图像文件路径", s))
                .child(input)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-appearance-background-cancel",
                            "取消",
                            64.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.appearance_ui.background_dialog_open = false;
                                let baseline =
                                    this.appearance_ui.baseline.background_image_path.clone();
                                if let Some(input) = &this.appearance_ui.background_input {
                                    input.update(cx, |input, cx| {
                                        input.set_value(baseline.clone(), window, cx)
                                    });
                                }
                                cx.notify();
                            }),
                        ))
                        .child(controls::outline_button(
                            "settings-appearance-background-apply",
                            "确定",
                            64.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                let path = this
                                    .appearance_ui
                                    .background_input
                                    .as_ref()
                                    .map(|input| input.read(cx).value().to_string())
                                    .unwrap_or_default();
                                this.appearance_ui.text("background_image_path", path);
                                this.appearance_ui.background_dialog_open = false;
                                cx.notify();
                            }),
                        )),
                )
        });

        let mut page = div()
            .id("settings-appearance-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(640.))
            .pb(px(28.))
            .child(row1)
            .child(div().pt(px(9.)).child(row2))
            .child(div().pt(px(17.)).child(row3))
            .child(
                div()
                    .pl(px(48.))
                    .pt(px(9.))
                    .h(px(35.))
                    .child(controls::secondary_text(
                        "settings-appearance-different-toolwindow-background-desc",
                        "在深色主题中使用较浅的颜色，在浅色主题中使用较深的颜色作为背景",
                        s,
                    )),
            )
            .child(div().pt(px(24.)).child(row4))
            .child(
                div()
                    .pt(px(32.))
                    .child(controls::section_header("UI 选项", s)),
            )
            .child(div().pt(px(9.)).child(columns))
            .child(div().pt(px(21.)).child(main_menu_row))
            .child(div().pt(px(20.)).child(background_button));
        if let Some(dialog) = background_dialog {
            page = page.child(dialog);
        }
        page.child(trees_section)
            .child(window_section)
            .child(presentation_section)
            .child(antialiasing_section)
            .into_any_element()
    }

    pub(super) fn view_message(&mut self, message: &str, cx: &mut Context<Self>) {
        let _ = self.view.update(cx, |view, cx| {
            view.set_message(Some(message.to_string()), false);
            cx.notify();
        });
        cx.notify();
    }
}

impl IdeaSettingsPages {
    /// 测试/宿主检查用：外观草稿当前值（主题、菜单模式等）。
    pub fn appearance_value(&self, key: &str) -> Option<String> {
        let v = &self.appearance_ui.current;
        Some(match key {
            "theme" => v.theme.clone(),
            "syntax_theme" => v.syntax_theme.clone().unwrap_or_default(),
            "sync_with_os" => v.sync_with_os.to_string(),
            "different_tool_window_background" => v.different_tool_window_background.to_string(),
            "use_custom_font" => v.use_custom_font.to_string(),
            "font_face" => v.font_face.clone(),
            "font_size" => v.font_size.clone(),
            "compact_mode" => v.compact_mode.to_string(),
            "full_path_in_window_header" => v.full_path_in_window_header.to_string(),
            "project_colors_in_main_toolbar" => v.project_colors_in_main_toolbar.to_string(),
            "keep_popups_open_for_toggles" => v.keep_popups_open_for_toggles.to_string(),
            "main_menu_display_mode" => v.main_menu_display_mode.clone(),
            "dnd_with_alt_only" => v.dnd_with_alt_only.to_string(),
            "smooth_scrolling" => v.smooth_scrolling.to_string(),
            "mnemonics_in_controls" => v.mnemonics_in_controls.to_string(),
            "mnemonics_in_menu" => v.mnemonics_in_menu.to_string(),
            "display_icons_in_menu_items" => v.display_icons_in_menu_items.to_string(),
            "background_image_path" => v.background_image_path.clone(),
            _ => return None,
        })
    }

    pub fn appearance_is_dirty(&self) -> bool {
        self.appearance_ui.is_dirty()
    }
}

fn split_combo(
    id: &'static str,
    text: &str,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let border = if enabled {
        s.input_border
    } else {
        s.menu_border
    };
    let fg = if enabled { s.text } else { s.text_disabled };
    div()
        .id(id)
        .aria_label(text.to_string())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .when(enabled, |this| this.bg(s.menu_bg).cursor_pointer())
        .when(enabled, |this| this.on_click(on_click))
        .child(
            div()
                .w(px(57.))
                .h_full()
                .flex()
                .items_center()
                .pl(px(11.))
                .text_size(px(13.))
                .text_color(fg)
                .child(text.to_string()),
        )
        .child(div().w(px(1.)).h_full().bg(border))
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    keyide_ui::api::kit::component::Icon::new(
                        keyide_ui::api::kit::component::IconName::ChevronDown,
                    )
                    .size(px(12.))
                    .text_color(if enabled {
                        s.text_secondary
                    } else {
                        s.text_disabled
                    }),
                ),
        )
        .into_any_element()
}

fn help_circle(s: &Settings) -> AnyElement {
    div()
        .size(px(12.))
        .rounded_full()
        .border_1()
        .border_color(s.text_secondary)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(9.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(s.text_secondary)
        .line_height(px(10.))
        .child("?")
        .into_any_element()
}

fn tool_window_preview(s: &Settings, values: &AppearanceValues) -> AnyElement {
    let side = if values.show_tool_window_bars {
        12.
    } else {
        0.
    };
    let split = values.left_horizontal_split || values.right_horizontal_split;
    let mut frame = div()
        .w(px(180.))
        .h(px(36.))
        .rounded(px(4.))
        .border_1()
        .border_color(s.menu_border)
        .bg(s.content_bg)
        .flex();
    if values.show_tool_window_bars && !split {
        frame = frame.child(
            div()
                .w(px(side))
                .h_full()
                .bg(s.menu_bg)
                .border_r_1()
                .border_color(s.menu_border),
        );
    }
    let editor = div()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .when(values.left_horizontal_split, |this| {
            this.child(div().h(px(28.)).w_full().bg(s.menu_bg))
        })
        .child(div().flex_1().w_full());
    frame = frame.child(editor);
    if values.show_tool_window_bars && !split {
        frame = frame.child(
            div()
                .w(px(side))
                .h_full()
                .bg(s.menu_bg)
                .border_l_1()
                .border_color(s.menu_border),
        );
    }
    let _ = values.widescreen_tool_window_layout;
    let mut boxed = div().flex().flex_col().gap(px(6.));
    if values.show_tool_window_names {
        boxed = boxed.child(
            div()
                .text_size(px(11.))
                .text_color(s.text_secondary)
                .child("预览"),
        );
    }
    if values.show_tool_window_numbers {
        boxed = boxed.child(
            div()
                .text_size(px(11.))
                .text_color(s.text_secondary)
                .child("1 · 2 · 3"),
        );
    }
    boxed.child(frame).into_any_element()
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}
