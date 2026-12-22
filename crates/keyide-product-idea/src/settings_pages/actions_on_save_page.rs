//! 设置窗口「保存时的操作」页（`tools.actions-on-save`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格依据 `.scratch/specs/tools-actions-on-save.md`（本机 IDEA Community 2027.1 /
//! `_ref/intellij-community` 的 `ActionsOnSaveConfigurable.java`、`ActionOnSaveColumnInfo.kt`、
//! `ActivatedOnColumnInfo.kt`、`FormatOnSaveActionInfoProvider` / `BuildOnSaveInfoProvider` /
//! `CopyrightOnSaveInfoProvider` 与本机 `localization-zh.jar` 精确中文文案）：
//! - 整页为无说明文字的 `Action` / `Activated On` 双列表格（6 行等行高 52，表头 25 =
//!   24 内容 + 1px 底线，右列 162px 锚定页右缘，左列吃剩余 432px）与底部
//!   `配置自动保存选项…` 链接（表底 + 4px，行盒 y=523）；无标题/说明/工具栏/行选中/网格线；
//! - 6 行由真实 provider/选项生成：Reformat code / Optimize imports / Rearrange code /
//!   Run code cleanup / Build project / Update copyright notice（第 6 行当前无版权配置时
//!   按源码 `isSaveActionApplicable() == hasAnyCopyrights() == false` 渲染为无复选框的缩进
//!   标签 + `未配置版权`，与参考截图一致）；
//! - 行 1/2 文件类型下拉使用真实 `FileTypeRegistry`（全部注册文件类型，按名称忽略大小写排序，
//!   过滤 `unknown`/空名；keyide 无 `FormattingModelBuilder`/`ImportOptimizer` 扩展，未按格式化
//!   能力过滤），弹层根 `所有文件类型` + 真实类型复选框；链接文字按源码 4 分支
//!   （`所有文件类型` / `选择文件类型` / `文件: {name}` / `文件: {name}，其他 {n} 个`），
//!   勾选且根未选/无选中项时显示 warning 注释 `未选择文件类型`；
//! - 行 4 代码清理 profile 下拉真实数据源为空（keyide 无 `InspectionProfileManager`），
//!   只列唯一真实项 `项目配置文件`（存储 null）；未知具名 profile 加载后保留在草稿并在显示时
//!   按源码 `getSelectedProfile` 回退为 `项目配置文件`，选择该项后 Apply 写回 null；
//! - 行 1/3/4/6 hover 时显示悬停链接（`配置作用域…` → `editor.code-style`、
//!   `配置检查…` → `editor.inspections`、`配置…` → `editor.copyright`）；行 3 `配置排列规则…`
//!   与行 5 `编译器设置…` 无真实目标/排列扩展，按规格不渲染假链接；
//! - 右列全部为禁用色标签 `任何保存`（行 5 `任何保存和 / 外部更改` 两行，行距 17px），
//!   不可交互。
//!
//! 持久化（Project 作用域，owner = `generic::STORAGE_PREFIX`，独立前缀
//! `idea.settings.tools-actions-on-save.*`，不与旧通用页 `idea.settings.tools.actions-on-save.*`
//! 冲突，均注册 raw schema 校验）：
//! - `reformat_options`：`{enabled, all_file_types, selected_file_types, format_only_changed_lines}`，
//!   默认 `{false, true, [], false}`；
//! - `optimize_imports_options`：`{enabled, all_file_types, selected_file_types}`，
//!   默认 `{false, true, []}`；
//! - `rearrange_code`：bool，默认 false；
//! - `code_cleanup_options`：`{enabled, profile: string|null}`，默认 `{false, null}`；
//! - `build_project`：bool，默认 false；
//! - `update_copyright`：bool，默认 false。
//!
//! 草稿与 baseline 分离：`is_dirty` 逐字段比较；`build_updates` 只返回变化键并写完整 JSON
//! 对象；`mark_saved` 以草稿更新 baseline 并闭合菜单；`reload`/放弃重读全部键并清空菜单/悬停。
//!
//! 未接线边界（登记而非占位/假按钮）：keyide 当前没有保存时操作执行引擎（格式化/优化/重排/
//! 清理/构建/版权更新均不执行，只持久化真实状态）；没有检查 profile 管理器（仅项目配置文件）；
//! 没有 `Rearranger` 扩展与编译器设置页（不渲染对应悬停链接）；没有版权配置服务
//! （`copyright_configured` 生产值恒 false，渲染路径保留 true 分支）；未接入真实 VCS 检测
//! （不显示 `整个文件/更改的行` 第二下拉，`format_only_changed_lines` 仅保留持久化字段）；
//! 底部链接跳转到真实存在的 `system-settings` 分组页（该页当前无自动保存选项控件）。
//!
//! 布局对照 `.scratch/idea-ref/settings/tools.actions-on-save.png`（参考图侧栏 x286、页内容
//! 565 宽；keyide 设置壳侧栏 255、页原点 (272,85)、页宽 596；右列 162 锚定右缘，左列随页面
//! 变宽扩展为 432；§4.4 换算坐标见下方常量与 `src/tests/settings/actions_on_save_tests.rs`）。

use std::collections::BTreeSet;

use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::Icon;
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, ClickEvent, Context, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.tools-actions-on-save";
const KEY_REFORMAT_OPTIONS: &str = "reformat_options";
const KEY_OPTIMIZE_IMPORTS_OPTIONS: &str = "optimize_imports_options";
const KEY_REARRANGE_CODE: &str = "rearrange_code";
const KEY_CODE_CLEANUP_OPTIONS: &str = "code_cleanup_options";
const KEY_BUILD_PROJECT: &str = "build_project";
const KEY_UPDATE_COPYRIGHT: &str = "update_copyright";

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const BOX_HEIGHT: f32 = 519.;
const HEADER_HEIGHT: f32 = 25.;
const HEADER_LINE_TOP: f32 = 24.;
const ROW_HEIGHT: f32 = 52.;
const ROW_COUNT: usize = 6;
const ROW_TOP: f32 = 26.;
const LEFT_COLUMN_WIDTH: f32 = 432.;
const RIGHT_COLUMN_WIDTH: f32 = 162.;
const COLUMN_DIVIDER_LEFT: f32 = 432.;
const HEADER_ACTION_LEFT: f32 = 8.;
const HEADER_ACTIVATED_LEFT: f32 = 440.;
const HEADER_TEXT_TOP: f32 = 4.;
const CHECKBOX_LEFT: f32 = 8.;
const CHECKBOX_TOP: f32 = 6.;
const TEXT_LEFT: f32 = 32.;
const LABEL_TOP: f32 = 6.;
const COMMENT_TOP: f32 = 29.;
const LINK_RIGHT_INSET: f32 = 9.;
const RIGHT_TEXT_LEFT: f32 = 8.;
const ACTIVATED_TOP: f32 = 6.;
const AUTOSAVE_LINK_TOP: f32 = 523.;

const ROW_REFORMAT: usize = 0;
const ROW_OPTIMIZE_IMPORTS: usize = 1;
const ROW_REARRANGE: usize = 2;
const ROW_CODE_CLEANUP: usize = 3;
const ROW_BUILD_PROJECT: usize = 4;
const ROW_COPYRIGHT: usize = 5;

const ROW_LABELS: [&str; ROW_COUNT] = [
    "重新设置代码格式", // actions.on.save.page.checkbox.reformat.code
    "优化 import",      // actions.on.save.page.checkbox.optimize.imports
    "重新排列代码",     // actions.on.save.page.checkbox.rearrange.code
    "运行代码清理",     // actions.on.save.page.checkbox.run.code.cleanup
    "构建项目",         // settings.actions.on.save.page.build.project.on.save.checkbox
    "更新版权声明",     // checkbox.update.copyright.notice
];

const COMMENT_CODE_CLEANUP: &str = "应用代码清理检查中的修正";
const COMMENT_BUILD_PROJECT: &str = "运行/调试时未触发";
const COMMENT_NO_COPYRIGHT: &str = "未配置版权";
const COMMENT_COPYRIGHT_CONFIGURED: &str = "更新版权文本、年份和其他属性";
const COMMENT_NO_FILE_TYPES: &str = "未选择文件类型";

const LABEL_ALL_FILE_TYPES: &str = "所有文件类型";
const LABEL_SELECT_FILE_TYPES: &str = "选择文件类型";
const LABEL_PROJECT_PROFILE: &str = "项目配置文件";

const LABEL_ANY_SAVE: &str = "任何保存";
const LABEL_ANY_SAVE_AND_EXTERNAL_CHANGE: &str = "任何保存和外部更改";
const LABEL_ANY_SAVE_LINE_1: &str = "任何保存和";
const LABEL_ANY_SAVE_LINE_2: &str = "外部更改";

const LABEL_AUTOSAVE_OPTIONS_LINK: &str = "配置自动保存选项…";
const LABEL_CONFIGURE_SCOPE_LINK: &str = "配置作用域…";
const LABEL_CONFIGURE_INSPECTIONS_LINK: &str = "配置检查…";
const LABEL_CONFIGURE_COPYRIGHT_LINK: &str = "配置…";

const HEADER_ACTION: &str = "操作";
const HEADER_ACTIVATED_ON: &str = "激活条件";

/// 下拉箭头：IDEA 新 UI `expui/general/chevronDown.svg`（16×16，path 同源，Apache-2.0），
/// 染色到 `#818594`（参考实测墨迹 8×6/7 落在 16×16 盒 x4.5..11.5）。
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M11.5 6.25L8 9.75L4.5 6.25" stroke="#000000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const LINK_CHEVRON_COLOR: u32 = 0x81_85_94;

/// 警告图标（源码 `AllIcons.General.Warning`；参考图无 warning 状态，按源码行为绘制简单
/// 三角矢量，黄色取自 IntelliJ Islands warning 色，不复制 JAR 资产）。
const WARNING_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7 1.5L13 12.5H1Z" fill="#000000"/><path d="M7 5.2V8.7M7 10.2V10.4" stroke="#191A1C" stroke-width="1.2" stroke-linecap="round"/></svg>"##;
const WARNING_ICON_COLOR: u32 = 0xE8_AD_59;

/// 复选框白勾（与 `controls::checkbox_box_state` 同源；弹层内整行可点时用非交互视觉）。
const CHECK_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.2 6.2L4.8 8.8L9.8 3.4" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileTypeRow {
    Reformat,
    OptimizeImports,
}

impl FileTypeRow {
    fn index(self) -> usize {
        match self {
            Self::Reformat => ROW_REFORMAT,
            Self::OptimizeImports => ROW_OPTIMIZE_IMPORTS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuState {
    FileTypes(FileTypeRow),
    CleanupProfile,
}

/// 文件类型相关行草稿（Reformat / Optimize imports 共用；对应源码 `FormatOnSaveOptionsBase.StateBase`）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileTypesOptions {
    enabled: bool,
    all_file_types: bool,
    selected_file_types: BTreeSet<String>,
}

impl FileTypesOptions {
    fn defaults() -> Self {
        Self {
            enabled: false,
            all_file_types: true,
            selected_file_types: BTreeSet::new(),
        }
    }
}

/// 代码清理行草稿（对应 `CodeCleanupOnSaveActionInfo`：开关 + profile 名/null）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct CodeCleanupOptions {
    enabled: bool,
    profile: Option<String>,
}

impl CodeCleanupOptions {
    fn defaults() -> Self {
        Self {
            enabled: false,
            profile: None,
        }
    }
}

fn raw_value(settings: Option<&SettingsService>, key: &str) -> Option<Value> {
    settings.and_then(|service| service.get_raw(&storage_key(key)).ok())
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    raw_value(settings, key)
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn parse_file_types_options(value: Option<&Value>) -> FileTypesOptions {
    let Some(object) = value.and_then(Value::as_object) else {
        return FileTypesOptions::defaults();
    };
    let enabled = object
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let all_file_types = object
        .get("all_file_types")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let selected_file_types = object
        .get("selected_file_types")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<BTreeSet<String>>()
        })
        .unwrap_or_default();
    FileTypesOptions {
        enabled,
        all_file_types,
        selected_file_types,
    }
}

fn load_reformat_options(settings: Option<&SettingsService>) -> (FileTypesOptions, bool) {
    let value = raw_value(settings, KEY_REFORMAT_OPTIONS);
    let options = parse_file_types_options(value.as_ref());
    let format_only_changed_lines = value
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|object| object.get("format_only_changed_lines"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (options, format_only_changed_lines)
}

fn load_optimize_imports_options(settings: Option<&SettingsService>) -> FileTypesOptions {
    let value = raw_value(settings, KEY_OPTIMIZE_IMPORTS_OPTIONS);
    parse_file_types_options(value.as_ref())
}

fn load_code_cleanup_options(settings: Option<&SettingsService>) -> CodeCleanupOptions {
    let value = raw_value(settings, KEY_CODE_CLEANUP_OPTIONS);
    let Some(object) = value.as_ref().and_then(Value::as_object) else {
        return CodeCleanupOptions::defaults();
    };
    let enabled = object
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let profile = match object.get("profile") {
        Some(Value::String(name)) if !name.is_empty() => Some(name.clone()),
        _ => None,
    };
    CodeCleanupOptions { enabled, profile }
}

fn validate_bool(value: &Value) -> Result<(), String> {
    if value.is_boolean() {
        Ok(())
    } else {
        Err("需要布尔值".to_string())
    }
}

fn validate_file_types_options(value: &Value, label: &str) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err(format!("{label}需要对象"));
    };
    for field in ["enabled", "all_file_types"] {
        match object.get(field) {
            None => {}
            Some(field_value) if field_value.is_boolean() => {}
            Some(_) => return Err(format!("{label}的 {field} 需要布尔值")),
        }
    }
    match object.get("selected_file_types") {
        None => {}
        Some(Value::Array(items)) if items.iter().all(Value::is_string) => {}
        Some(_) => return Err(format!("{label}的 selected_file_types 需要字符串数组")),
    }
    Ok(())
}

fn validate_reformat_options(value: &Value) -> Result<(), String> {
    validate_file_types_options(value, "重新设置代码格式选项")?;
    if let Some(field_value) = value
        .as_object()
        .and_then(|object| object.get("format_only_changed_lines"))
        && !field_value.is_boolean()
    {
        return Err("重新设置代码格式选项的 format_only_changed_lines 需要布尔值".to_string());
    }
    Ok(())
}

fn validate_optimize_imports_options(value: &Value) -> Result<(), String> {
    validate_file_types_options(value, "优化 import 选项")
}

fn validate_code_cleanup_options(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("代码清理选项需要对象".to_string());
    };
    match object.get("enabled") {
        None => {}
        Some(field_value) if field_value.is_boolean() => {}
        Some(_) => return Err("代码清理选项的 enabled 需要布尔值".to_string()),
    }
    match object.get("profile") {
        None | Some(Value::Null) => {}
        Some(field_value) if field_value.is_string() => {}
        Some(_) => return Err("代码清理选项的 profile 需要字符串或 null".to_string()),
    }
    Ok(())
}

fn default_reformat_options_value() -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(false));
    object.insert("all_file_types".to_string(), Value::Bool(true));
    object.insert("selected_file_types".to_string(), Value::Array(Vec::new()));
    object.insert("format_only_changed_lines".to_string(), Value::Bool(false));
    Value::Object(object)
}

fn default_optimize_imports_options_value() -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(false));
    object.insert("all_file_types".to_string(), Value::Bool(true));
    object.insert("selected_file_types".to_string(), Value::Array(Vec::new()));
    Value::Object(object)
}

fn default_code_cleanup_options_value() -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(false));
    object.insert("profile".to_string(), Value::Null);
    Value::Object(object)
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_REFORMAT_OPTIONS),
        owner,
        SettingScope::Project,
        default_reformat_options_value(),
        validate_reformat_options,
    );
    let _ = settings.register_raw(
        storage_key(KEY_OPTIMIZE_IMPORTS_OPTIONS),
        owner,
        SettingScope::Project,
        default_optimize_imports_options_value(),
        validate_optimize_imports_options,
    );
    for key in [KEY_REARRANGE_CODE, KEY_BUILD_PROJECT, KEY_UPDATE_COPYRIGHT] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Project,
            Value::Bool(false),
            validate_bool,
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_CODE_CLEANUP_OPTIONS),
        owner,
        SettingScope::Project,
        default_code_cleanup_options_value(),
        validate_code_cleanup_options,
    );
}

fn selected_file_types_value(selected: &BTreeSet<String>) -> Value {
    Value::Array(
        selected
            .iter()
            .cloned()
            .map(Value::String)
            .collect::<Vec<_>>(),
    )
}

fn reformat_options_value(options: &FileTypesOptions, format_only_changed_lines: bool) -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(options.enabled));
    object.insert(
        "all_file_types".to_string(),
        Value::Bool(options.all_file_types),
    );
    object.insert(
        "selected_file_types".to_string(),
        selected_file_types_value(&options.selected_file_types),
    );
    object.insert(
        "format_only_changed_lines".to_string(),
        Value::Bool(format_only_changed_lines),
    );
    Value::Object(object)
}

fn optimize_imports_options_value(options: &FileTypesOptions) -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(options.enabled));
    object.insert(
        "all_file_types".to_string(),
        Value::Bool(options.all_file_types),
    );
    object.insert(
        "selected_file_types".to_string(),
        selected_file_types_value(&options.selected_file_types),
    );
    Value::Object(object)
}

fn code_cleanup_options_value(options: &CodeCleanupOptions) -> Value {
    let mut object = Map::new();
    object.insert("enabled".to_string(), Value::Bool(options.enabled));
    object.insert(
        "profile".to_string(),
        options
            .profile
            .as_ref()
            .map(|name| Value::String(name.clone()))
            .unwrap_or(Value::Null),
    );
    Value::Object(object)
}

/// 真实 `FileTypeRegistry` 文件类型名称：过滤 `unknown` 与空名，按名称忽略大小写排序
/// （源码 `Comparator.comparing(FileType::getDescription, String.CASE_INSENSITIVE_ORDER)`），
/// 同名去重保留首个；keyide 无格式化/优化器扩展，无法按能力过滤，列全部真实注册类型。
fn real_file_type_names(cx: &App) -> Vec<String> {
    let registry = keyide_ui::api::language::file_types(cx);
    let mut descriptors: Vec<(String, String)> = registry
        .descriptors()
        .into_iter()
        .filter(|descriptor| descriptor.id != "unknown" && !descriptor.name.trim().is_empty())
        .map(|descriptor| (descriptor.name.trim().to_string(), descriptor.id))
        .collect();
    descriptors.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    let mut seen = BTreeSet::new();
    descriptors
        .into_iter()
        .filter_map(|(name, _)| seen.insert(name.clone()).then_some(name))
        .collect()
}

fn file_types_link_label(options: &FileTypesOptions) -> String {
    if options.all_file_types {
        return LABEL_ALL_FILE_TYPES.to_string();
    }
    if options.selected_file_types.is_empty() {
        return LABEL_SELECT_FILE_TYPES.to_string();
    }
    let first = options
        .selected_file_types
        .iter()
        .next()
        .cloned()
        .unwrap_or_default();
    if options.selected_file_types.len() == 1 {
        format!("文件: {first}")
    } else {
        format!(
            "文件: {first}，其他 {} 个",
            options.selected_file_types.len() - 1
        )
    }
}

/// 源码 `StringUtil.shortenTextWithEllipsis(text, 40, 0)` 的近似：按字符数截断到 40 字符
/// （含 `...`）。当前真实具名 profile 列表为空，仅在分支中保留供未来接入 profile 管理器。
fn shorten_profile_name(name: &str) -> String {
    if name.chars().count() <= 40 {
        return name.to_string();
    }
    let mut shortened: String = name.chars().take(37).collect();
    shortened.push_str("...");
    shortened
}

/// 源码 `CodeCleanupOnSaveActionInfo.getSelectedProfile`：选中 profile 不在可用列表时
/// 回退 `Project Profile`；具名显示为 `配置文件: {name}`（截断 40）。
fn cleanup_profile_label(profile: Option<&str>, named_profiles: &[String]) -> String {
    match profile {
        Some(name)
            if named_profiles
                .iter()
                .any(|candidate| candidate.as_str() == name) =>
        {
            format!("配置文件: {}", shorten_profile_name(name))
        }
        _ => LABEL_PROJECT_PROFILE.to_string(),
    }
}

fn file_types_warning(options: &FileTypesOptions) -> bool {
    options.enabled && !options.all_file_types && options.selected_file_types.is_empty()
}

/// 保存时的操作页草稿状态（输入框为空；保留 `input_entities`/`watch_inputs` 以符合设置页接口）。
pub(super) struct ActionsOnSaveUiState {
    reformat: FileTypesOptions,
    baseline_reformat: FileTypesOptions,
    format_only_changed_lines: bool,
    baseline_format_only_changed_lines: bool,
    optimize_imports: FileTypesOptions,
    baseline_optimize_imports: FileTypesOptions,
    rearrange_code: bool,
    baseline_rearrange_code: bool,
    code_cleanup: CodeCleanupOptions,
    baseline_code_cleanup: CodeCleanupOptions,
    build_project: bool,
    baseline_build_project: bool,
    update_copyright: bool,
    baseline_update_copyright: bool,
    /// 真实数据源：keyide 无 `CopyrightManager`/版权配置文件服务，当前恒为 false
    /// （与参考截图一致：缩进标签 + `未配置版权`）；渲染路径保留 true 分支。
    copyright_configured: bool,
    open_menu: Option<MenuState>,
    hovered_row: Option<usize>,
    file_types_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl ActionsOnSaveUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let (reformat, format_only_changed_lines) = load_reformat_options(settings);
        let optimize_imports = load_optimize_imports_options(settings);
        let rearrange_code = load_bool(settings, KEY_REARRANGE_CODE, false);
        let code_cleanup = load_code_cleanup_options(settings);
        let build_project = load_bool(settings, KEY_BUILD_PROJECT, false);
        let update_copyright = load_bool(settings, KEY_UPDATE_COPYRIGHT, false);
        let _ = (window, cx);
        Self {
            baseline_reformat: reformat.clone(),
            reformat,
            baseline_format_only_changed_lines: format_only_changed_lines,
            format_only_changed_lines,
            baseline_optimize_imports: optimize_imports.clone(),
            optimize_imports,
            baseline_rearrange_code: rearrange_code,
            rearrange_code,
            baseline_code_cleanup: code_cleanup.clone(),
            code_cleanup,
            baseline_build_project: build_project,
            build_project,
            baseline_update_copyright: update_copyright,
            update_copyright,
            copyright_configured: false,
            open_menu: None,
            hovered_row: None,
            file_types_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        Vec::new()
    }

    pub(super) fn is_dirty(&self, _cx: &App) -> bool {
        self.reformat != self.baseline_reformat
            || self.format_only_changed_lines != self.baseline_format_only_changed_lines
            || self.optimize_imports != self.baseline_optimize_imports
            || self.rearrange_code != self.baseline_rearrange_code
            || self.code_cleanup != self.baseline_code_cleanup
            || self.build_project != self.baseline_build_project
            || self.update_copyright != self.baseline_update_copyright
    }

    /// 页面无自定义校验（源码无 `ConfigurationException`；复选框/下拉是受控枚举/布尔）。
    pub(super) fn validate(&self, _cx: &App) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.reformat != self.baseline_reformat
            || self.format_only_changed_lines != self.baseline_format_only_changed_lines
        {
            updates.push((
                storage_key(KEY_REFORMAT_OPTIONS),
                SettingScope::Project,
                reformat_options_value(&self.reformat, self.format_only_changed_lines),
            ));
        }
        if self.optimize_imports != self.baseline_optimize_imports {
            updates.push((
                storage_key(KEY_OPTIMIZE_IMPORTS_OPTIONS),
                SettingScope::Project,
                optimize_imports_options_value(&self.optimize_imports),
            ));
        }
        if self.rearrange_code != self.baseline_rearrange_code {
            updates.push((
                storage_key(KEY_REARRANGE_CODE),
                SettingScope::Project,
                Value::Bool(self.rearrange_code),
            ));
        }
        if self.code_cleanup != self.baseline_code_cleanup {
            updates.push((
                storage_key(KEY_CODE_CLEANUP_OPTIONS),
                SettingScope::Project,
                code_cleanup_options_value(&self.code_cleanup),
            ));
        }
        if self.build_project != self.baseline_build_project {
            updates.push((
                storage_key(KEY_BUILD_PROJECT),
                SettingScope::Project,
                Value::Bool(self.build_project),
            ));
        }
        if self.update_copyright != self.baseline_update_copyright {
            updates.push((
                storage_key(KEY_UPDATE_COPYRIGHT),
                SettingScope::Project,
                Value::Bool(self.update_copyright),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, _cx: &App) {
        self.baseline_reformat = self.reformat.clone();
        self.baseline_format_only_changed_lines = self.format_only_changed_lines;
        self.baseline_optimize_imports = self.optimize_imports.clone();
        self.baseline_rearrange_code = self.rearrange_code;
        self.baseline_code_cleanup = self.code_cleanup.clone();
        self.baseline_build_project = self.build_project;
        self.baseline_update_copyright = self.update_copyright;
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let (reformat, format_only_changed_lines) = load_reformat_options(settings);
        self.reformat = reformat.clone();
        self.baseline_reformat = reformat;
        self.format_only_changed_lines = format_only_changed_lines;
        self.baseline_format_only_changed_lines = format_only_changed_lines;
        let optimize_imports = load_optimize_imports_options(settings);
        self.optimize_imports = optimize_imports.clone();
        self.baseline_optimize_imports = optimize_imports;
        self.rearrange_code = load_bool(settings, KEY_REARRANGE_CODE, false);
        self.baseline_rearrange_code = self.rearrange_code;
        let code_cleanup = load_code_cleanup_options(settings);
        self.code_cleanup = code_cleanup.clone();
        self.baseline_code_cleanup = code_cleanup;
        self.build_project = load_bool(settings, KEY_BUILD_PROJECT, false);
        self.baseline_build_project = self.build_project;
        self.update_copyright = load_bool(settings, KEY_UPDATE_COPYRIGHT, false);
        self.baseline_update_copyright = self.update_copyright;
        self.open_menu = None;
        self.hovered_row = None;
        let _ = (window, cx);
    }
}

pub(super) fn watch_inputs(
    state: &ActionsOnSaveUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let _ = (state, cx);
    Vec::new()
}

fn popup_checkbox(checked: bool, s: &Settings) -> AnyElement {
    div()
        .size(px(16.))
        .flex_none()
        .rounded(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |this| this.bg(s.checkbox_checked))
        .when(!checked, |this| {
            this.bg(s.control_bg)
                .border_1()
                .border_color(s.control_border)
        })
        .when(checked, |this| {
            this.child(
                Icon::default()
                    .data(CHECK_SVG)
                    .size(px(12.))
                    .text_color(Hsla::white()),
            )
        })
        .into_any_element()
}

fn build_header_label(id: &'static str, text: &'static str, left: f32, s: &Settings) -> AnyElement {
    div()
        .id(id)
        .aria_label(text)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(HEADER_TEXT_TOP))
        .h(px(16.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 下拉链接：文字（`s.link`）+ 1px 间距 + 16×16 灰色 chevron（箭头盒右缘与组件右缘对齐，
/// 使墨迹落在参考实测 rel x412..419 / 组件右缘 rel x424）。
fn build_dropdown_link(
    id: impl Into<SharedString>,
    arrow_id: impl Into<SharedString>,
    label: String,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let arrow_id: SharedString = arrow_id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .aria_label(label.clone())
        .test_support()
        .h(px(16.))
        .flex()
        .items_center()
        .gap(px(1.))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.link)
                .hover(|style| style.text_color(s.link_hover))
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .id(arrow_id)
                .test_support()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::default()
                        .data(CHEVRON_DOWN_SVG)
                        .size(px(16.))
                        .text_color(hsla(LINK_CHEVRON_COLOR)),
                ),
        )
        .into_any_element()
}

fn build_hover_link(
    id: &'static str,
    label: &'static str,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h(px(16.))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.link)
                .hover(|style| style.text_color(s.link_hover))
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

impl IdeaSettingsPages {
    pub(super) fn actions_on_save_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> ActionsOnSaveUiState {
        ActionsOnSaveUiState::new(settings, window, cx)
    }

    fn actions_on_save_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn actions_on_save_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.actions_on_save_settings();
        self.actions_on_save_ui
            .reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn actions_on_save_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.actions_on_save_ui.build_updates(cx)
    }

    pub(super) fn actions_on_save_mark_saved(&mut self, cx: &App) {
        self.actions_on_save_ui.mark_saved(cx);
    }

    pub(super) fn actions_on_save_dirty(&self, cx: &App) -> bool {
        self.actions_on_save_ui.is_dirty(cx)
    }

    pub(super) fn actions_on_save_validate(&self, cx: &App) -> Result<(), String> {
        self.actions_on_save_ui.validate(cx)
    }

    pub fn actions_on_save_is_dirty(&self, cx: &App) -> bool {
        self.actions_on_save_ui.is_dirty(cx)
    }

    pub fn actions_on_save_value(&self, key: &str) -> Option<String> {
        let state = &self.actions_on_save_ui;
        Some(match key {
            "reformat_enabled" => state.reformat.enabled.to_string(),
            "reformat_all_file_types" => state.reformat.all_file_types.to_string(),
            "reformat_selected_file_types" => state
                .reformat
                .selected_file_types
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(","),
            "reformat_format_only_changed_lines" => state.format_only_changed_lines.to_string(),
            "reformat_link_label" => file_types_link_label(&state.reformat),
            "optimize_imports_enabled" => state.optimize_imports.enabled.to_string(),
            "optimize_imports_all_file_types" => state.optimize_imports.all_file_types.to_string(),
            "optimize_imports_selected_file_types" => state
                .optimize_imports
                .selected_file_types
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(","),
            "optimize_imports_link_label" => file_types_link_label(&state.optimize_imports),
            "rearrange_code" => state.rearrange_code.to_string(),
            "code_cleanup_enabled" => state.code_cleanup.enabled.to_string(),
            "code_cleanup_profile" => state.code_cleanup.profile.clone().unwrap_or_default(),
            "code_cleanup_link_label" => {
                cleanup_profile_label(state.code_cleanup.profile.as_deref(), &[])
            }
            "build_project" => state.build_project.to_string(),
            "update_copyright" => state.update_copyright.to_string(),
            "copyright_configured" => state.copyright_configured.to_string(),
            "open_menu" => match state.open_menu {
                Some(MenuState::FileTypes(FileTypeRow::Reformat)) => {
                    "reformat_file_types".to_string()
                }
                Some(MenuState::FileTypes(FileTypeRow::OptimizeImports)) => {
                    "optimize_imports_file_types".to_string()
                }
                Some(MenuState::CleanupProfile) => "code_cleanup_profile".to_string(),
                None => return None,
            },
            "hovered_row" => state.hovered_row.map(|index| index.to_string())?,
            _ => return None,
        })
    }

    pub fn actions_on_save_input(&self, field: &str) -> Option<Entity<InputState>> {
        let _ = field;
        None
    }

    fn actions_on_save_toggle(&mut self, row: usize, cx: &mut Context<Self>) {
        let state = &mut self.actions_on_save_ui;
        match row {
            ROW_REFORMAT => state.reformat.enabled = !state.reformat.enabled,
            ROW_OPTIMIZE_IMPORTS => {
                state.optimize_imports.enabled = !state.optimize_imports.enabled
            }
            ROW_REARRANGE => state.rearrange_code = !state.rearrange_code,
            ROW_CODE_CLEANUP => state.code_cleanup.enabled = !state.code_cleanup.enabled,
            ROW_BUILD_PROJECT => state.build_project = !state.build_project,
            ROW_COPYRIGHT => {
                if state.copyright_configured {
                    state.update_copyright = !state.update_copyright;
                }
            }
            _ => return,
        }
        cx.notify();
    }

    fn actions_on_save_hover_row(&mut self, row: usize, hovered: bool, cx: &mut Context<Self>) {
        let state = &mut self.actions_on_save_ui;
        let changed = if hovered {
            if state.hovered_row == Some(row) {
                false
            } else {
                state.hovered_row = Some(row);
                true
            }
        } else if state.hovered_row == Some(row) {
            state.hovered_row = None;
            true
        } else {
            false
        };
        if changed {
            cx.notify();
        }
    }

    fn actions_on_save_toggle_file_types_menu(&mut self, row: FileTypeRow, cx: &mut Context<Self>) {
        let target = MenuState::FileTypes(row);
        let state = &mut self.actions_on_save_ui;
        state.open_menu = if state.open_menu == Some(target) {
            None
        } else {
            Some(target)
        };
        cx.notify();
    }

    fn actions_on_save_toggle_cleanup_menu(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.actions_on_save_ui;
        state.open_menu = if state.open_menu == Some(MenuState::CleanupProfile) {
            None
        } else {
            Some(MenuState::CleanupProfile)
        };
        cx.notify();
    }

    fn actions_on_save_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.actions_on_save_ui.open_menu.is_some() {
            self.actions_on_save_ui.open_menu = None;
            cx.notify();
        }
    }

    fn actions_on_save_toggle_file_types_root(&mut self, row: FileTypeRow, cx: &mut Context<Self>) {
        let state = &mut self.actions_on_save_ui;
        let options = match row {
            FileTypeRow::Reformat => &mut state.reformat,
            FileTypeRow::OptimizeImports => &mut state.optimize_imports,
        };
        options.all_file_types = !options.all_file_types;
        options.selected_file_types.clear();
        cx.notify();
    }

    fn actions_on_save_toggle_file_type(
        &mut self,
        row: FileTypeRow,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let all_names = real_file_type_names(cx);
        let state = &mut self.actions_on_save_ui;
        let options = match row {
            FileTypeRow::Reformat => &mut state.reformat,
            FileTypeRow::OptimizeImports => &mut state.optimize_imports,
        };
        if options.all_file_types {
            options.all_file_types = false;
            options.selected_file_types = all_names
                .into_iter()
                .filter(|candidate| candidate != &name)
                .collect();
        } else if !options.selected_file_types.remove(&name) {
            options.selected_file_types.insert(name);
        }
        cx.notify();
    }

    fn actions_on_save_pick_cleanup_profile(
        &mut self,
        profile: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.actions_on_save_ui.code_cleanup.profile = profile;
        self.actions_on_save_ui.open_menu = None;
        cx.notify();
    }

    fn actions_on_save_navigate(&mut self, page_id: &'static str, cx: &mut Context<Self>) {
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page(page_id, true, cx);
            });
        });
    }

    pub(super) fn actions_on_save_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.actions_on_save_ui;
        let hovered_row = state.hovered_row;
        let open_menu = state.open_menu;

        let header = div()
            .id("settings-actions-on-save-header")
            .test_support()
            .relative()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .child(
                div()
                    .id("settings-actions-on-save-header-line")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(HEADER_LINE_TOP))
                    .w_full()
                    .h(px(1.))
                    .bg(s.border),
            )
            .child(
                div()
                    .id("settings-actions-on-save-column-divider")
                    .test_support()
                    .absolute()
                    .left(px(COLUMN_DIVIDER_LEFT))
                    .top(px(1.))
                    .w(px(1.))
                    .h(px(22.))
                    .bg(s.border),
            )
            .child(build_header_label(
                "settings-actions-on-save-header-action",
                HEADER_ACTION,
                HEADER_ACTION_LEFT,
                s,
            ))
            .child(build_header_label(
                "settings-actions-on-save-header-activated",
                HEADER_ACTIVATED_ON,
                HEADER_ACTIVATED_LEFT,
                s,
            ));

        let mut row_elements: Vec<AnyElement> = Vec::new();
        for (row_index, row_label) in ROW_LABELS.iter().copied().enumerate() {
            let show_checkbox = row_index != ROW_COPYRIGHT || state.copyright_configured;
            let checked = match row_index {
                ROW_REFORMAT => state.reformat.enabled,
                ROW_OPTIMIZE_IMPORTS => state.optimize_imports.enabled,
                ROW_REARRANGE => state.rearrange_code,
                ROW_CODE_CLEANUP => state.code_cleanup.enabled,
                ROW_BUILD_PROJECT => state.build_project,
                ROW_COPYRIGHT => state.update_copyright,
                _ => false,
            };

            let mut left_column = div()
                .id(SharedString::from(format!(
                    "settings-actions-on-save-row-left-{row_index}"
                )))
                .test_support()
                .relative()
                .w(px(LEFT_COLUMN_WIDTH))
                .h_full()
                .flex_none();

            if show_checkbox {
                left_column = left_column.child(
                    div()
                        .absolute()
                        .left(px(CHECKBOX_LEFT))
                        .top(px(CHECKBOX_TOP))
                        .child(controls::checkbox_box(
                            SharedString::from(format!(
                                "settings-actions-on-save-checkbox-{row_index}"
                            )),
                            checked,
                            true,
                            s,
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.actions_on_save_toggle(row_index, cx);
                            }),
                        )),
                );
            }

            let label_text = row_label;
            left_column = left_column.child(
                div()
                    .id(SharedString::from(format!(
                        "settings-actions-on-save-label-{row_index}"
                    )))
                    .aria_label(label_text)
                    .test_support()
                    .absolute()
                    .left(px(TEXT_LEFT))
                    .top(px(LABEL_TOP))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child(label_text),
            );

            let comment: Option<(&'static str, bool)> = match row_index {
                ROW_REFORMAT if file_types_warning(&state.reformat) => {
                    Some((COMMENT_NO_FILE_TYPES, true))
                }
                ROW_OPTIMIZE_IMPORTS if file_types_warning(&state.optimize_imports) => {
                    Some((COMMENT_NO_FILE_TYPES, true))
                }
                ROW_CODE_CLEANUP => Some((COMMENT_CODE_CLEANUP, false)),
                ROW_BUILD_PROJECT => Some((COMMENT_BUILD_PROJECT, false)),
                ROW_COPYRIGHT => Some((
                    if state.copyright_configured {
                        COMMENT_COPYRIGHT_CONFIGURED
                    } else {
                        COMMENT_NO_COPYRIGHT
                    },
                    false,
                )),
                _ => None,
            };
            if let Some((comment_text, warning)) = comment {
                let mut comment_box = div()
                    .id(SharedString::from(format!(
                        "settings-actions-on-save-comment-{row_index}"
                    )))
                    .aria_label(comment_text)
                    .test_support()
                    .absolute()
                    .left(px(TEXT_LEFT))
                    .top(px(COMMENT_TOP))
                    .h(px(15.))
                    .flex()
                    .items_center()
                    .gap(px(4.));
                if warning {
                    comment_box = comment_box.child(
                        Icon::default()
                            .data(WARNING_SVG)
                            .size(px(14.))
                            .text_color(hsla(WARNING_ICON_COLOR)),
                    );
                }
                left_column = left_column.child(
                    comment_box.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .text_color(s.text_secondary)
                            .whitespace_nowrap()
                            .child(comment_text),
                    ),
                );
            }

            let dropdown: Option<AnyElement> = match row_index {
                ROW_REFORMAT => Some(build_dropdown_link(
                    "settings-actions-on-save-file-types-0",
                    "settings-actions-on-save-file-types-0-arrow",
                    file_types_link_label(&state.reformat),
                    s,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.actions_on_save_toggle_file_types_menu(FileTypeRow::Reformat, cx);
                    }),
                )),
                ROW_OPTIMIZE_IMPORTS => Some(build_dropdown_link(
                    "settings-actions-on-save-file-types-1",
                    "settings-actions-on-save-file-types-1-arrow",
                    file_types_link_label(&state.optimize_imports),
                    s,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.actions_on_save_toggle_file_types_menu(
                            FileTypeRow::OptimizeImports,
                            cx,
                        );
                    }),
                )),
                ROW_CODE_CLEANUP => Some(build_dropdown_link(
                    "settings-actions-on-save-cleanup-profile",
                    "settings-actions-on-save-cleanup-profile-arrow",
                    cleanup_profile_label(state.code_cleanup.profile.as_deref(), &[]),
                    s,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.actions_on_save_toggle_cleanup_menu(cx);
                    }),
                )),
                _ => None,
            };

            let hover_link: Option<AnyElement> = if hovered_row == Some(row_index) {
                match row_index {
                    ROW_REFORMAT => Some(build_hover_link(
                        "settings-actions-on-save-hover-link-0",
                        LABEL_CONFIGURE_SCOPE_LINK,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.actions_on_save_navigate("editor.code-style", cx);
                        }),
                    )),
                    ROW_CODE_CLEANUP => Some(build_hover_link(
                        "settings-actions-on-save-hover-link-3",
                        LABEL_CONFIGURE_INSPECTIONS_LINK,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.actions_on_save_navigate("editor.inspections", cx);
                        }),
                    )),
                    ROW_COPYRIGHT => Some(build_hover_link(
                        "settings-actions-on-save-hover-link-5",
                        LABEL_CONFIGURE_COPYRIGHT_LINK,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.actions_on_save_navigate("editor.copyright", cx);
                        }),
                    )),
                    _ => None,
                }
            } else {
                None
            };

            if dropdown.is_some() || hover_link.is_some() {
                let mut links = div()
                    .id(SharedString::from(format!(
                        "settings-actions-on-save-links-{row_index}"
                    )))
                    .test_support()
                    .absolute()
                    .right(px(LINK_RIGHT_INSET))
                    .top(px(LABEL_TOP))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(12.));
                if let Some(link) = hover_link {
                    links = links.child(link);
                }
                if let Some(link) = dropdown {
                    links = links.child(link);
                }
                left_column = left_column.child(links);
            }

            let activated: AnyElement = if row_index == ROW_BUILD_PROJECT {
                div()
                    .id("settings-actions-on-save-activated-4")
                    .aria_label(LABEL_ANY_SAVE_AND_EXTERNAL_CHANGE)
                    .test_support()
                    .absolute()
                    .left(px(RIGHT_TEXT_LEFT))
                    .top(px(ACTIVATED_TOP))
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(s.text_disabled)
                    .whitespace_nowrap()
                    .child(
                        div()
                            .id("settings-actions-on-save-activated-4-line-1")
                            .aria_label(LABEL_ANY_SAVE_LINE_1)
                            .test_support()
                            .h(px(17.))
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(s.text_disabled)
                            .whitespace_nowrap()
                            .child(LABEL_ANY_SAVE_LINE_1),
                    )
                    .child(
                        div()
                            .id("settings-actions-on-save-activated-4-line-2")
                            .aria_label(LABEL_ANY_SAVE_LINE_2)
                            .test_support()
                            .h(px(17.))
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(s.text_disabled)
                            .whitespace_nowrap()
                            .child(LABEL_ANY_SAVE_LINE_2),
                    )
                    .into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!(
                        "settings-actions-on-save-activated-{row_index}"
                    )))
                    .aria_label(LABEL_ANY_SAVE)
                    .test_support()
                    .absolute()
                    .left(px(RIGHT_TEXT_LEFT))
                    .top(px(ACTIVATED_TOP))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text_disabled)
                    .whitespace_nowrap()
                    .child(LABEL_ANY_SAVE)
                    .into_any_element()
            };

            let right_column = div()
                .id(SharedString::from(format!(
                    "settings-actions-on-save-row-right-{row_index}"
                )))
                .test_support()
                .relative()
                .w(px(RIGHT_COLUMN_WIDTH))
                .h_full()
                .flex_none()
                .child(activated);

            let row = div()
                .id(SharedString::from(format!(
                    "settings-actions-on-save-row-{row_index}"
                )))
                .test_support()
                .relative()
                .w_full()
                .h(px(ROW_HEIGHT))
                .flex_none()
                .flex()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    this.actions_on_save_hover_row(row_index, *hovered, cx);
                }))
                .child(left_column)
                .child(right_column);
            row_elements.push(row.into_any_element());
        }

        let table_box = div()
            .id("settings-actions-on-save-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(PAGE_WIDTH))
            .h(px(BOX_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .children(row_elements);

        let autosave_link = div()
            .id("settings-actions-on-save-autosave-link")
            .aria_label(LABEL_AUTOSAVE_OPTIONS_LINK)
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(AUTOSAVE_LINK_TOP))
            .h(px(16.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.actions_on_save_navigate("system-settings", cx);
            }))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.link)
                    .hover(|style| style.text_color(s.link_hover))
                    .whitespace_nowrap()
                    .child(LABEL_AUTOSAVE_OPTIONS_LINK),
            );

        let mut overlays: Vec<AnyElement> = Vec::new();
        if open_menu.is_some() {
            overlays.push(
                div()
                    .id("settings-actions-on-save-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.actions_on_save_close_menu(cx);
                    }))
                    .into_any_element(),
            );
        }

        if let Some(MenuState::FileTypes(row)) = open_menu {
            let menu_top = ROW_TOP + ROW_HEIGHT * row.index() as f32 + LABEL_TOP + 16. + 4.;
            let names = real_file_type_names(cx);
            let list_height = (names.len() as f32 * 24.).min(280.);
            let all_file_types = match row {
                FileTypeRow::Reformat => state.reformat.all_file_types,
                FileTypeRow::OptimizeImports => state.optimize_imports.all_file_types,
            };
            let selected = match row {
                FileTypeRow::Reformat => &state.reformat.selected_file_types,
                FileTypeRow::OptimizeImports => &state.optimize_imports.selected_file_types,
            };
            let mut menu = div()
                .id("settings-actions-on-save-file-types-menu")
                .test_support()
                .absolute()
                .left(px(144.))
                .top(px(menu_top))
                .w(px(280.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            menu = menu.child(
                div()
                    .id("settings-actions-on-save-file-types-root")
                    .aria_label(LABEL_ALL_FILE_TYPES)
                    .test_support()
                    .h(px(24.))
                    .w_full()
                    .flex_none()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(2.))
                    .cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.actions_on_save_toggle_file_types_root(row, cx);
                    }))
                    .child(popup_checkbox(all_file_types, s))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .whitespace_nowrap()
                            .child(LABEL_ALL_FILE_TYPES),
                    ),
            );
            if !names.is_empty() {
                let mut rows = div().flex().flex_col().w_full();
                for (index, name) in names.iter().enumerate() {
                    let checked = if all_file_types {
                        true
                    } else {
                        selected.contains(name)
                    };
                    let name_owned = name.clone();
                    rows = rows.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-actions-on-save-file-type-option-{index}"
                            )))
                            .aria_label(name.clone())
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .flex_none()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(px(2.))
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.actions_on_save_toggle_file_type(row, name_owned.clone(), cx);
                            }))
                            .child(popup_checkbox(checked, s))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(s.text)
                                    .whitespace_nowrap()
                                    .child(name.clone()),
                            ),
                    );
                }
                menu = menu.child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(list_height))
                        .flex_none()
                        .child(
                            div()
                                .id("settings-actions-on-save-file-types-list")
                                .test_support()
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&state.file_types_scroll)
                                .child(rows),
                        )
                        .child(
                            keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                                &state.file_types_scroll,
                            )
                            .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Scrolling)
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
                );
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MenuState::CleanupProfile) {
            let selected_project_profile =
                cleanup_profile_label(state.code_cleanup.profile.as_deref(), &[])
                    == LABEL_PROJECT_PROFILE;
            let menu = div()
                .id("settings-actions-on-save-cleanup-profile-menu")
                .test_support()
                .absolute()
                .left(px(244.))
                .top(px(208.))
                .w(px(180.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude()
                .child(
                    div()
                        .id("settings-actions-on-save-cleanup-profile-option-project")
                        .aria_label(LABEL_PROJECT_PROFILE)
                        .test_support()
                        .h(px(24.))
                        .w_full()
                        .flex_none()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(2.))
                        .cursor_pointer()
                        .when(selected_project_profile, |this| this.bg(s.row_selected_bg))
                        .when(!selected_project_profile, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.actions_on_save_pick_cleanup_profile(None, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(LABEL_PROJECT_PROFILE),
                        ),
                );
            overlays.push(menu.into_any_element());
        }

        let mut page = div()
            .id("settings-actions-on-save-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(table_box)
            .child(autosave_link);
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
