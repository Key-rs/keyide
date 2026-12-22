//! 设置窗口「外部工具」页（`tools.external-tools`，IDE 自有非 VCS 页，逐页对齐 + 源码真值实现）。
//!
//! 规格来自 `.scratch/specs/tools-external-tools.md`、`_ref/intellij-community` 的
//! `com.intellij.tools.*`（`ToolConfigurable` / `BaseToolsPanel` / `ToolsPanel` / `Tool` /
//! `ToolManager` / `ToolsProcessor` / `ToolEditorDialog` / `ToolEditorDialogPanel` /
//! `FilterInfo`）以及本机 `localization-zh` 语言包 `messages/ToolsBundle.properties`：
//! - 整页无标题/说明/滚动：596×540 边框盒（1px `s.border`，直角，rel `(0,0,596,540)`）；
//! - 顶部 25px 工具栏（24 内容 + 1px 底线）：6 个 24×24 图标按钮 `+` `−` `✎` `↑` `↓` 复制，
//!   按参考图像素独立绘制（13px 十字/横线、16px 盒铅笔/箭头、12×13 双文档复制图标）；
//!   启用规则与 `BaseToolsPanel.update()` 一致（无选中仅 `+`；选组 `+/−/↑↓` 边界；选工具
//!   `+/−/✎/复制/↑↓` 边界）；
//! - 列表区（513 高）空态「未配置外部工具」位于上 1/3 槽（rel page top 192、高 16、水平中心
//!   rel x 298），13px `s.text_secondary`；参考图 `.scratch/idea-ref/settings/tools.external-tools.png`
//!   侧栏 286 时页面宽 565，本页按 keyide 侧栏 256 归一到 596 宽；
//! - 非空树：组行 / 工具行高 24、宽 594、粗体名称；组行含展开箭头（可折叠）与三态复选框，
//!   工具行缩进复选框；点击工具/组复选框同时选中该行；组复选框语义「全部已启用→全部禁用，
//!   否则→全部启用」（`CheckboxTreeHelper.DEFAULT_POLICY` 简化）；行选中 `s.row_selected_bg`；
//! - 应用内弹层（创建工具 / 编辑工具 / 复制工具）：名称（必填 trim 非空→「指定工具名称」）、
//!   可编辑组输入 + 现有组下拉、描述、工具设置（程序/实参/工作目录）、可折叠「高级选项」
//!   （默认折叠；记住展开态于 UI state，对应源码 `PropertiesComponent` 全局键，不落设置）；
//!   高级选项含「在执行后同步文件」「打开工具输出的控制台」、缩进的 stdout/stderr 复选框
//!   （`use_console=false` 时禁用但保留值）、输出筛选器（单行文本内 `⏎`(U+23CE) 分隔，等价
//!   支持换行；整段先 trim、空段丢弃、段内不 trim；每段必须含 `$FILE_PATH$`，否则
//!   「每个输出筛选器必须包含 $FILE_PATH$ 宏」；空文本有效、纯空白文本报错）；
//! - 删除确认弹层（标题「删除工具」、消息「是否要删除外部工具?」、取消/确定/遮罩关闭），
//!   确认删除选中工具（组内空则删除组）或选中组；删除后清空选中（源码依赖 JTree 默认行为，
//!   未显式指定，keyide 采用清空并在测试中固定）；
//! - 持久化 Application 作用域 raw key `idea.settings.tools.external-tools.groups`（JSON 组→
//!   工具数组，字段见 `serialize_groups`；schema 拒绝非法类型；不与 IDEA `tools/*.xml`
//!   互通）。Apply 只写变化 key；放弃/Reset 重新读盘并选中第一组行、全部展开。
//!
//! 与源码的明确差异（均已登记，不伪造）：
//! - 脏态采用「草稿内容 ≠ baseline」比较（keyide 既有页约定），而非源码粘性 `myIsModified`
//!   （同样操作后移回原位/确认未改内容的对话框在源码仍为脏，本页回 clean）；
//! - 省略 4 个已废弃 `shownIn*` 字段（不在 UI 显示，源码经对话框确认后亦重置 false）；
//! - 加载与保存都省略空组（源码 UI 不产生空组；`tools: []` 合法但加载时视为无组）；
//! - 纯空白名称/描述/程序/实参/工作目录按 keyide 口径转 null（非空白保留原样不 trim）；
//!   工作目录存储统一 `/`，Windows 显示 `\`；
//! - 应用内对话框为近似：无原生焦点陷阱/Esc/Enter/帮助按钮/窗口尺寸服务；无原生文件或目录
//!   选择器、无宏选择器（`TextFieldWithBrowseButton`/`MacrosDialog` 未接线，仅真实文本输入，
//!   不绘制假浏览/宏按钮）；
//! - 运行期未接线：keyide 无 `ToolManager` 动作注册、Tools 菜单/Keymap External Tools 分组、
//!   无进程执行/控制台/输出筛选器运行/路径宏展开/`ToolsProvider` EP/`ToolsProjectConfig`；
//!   本页 Apply 仅落 raw settings，不使工具可执行。
//!
//! 布局对照 `.scratch/idea-ref/settings/tools.external-tools.png`（884×692，Islands Dark）。

use std::collections::HashSet;

use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Focusable as _, FontWeight,
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.tools.external-tools";
const KEY_GROUPS: &str = "groups";
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
const EMPTY_TEXT_TOP_REL_BODY: f32 = 166.;

const TOOLBAR_BUTTON_LEFT: [f32; 6] = [1., 27., 53., 79., 105., 131.];

const DIALOG_LEFT: f32 = 68.;
const DIALOG_TOP: f32 = 6.;
const DIALOG_WIDTH: f32 = 460.;
const DIALOG_HEIGHT: f32 = 528.;
const DIALOG_PADDING: f32 = 12.;
const DIALOG_LABEL_WIDTH: f32 = 86.;
const DIALOG_ROW_HEIGHT: f32 = 28.;
const DIALOG_GAP: f32 = 4.;
const DIALOG_GROUP_DROPDOWN_TOP: f32 = 99.;
const DIALOG_GROUP_DROPDOWN_LEFT: f32 = 175.;
const DIALOG_GROUP_DROPDOWN_WIDTH: f32 = 340.;
const DIALOG_GROUP_DROPDOWN_MAX_HEIGHT: f32 = 130.;

const CONFIRM_LEFT: f32 = 118.;
const CONFIRM_TOP: f32 = 180.;
const CONFIRM_WIDTH: f32 = 360.;
const CONFIRM_HEIGHT: f32 = 140.;

const DEFAULT_GROUP_NAME: &str = "外部工具";
const EMPTY_TEXT: &str = "未配置外部工具";
const NAME_ERROR: &str = "指定工具名称";
const FILTER_ERROR: &str = "每个输出筛选器必须包含 $FILE_PATH$ 宏";
const FILE_PATH_MACRO: &str = "$FILE_PATH$";
const FILTER_SEPARATOR: char = '\u{23CE}';

const DIALOG_TITLE_ADD: &str = "创建工具";
const DIALOG_TITLE_EDIT: &str = "编辑工具";
const DIALOG_TITLE_COPY: &str = "复制工具";
const CONFIRM_TITLE: &str = "删除工具";
const CONFIRM_MESSAGE: &str = "是否要删除外部工具?";
const GROUP_LABEL: &str = "组:";
const NAME_LABEL: &str = "名称:";
const DESCRIPTION_LABEL: &str = "描述:";
const TOOL_SETTINGS_LABEL: &str = "工具设置";
const PROGRAM_LABEL: &str = "程序:";
const ARGUMENTS_LABEL: &str = "实参:";
const WORKING_DIRECTORY_LABEL: &str = "工作目录:";
const ADVANCED_LABEL: &str = "高级选项";
const SYNC_LABEL: &str = "在执行后同步文件";
const USE_CONSOLE_LABEL: &str = "打开工具输出的控制台";
const STDOUT_LABEL: &str = "使控制台在 stdout 中的消息上处于活动状态";
const STDERR_LABEL: &str = "使控制台在 stderr 中的消息上处于活动状态";
const OUTPUT_FILTERS_LABEL: &str = "输出筛选器:";
const OUTPUT_FILTERS_HELPER: &str =
    "每行都是一个正则表达式，可用的宏: $FILE_PATH$、$LINE$ 和 $COLUMN$";

const MOVE_UP_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 13V2M3.5 6.5L8.5 2L12.5 6.5M2.5 13.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const MOVE_DOWN_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 2V13M3.5 8.5L8.5 13L12.5 8.5M2.5 1.5H13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const COPY_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M5.5 2.5H13.5V10.5" stroke="#000000" stroke-width="1" stroke-linecap="square"/><rect x="2.5" y="4.5" width="8" height="9" stroke="#000000" stroke-width="1"/><path d="M4.5 7.5H8.5M4.5 9.5H8.5M4.5 11.5H8.5" stroke="#000000" stroke-width="1" stroke-linecap="square"/></svg>"##;
const CHEVRON_RIGHT_SVG: &[u8] = br##"<svg width="7" height="8" viewBox="0 0 7 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2 1.2L5.2 4L2 6.8" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="7" viewBox="0 0 8 7" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.2 2L4 5.2L6.8 2" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExternalTool {
    name: Option<String>,
    description: Option<String>,
    enabled: bool,
    use_console: bool,
    show_console_on_stdout: bool,
    show_console_on_stderr: bool,
    synchronize_after_run: bool,
    working_directory: Option<String>,
    program: Option<String>,
    parameters: Option<String>,
    output_filters: Vec<String>,
}

impl ExternalTool {
    /// 源码 `BaseToolsPanel` 新增流程默认值（`enabled/useConsole/synchronizeAfterExecution=true`）。
    fn new_default() -> Self {
        Self {
            name: None,
            description: None,
            enabled: true,
            use_console: true,
            show_console_on_stdout: false,
            show_console_on_stderr: false,
            synchronize_after_run: true,
            working_directory: None,
            program: None,
            parameters: None,
            output_filters: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExternalToolGroup {
    name: String,
    tools: Vec<ExternalTool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExternalToolSelection {
    Group(usize),
    Tool(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExternalToolDialogMode {
    Add,
    Edit,
    Copy,
}

impl ExternalToolDialogMode {
    fn title(self) -> &'static str {
        match self {
            Self::Add => DIALOG_TITLE_ADD,
            Self::Edit => DIALOG_TITLE_EDIT,
            Self::Copy => DIALOG_TITLE_COPY,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Edit => "edit",
            Self::Copy => "copy",
        }
    }
}

fn optional_string(object: &Map<String, Value>, field: &str) -> Option<String> {
    match object.get(field) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn bool_field(object: &Map<String, Value>, field: &str) -> bool {
    matches!(object.get(field), Some(Value::Bool(true)))
}

fn parse_tool(value: &Value) -> Option<ExternalTool> {
    let object = value.as_object()?;
    let output_filters = object
        .get("output_filters")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(ExternalTool {
        name: optional_string(object, "name"),
        description: optional_string(object, "description"),
        enabled: bool_field(object, "enabled"),
        use_console: bool_field(object, "use_console"),
        show_console_on_stdout: bool_field(object, "show_console_on_stdout"),
        show_console_on_stderr: bool_field(object, "show_console_on_stderr"),
        synchronize_after_run: bool_field(object, "synchronize_after_run"),
        working_directory: optional_string(object, "working_directory"),
        program: optional_string(object, "program"),
        parameters: optional_string(object, "parameters"),
        output_filters,
    })
}

fn parse_group(value: &Value) -> Option<ExternalToolGroup> {
    let object = value.as_object()?;
    let raw_name = object.get("name")?.as_str()?;
    let name = if raw_name.is_empty() {
        DEFAULT_GROUP_NAME.to_string()
    } else {
        raw_name.to_string()
    };
    let tools: Vec<ExternalTool> = object
        .get("tools")?
        .as_array()?
        .iter()
        .filter_map(parse_tool)
        .collect();
    // 空组不作为持久化实体存在（源码 UI 不产生空组）。
    if tools.is_empty() {
        return None;
    }
    Some(ExternalToolGroup { name, tools })
}

fn load_groups(settings: Option<&SettingsService>) -> Vec<ExternalToolGroup> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_GROUPS)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| entries.iter().filter_map(parse_group).collect())
        .unwrap_or_default()
}

fn optional_value(text: &Option<String>) -> Value {
    match text {
        Some(text) => Value::String(text.clone()),
        None => Value::Null,
    }
}

fn serialize_tool(tool: &ExternalTool) -> Value {
    let mut object = Map::new();
    object.insert("name".to_string(), optional_value(&tool.name));
    object.insert("description".to_string(), optional_value(&tool.description));
    object.insert("enabled".to_string(), Value::Bool(tool.enabled));
    object.insert("use_console".to_string(), Value::Bool(tool.use_console));
    object.insert(
        "show_console_on_stdout".to_string(),
        Value::Bool(tool.show_console_on_stdout),
    );
    object.insert(
        "show_console_on_stderr".to_string(),
        Value::Bool(tool.show_console_on_stderr),
    );
    object.insert(
        "synchronize_after_run".to_string(),
        Value::Bool(tool.synchronize_after_run),
    );
    object.insert(
        "working_directory".to_string(),
        optional_value(&tool.working_directory),
    );
    object.insert("program".to_string(), optional_value(&tool.program));
    object.insert("parameters".to_string(), optional_value(&tool.parameters));
    object.insert(
        "output_filters".to_string(),
        Value::Array(
            tool.output_filters
                .iter()
                .map(|filter| Value::String(filter.clone()))
                .collect(),
        ),
    );
    Value::Object(object)
}

fn serialize_groups(groups: &[ExternalToolGroup]) -> Value {
    Value::Array(
        groups
            .iter()
            .filter(|group| !group.tools.is_empty())
            .map(|group| {
                let mut object = Map::new();
                object.insert("name".to_string(), Value::String(group.name.clone()));
                object.insert(
                    "tools".to_string(),
                    Value::Array(group.tools.iter().map(serialize_tool).collect()),
                );
                Value::Object(object)
            })
            .collect(),
    )
}

/// Schema 校验：严格拒绝非法层级/类型；不校验名称非空/重名、组存在性、路径或正则/宏。
fn validate_groups_value(value: &Value) -> Result<(), String> {
    let Some(groups) = value.as_array() else {
        return Err("外部工具列表需要数组".to_string());
    };
    for (group_index, group_value) in groups.iter().enumerate() {
        let group_number = group_index + 1;
        let Some(group) = group_value.as_object() else {
            return Err(format!("外部工具第 {group_number} 组需要对象"));
        };
        let Some(name) = group.get("name") else {
            return Err(format!("外部工具第 {group_number} 组缺少 name"));
        };
        if !name.is_string() {
            return Err(format!("外部工具第 {group_number} 组的 name 需要字符串"));
        }
        let Some(tools) = group.get("tools") else {
            return Err(format!("外部工具第 {group_number} 组缺少 tools"));
        };
        let Some(tools) = tools.as_array() else {
            return Err(format!("外部工具第 {group_number} 组的 tools 需要数组"));
        };
        for (tool_index, tool_value) in tools.iter().enumerate() {
            let tool_number = tool_index + 1;
            let Some(tool) = tool_value.as_object() else {
                return Err(format!(
                    "外部工具第 {group_number} 组第 {tool_number} 项需要对象"
                ));
            };
            for field in [
                "name",
                "description",
                "working_directory",
                "program",
                "parameters",
            ] {
                match tool.get(field) {
                    None | Some(Value::Null) => {}
                    Some(value) if value.is_string() => {}
                    Some(_) => {
                        return Err(format!(
                            "外部工具第 {group_number} 组第 {tool_number} 项的 {field} 需要字符串或 null"
                        ));
                    }
                }
            }
            for field in [
                "enabled",
                "use_console",
                "show_console_on_stdout",
                "show_console_on_stderr",
                "synchronize_after_run",
            ] {
                match tool.get(field) {
                    None => {}
                    Some(value) if value.is_boolean() => {}
                    Some(_) => {
                        return Err(format!(
                            "外部工具第 {group_number} 组第 {tool_number} 项的 {field} 需要布尔值"
                        ));
                    }
                }
            }
            match tool.get("output_filters") {
                None => {}
                Some(Value::Array(filters)) => {
                    if filters.iter().any(|filter| !filter.is_string()) {
                        return Err(format!(
                            "外部工具第 {group_number} 组第 {tool_number} 项的 output_filters 条目必须为字符串"
                        ));
                    }
                }
                Some(_) => {
                    return Err(format!(
                        "外部工具第 {group_number} 组第 {tool_number} 项的 output_filters 需要字符串数组"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_GROUPS),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        validate_groups_value,
    );
}

/// 源码 `Tool.setGroup` + `ToolEditorDialog.getData` 的 `convertString` 语义：
/// 空/纯空白（convertString 后为 null）→ 默认组名；非空白原样保留（不 trim）。
fn normalize_group_name(raw: &str) -> String {
    if raw.trim().is_empty() {
        DEFAULT_GROUP_NAME.to_string()
    } else {
        raw.to_string()
    }
}

/// 源码 `convertString`：`trim().isEmpty()` → null，否则保留原样。
fn normalize_optional_text(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw.to_string())
    }
}

/// 源码 `FileUtil.toSystemIndependentName` + 空白→null（不 trim 非空白文本）。
fn normalize_working_directory(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw.replace('\\', "/"))
    }
}

/// 源码 `setData` 使用 `FileUtil.toSystemDependentName` 显示工作目录。
fn display_working_directory(stored: &str) -> String {
    if cfg!(windows) {
        stored.replace('/', "\\")
    } else {
        stored.to_string()
    }
}

/// 源码 `StringUtil.split(s, MacKeymapUtil.RETURN)`（默认排除空串、不 trim）；keyide 单行输入
/// 以 `⏎` 分隔，同时等价接受粘贴的换行符。
fn split_output_filters(text: &str) -> Vec<String> {
    text.split(|ch| matches!(ch, FILTER_SEPARATOR | '\n' | '\r'))
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// 源码 `validateOutputFilterField`：取原文分割，每段必须含 `$FILE_PATH$`；空文本有效，
/// 纯空白/仅含空段的文本按原文保留空白段并因缺宏报错。
fn output_filters_valid(text: &str) -> bool {
    split_output_filters(text)
        .iter()
        .all(|segment| segment.contains(FILE_PATH_MACRO))
}

/// 源码 `getData`：先对整段文本 `.trim()` 再分割（段内不 trim）。
fn parse_output_filters(text: &str) -> Vec<String> {
    split_output_filters(text.trim())
}

fn output_filters_text(filters: &[String]) -> String {
    filters.join("\u{23CE}")
}

fn group_choices(groups: &[ExternalToolGroup]) -> Vec<String> {
    let mut choices = Vec::new();
    for group in groups {
        if !choices.contains(&group.name) {
            choices.push(group.name.clone());
        }
    }
    choices
}

fn group_check_state(group: &ExternalToolGroup) -> controls::CheckState {
    if group.tools.is_empty() {
        return controls::CheckState::Off;
    }
    let enabled = group.tools.iter().filter(|tool| tool.enabled).count();
    if enabled == 0 {
        controls::CheckState::Off
    } else if enabled == group.tools.len() {
        controls::CheckState::On
    } else {
        controls::CheckState::Partial
    }
}

fn group_check_state_text(state: controls::CheckState) -> &'static str {
    match state {
        controls::CheckState::On => "on",
        controls::CheckState::Partial => "partial",
        controls::CheckState::Off => "off",
    }
}

struct ExternalToolDialogState {
    mode: ExternalToolDialogMode,
    edit_target: Option<(usize, usize)>,
    name_input: Entity<InputState>,
    group_input: Entity<InputState>,
    description_input: Entity<InputState>,
    program_input: Entity<InputState>,
    arguments_input: Entity<InputState>,
    working_directory_input: Entity<InputState>,
    output_filters_input: Entity<InputState>,
    enabled: bool,
    use_console: bool,
    show_console_on_stdout: bool,
    show_console_on_stderr: bool,
    synchronize_after_run: bool,
    group_open: bool,
    advanced_expanded: bool,
    name_touched: bool,
    filter_touched: bool,
    _subscriptions: Vec<Subscription>,
}

fn dialog_name_error(dialog: &ExternalToolDialogState, cx: &App) -> Option<&'static str> {
    if dialog.name_touched && dialog.name_input.read(cx).value().trim().is_empty() {
        Some(NAME_ERROR)
    } else {
        None
    }
}

fn dialog_filter_error(dialog: &ExternalToolDialogState, cx: &App) -> Option<&'static str> {
    let filters = dialog.output_filters_input.read(cx).value().to_string();
    if dialog.filter_touched && !output_filters_valid(&filters) {
        Some(FILTER_ERROR)
    } else {
        None
    }
}

/// 外部工具页草稿状态。
pub(super) struct ExternalToolsUiState {
    groups: Vec<ExternalToolGroup>,
    baseline_groups: Vec<ExternalToolGroup>,
    selected: Option<ExternalToolSelection>,
    collapsed_groups: HashSet<String>,
    dialog: Option<ExternalToolDialogState>,
    confirm_delete: Option<ExternalToolSelection>,
    advanced_expanded: bool,
    list_scroll: keyide_ui::api::kit::ScrollHandle,
    dialog_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl ExternalToolsUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let groups = load_groups(settings);
        let selected = if groups.is_empty() {
            None
        } else {
            Some(ExternalToolSelection::Group(0))
        };
        let _ = (window, cx);
        Self {
            baseline_groups: groups.clone(),
            groups,
            selected,
            collapsed_groups: HashSet::new(),
            dialog: None,
            confirm_delete: None,
            advanced_expanded: false,
            list_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            dialog_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        match &self.dialog {
            Some(dialog) => vec![
                dialog.name_input.clone(),
                dialog.group_input.clone(),
                dialog.description_input.clone(),
                dialog.program_input.clone(),
                dialog.arguments_input.clone(),
                dialog.working_directory_input.clone(),
                dialog.output_filters_input.clone(),
            ],
            None => Vec::new(),
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        let _ = cx;
        self.groups != self.baseline_groups
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let _ = cx;
        validate_groups_value(&serialize_groups(&self.groups))
            .map_err(|error| format!("外部工具设置无效: {error}"))
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        vec![(
            storage_key(KEY_GROUPS),
            SettingScope::Application,
            serialize_groups(&self.groups),
        )]
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let _ = cx;
        self.baseline_groups = self.groups.clone();
        self.dialog = None;
        self.confirm_delete = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let groups = load_groups(settings);
        self.groups = groups.clone();
        self.baseline_groups = groups;
        self.selected = if self.groups.is_empty() {
            None
        } else {
            Some(ExternalToolSelection::Group(0))
        };
        self.collapsed_groups.clear();
        self.dialog = None;
        self.confirm_delete = None;
        let _ = (window, cx);
    }

    fn resolved_selection(&self) -> Option<ExternalToolSelection> {
        match self.selected {
            Some(ExternalToolSelection::Group(group)) if group < self.groups.len() => {
                Some(ExternalToolSelection::Group(group))
            }
            Some(ExternalToolSelection::Tool(group, tool))
                if self
                    .groups
                    .get(group)
                    .is_some_and(|entry| tool < entry.tools.len()) =>
            {
                Some(ExternalToolSelection::Tool(group, tool))
            }
            _ => None,
        }
    }

    fn selected_tool(&self) -> Option<(usize, usize)> {
        match self.resolved_selection() {
            Some(ExternalToolSelection::Tool(group, tool)) => Some((group, tool)),
            _ => None,
        }
    }

    fn action_enabled(&self, action: &str) -> Option<bool> {
        if action == "add" {
            return Some(true);
        }
        if !matches!(action, "remove" | "edit" | "copy" | "move_up" | "move_down") {
            return None;
        }
        let selection = self.resolved_selection();
        let enabled = match (action, selection) {
            (_, None) => false,
            ("remove", Some(_)) => true,
            ("edit" | "copy", Some(ExternalToolSelection::Tool(_, _))) => true,
            ("edit" | "copy", Some(ExternalToolSelection::Group(_))) => false,
            ("move_up", Some(ExternalToolSelection::Group(group))) => group > 0,
            ("move_up", Some(ExternalToolSelection::Tool(_, tool))) => tool > 0,
            ("move_down", Some(ExternalToolSelection::Group(group))) => {
                group + 1 < self.groups.len()
            }
            ("move_down", Some(ExternalToolSelection::Tool(group, tool))) => self
                .groups
                .get(group)
                .is_some_and(|entry| tool + 1 < entry.tools.len()),
            _ => false,
        };
        Some(enabled)
    }
}

/// 本页输入框均只存在于应用内弹层中，弹层在打开时按需创建并订阅（见 `external_tools_open_dialog`）。
pub(super) fn watch_inputs(
    _state: &ExternalToolsUiState,
    _cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    Vec::new()
}

impl IdeaSettingsPages {
    pub(super) fn external_tools_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> ExternalToolsUiState {
        ExternalToolsUiState::new(settings, window, cx)
    }

    fn external_tools_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn external_tools_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.external_tools_settings();
        self.external_tools_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn external_tools_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.external_tools_ui.build_updates(cx)
    }

    pub(super) fn external_tools_mark_saved(&mut self, cx: &App) {
        self.external_tools_ui.mark_saved(cx);
    }

    pub(super) fn external_tools_dirty(&self, cx: &App) -> bool {
        self.external_tools_ui.is_dirty(cx)
    }

    pub(super) fn external_tools_validate(&self, cx: &App) -> Result<(), String> {
        self.external_tools_ui.validate(cx)
    }

    pub fn external_tools_is_dirty(&self, cx: &App) -> bool {
        self.external_tools_ui.is_dirty(cx)
    }

    pub fn external_tools_group_count(&self) -> usize {
        self.external_tools_ui.groups.len()
    }

    pub fn external_tools_group_name(&self, group: usize) -> Option<String> {
        self.external_tools_ui
            .groups
            .get(group)
            .map(|entry| entry.name.clone())
    }

    pub fn external_tools_tool_count(&self, group: usize) -> usize {
        self.external_tools_ui
            .groups
            .get(group)
            .map(|entry| entry.tools.len())
            .unwrap_or(0)
    }

    /// 指定组内工具名称列表（按树中顺序；组不存在返回空）。
    pub fn external_tools_tool_names(&self, group: usize) -> Vec<String> {
        self.external_tools_ui
            .groups
            .get(group)
            .map(|entry| {
                entry
                    .tools
                    .iter()
                    .map(|tool| tool.name.clone().unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 工具完整快照，元组顺序：name, description, enabled, use_console,
    /// show_console_on_stdout, show_console_on_stderr, synchronize_after_run,
    /// working_directory, program, parameters, output_filters。
    #[allow(clippy::type_complexity)]
    pub fn external_tools_tool_snapshot(
        &self,
        group: usize,
        tool: usize,
    ) -> Option<(
        Option<String>,
        Option<String>,
        bool,
        bool,
        bool,
        bool,
        bool,
        Option<String>,
        Option<String>,
        Option<String>,
        Vec<String>,
    )> {
        let tool = self.external_tools_ui.groups.get(group)?.tools.get(tool)?;
        Some((
            tool.name.clone(),
            tool.description.clone(),
            tool.enabled,
            tool.use_console,
            tool.show_console_on_stdout,
            tool.show_console_on_stderr,
            tool.synchronize_after_run,
            tool.working_directory.clone(),
            tool.program.clone(),
            tool.parameters.clone(),
            tool.output_filters.clone(),
        ))
    }

    pub fn external_tools_tool_enabled(&self, group: usize, tool: usize) -> Option<bool> {
        self.external_tools_ui
            .groups
            .get(group)?
            .tools
            .get(tool)
            .map(|entry| entry.enabled)
    }

    /// 读取工具可选字符串字段（`name` / `description` / `working_directory` /
    /// `program` / `parameters`）；字段为 null/缺失或索引无效返回 None。
    pub fn external_tools_tool_field(
        &self,
        group: usize,
        tool: usize,
        field: &str,
    ) -> Option<String> {
        let tool = self.external_tools_ui.groups.get(group)?.tools.get(tool)?;
        match field {
            "name" => tool.name.clone(),
            "description" => tool.description.clone(),
            "working_directory" => tool.working_directory.clone(),
            "program" => tool.program.clone(),
            "parameters" => tool.parameters.clone(),
            _ => None,
        }
    }

    pub fn external_tools_tool_output_filters(&self, group: usize, tool: usize) -> Vec<String> {
        self.external_tools_ui
            .groups
            .get(group)
            .and_then(|entry| entry.tools.get(tool))
            .map(|entry| entry.output_filters.clone())
            .unwrap_or_default()
    }

    /// 当前选中：`(group, Some(tool))` 为工具行，`(group, None)` 为组行。
    pub fn external_tools_selected(&self) -> Option<(usize, Option<usize>)> {
        match self.external_tools_ui.resolved_selection() {
            Some(ExternalToolSelection::Group(group)) => Some((group, None)),
            Some(ExternalToolSelection::Tool(group, tool)) => Some((group, Some(tool))),
            None => None,
        }
    }

    pub fn external_tools_selected_group(&self) -> Option<usize> {
        self.external_tools_selected().map(|(group, _)| group)
    }

    pub fn external_tools_selected_tool(&self) -> Option<(usize, usize)> {
        self.external_tools_ui.selected_tool()
    }

    /// 工具栏动作启用态：`add` / `remove` / `edit` / `move_up` / `move_down` / `copy`。
    pub fn external_tools_action_enabled(&self, action: &str) -> Option<bool> {
        self.external_tools_ui.action_enabled(action)
    }

    /// 组复选框聚合态：`on`（全启用）/ `partial`（混合）/ `off`（全禁用）。
    pub fn external_tools_group_check_state(&self, group: usize) -> Option<&'static str> {
        self.external_tools_ui
            .groups
            .get(group)
            .map(|entry| group_check_state_text(group_check_state(entry)))
    }

    pub fn external_tools_dialog_open(&self) -> bool {
        self.external_tools_ui.dialog.is_some()
    }

    /// 弹层模式：`add` / `edit` / `copy`。
    pub fn external_tools_dialog_mode(&self) -> Option<&'static str> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.mode.id())
    }

    pub fn external_tools_dialog_title(&self) -> Option<&'static str> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.mode.title())
    }

    pub fn external_tools_dialog_advanced_expanded(&self) -> bool {
        self.external_tools_ui
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.advanced_expanded)
    }

    pub fn external_tools_dialog_use_console(&self) -> Option<bool> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.use_console)
    }

    pub fn external_tools_dialog_show_stdout(&self) -> Option<bool> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.show_console_on_stdout)
    }

    pub fn external_tools_dialog_show_stderr(&self) -> Option<bool> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.show_console_on_stderr)
    }

    pub fn external_tools_dialog_synchronize_after_run(&self) -> Option<bool> {
        self.external_tools_ui
            .dialog
            .as_ref()
            .map(|dialog| dialog.synchronize_after_run)
    }

    pub fn external_tools_dialog_name_error(&self, cx: &App) -> Option<String> {
        let dialog = self.external_tools_ui.dialog.as_ref()?;
        dialog_name_error(dialog, cx).map(str::to_string)
    }

    pub fn external_tools_dialog_filter_error(&self, cx: &App) -> Option<String> {
        let dialog = self.external_tools_ui.dialog.as_ref()?;
        dialog_filter_error(dialog, cx).map(str::to_string)
    }

    pub fn external_tools_dialog_error(&self, cx: &App) -> Option<String> {
        self.external_tools_dialog_name_error(cx)
            .or_else(|| self.external_tools_dialog_filter_error(cx))
    }

    /// 弹层输入框：`name` / `group` / `description` / `program` / `arguments` /
    /// `working_directory` / `output_filters`（同时接受 `dialog_` 前缀与 `working_dir`、
    /// `filters` 别名）。
    pub fn external_tools_input(&self, field: &str) -> Option<Entity<InputState>> {
        let dialog = self.external_tools_ui.dialog.as_ref()?;
        match field {
            "name" | "dialog_name" => Some(dialog.name_input.clone()),
            "group" | "dialog_group" => Some(dialog.group_input.clone()),
            "description" | "dialog_description" => Some(dialog.description_input.clone()),
            "program" | "dialog_program" => Some(dialog.program_input.clone()),
            "arguments" | "dialog_arguments" => Some(dialog.arguments_input.clone()),
            "working_directory" | "working_dir" | "dialog_working_directory" => {
                Some(dialog.working_directory_input.clone())
            }
            "output_filters" | "filters" | "dialog_output_filters" => {
                Some(dialog.output_filters_input.clone())
            }
            _ => None,
        }
    }

    pub fn external_tools_confirm_open(&self) -> bool {
        self.external_tools_ui.confirm_delete.is_some()
    }

    fn external_tools_group_row_click(&mut self, group: usize, cx: &mut Context<Self>) {
        if group < self.external_tools_ui.groups.len() {
            self.external_tools_ui.selected = Some(ExternalToolSelection::Group(group));
            cx.notify();
        }
    }

    fn external_tools_tool_row_click(
        &mut self,
        group: usize,
        tool: usize,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.external_tools_ui.groups.get(group) else {
            return;
        };
        if tool >= entry.tools.len() {
            return;
        }
        self.external_tools_ui.selected = Some(ExternalToolSelection::Tool(group, tool));
        if clicks >= 2 && self.external_tools_ui.dialog.is_none() {
            self.external_tools_open_dialog(ExternalToolDialogMode::Edit, window, cx);
        } else {
            cx.notify();
        }
    }

    fn external_tools_toggle_group_collapsed(&mut self, group: usize, cx: &mut Context<Self>) {
        let Some(name) = self
            .external_tools_ui
            .groups
            .get(group)
            .map(|entry| entry.name.clone())
        else {
            return;
        };
        if !self.external_tools_ui.collapsed_groups.remove(&name) {
            self.external_tools_ui.collapsed_groups.insert(name);
        }
        cx.notify();
    }

    fn external_tools_toggle_tool_enabled(
        &mut self,
        group: usize,
        tool: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(entry_tool) = self
            .external_tools_ui
            .groups
            .get_mut(group)
            .and_then(|entry| entry.tools.get_mut(tool))
        else {
            return;
        };
        entry_tool.enabled = !entry_tool.enabled;
        self.external_tools_ui.selected = Some(ExternalToolSelection::Tool(group, tool));
        cx.notify();
    }

    fn external_tools_toggle_group_enabled(&mut self, group: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.external_tools_ui.groups.get_mut(group) else {
            return;
        };
        let all_enabled = !entry.tools.is_empty() && entry.tools.iter().all(|tool| tool.enabled);
        let next = !all_enabled;
        for tool in &mut entry.tools {
            tool.enabled = next;
        }
        self.external_tools_ui.selected = Some(ExternalToolSelection::Group(group));
        cx.notify();
    }

    fn external_tools_move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(selection) = self.external_tools_ui.resolved_selection() else {
            return;
        };
        match selection {
            ExternalToolSelection::Group(group) => {
                let target = group as isize + delta;
                if target < 0 || target as usize >= self.external_tools_ui.groups.len() {
                    return;
                }
                let target = target as usize;
                self.external_tools_ui.groups.swap(group, target);
                self.external_tools_ui.selected = Some(ExternalToolSelection::Group(target));
            }
            ExternalToolSelection::Tool(group, tool) => {
                let Some(entry) = self.external_tools_ui.groups.get_mut(group) else {
                    return;
                };
                let target = tool as isize + delta;
                if target < 0 || target as usize >= entry.tools.len() {
                    return;
                }
                let target = target as usize;
                entry.tools.swap(tool, target);
                self.external_tools_ui.selected = Some(ExternalToolSelection::Tool(group, target));
            }
        }
        cx.notify();
    }

    fn external_tools_open_delete_confirm(&mut self, cx: &mut Context<Self>) {
        if self.external_tools_ui.dialog.is_some()
            || self.external_tools_ui.confirm_delete.is_some()
        {
            return;
        }
        let Some(selection) = self.external_tools_ui.resolved_selection() else {
            return;
        };
        self.external_tools_ui.confirm_delete = Some(selection);
        cx.notify();
    }

    fn external_tools_cancel_delete_confirm(&mut self, cx: &mut Context<Self>) {
        self.external_tools_ui.confirm_delete = None;
        cx.notify();
    }

    fn external_tools_confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.external_tools_ui.confirm_delete.take() else {
            return;
        };
        match selection {
            ExternalToolSelection::Tool(group, tool) => {
                if let Some(entry) = self.external_tools_ui.groups.get_mut(group)
                    && tool < entry.tools.len()
                {
                    entry.tools.remove(tool);
                }
                if self
                    .external_tools_ui
                    .groups
                    .get(group)
                    .is_some_and(|entry| entry.tools.is_empty())
                {
                    let name = self.external_tools_ui.groups.remove(group).name;
                    self.external_tools_ui.collapsed_groups.remove(&name);
                }
                self.external_tools_ui.selected = None;
            }
            ExternalToolSelection::Group(group) => {
                if group < self.external_tools_ui.groups.len() {
                    let name = self.external_tools_ui.groups.remove(group).name;
                    self.external_tools_ui.collapsed_groups.remove(&name);
                }
                self.external_tools_ui.selected = None;
            }
        }
        cx.notify();
    }

    fn external_tools_cancel_dialog(&mut self, cx: &mut Context<Self>) {
        self.external_tools_ui.dialog = None;
        cx.notify();
    }

    fn external_tools_toggle_advanced(&mut self, cx: &mut Context<Self>) {
        let next = !self.external_tools_ui.advanced_expanded;
        self.external_tools_ui.advanced_expanded = next;
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut() {
            dialog.advanced_expanded = next;
        }
        cx.notify();
    }

    fn external_tools_toggle_group_dropdown(&mut self, cx: &mut Context<Self>) {
        let has_choices = !group_choices(&self.external_tools_ui.groups).is_empty();
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut() {
            dialog.group_open = if dialog.group_open {
                false
            } else {
                has_choices
            };
        }
        cx.notify();
    }

    fn external_tools_pick_group(
        &mut self,
        choice: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.external_tools_ui.dialog.as_mut() else {
            return;
        };
        dialog.group_input.update(cx, |input, cx| {
            input.set_value(choice, window, cx);
        });
        dialog.group_open = false;
        cx.notify();
    }

    fn external_tools_toggle_dialog_synchronize(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut() {
            dialog.synchronize_after_run = !dialog.synchronize_after_run;
        }
        cx.notify();
    }

    fn external_tools_toggle_dialog_use_console(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut() {
            dialog.use_console = !dialog.use_console;
        }
        cx.notify();
    }

    fn external_tools_toggle_dialog_stdout(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut()
            && dialog.use_console
        {
            dialog.show_console_on_stdout = !dialog.show_console_on_stdout;
        }
        cx.notify();
    }

    fn external_tools_toggle_dialog_stderr(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.external_tools_ui.dialog.as_mut()
            && dialog.use_console
        {
            dialog.show_console_on_stderr = !dialog.show_console_on_stderr;
        }
        cx.notify();
    }

    fn external_tools_open_dialog(
        &mut self,
        mode: ExternalToolDialogMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.external_tools_ui.dialog.is_some()
            || self.external_tools_ui.confirm_delete.is_some()
        {
            return;
        }
        let (tool, group_name, edit_target) = match mode {
            ExternalToolDialogMode::Add => (
                ExternalTool::new_default(),
                DEFAULT_GROUP_NAME.to_string(),
                None,
            ),
            ExternalToolDialogMode::Edit | ExternalToolDialogMode::Copy => {
                let Some((group, tool_index)) = self.external_tools_ui.selected_tool() else {
                    return;
                };
                let Some(entry) = self.external_tools_ui.groups.get(group) else {
                    return;
                };
                let Some(selected_tool) = entry.tools.get(tool_index) else {
                    return;
                };
                let edit_target = if mode == ExternalToolDialogMode::Edit {
                    Some((group, tool_index))
                } else {
                    None
                };
                (selected_tool.clone(), entry.name.clone(), edit_target)
            }
        };

        let name_value = tool.name.clone().unwrap_or_default();
        let group_value = group_name;
        let description_value = tool.description.clone().unwrap_or_default();
        let program_value = tool.program.clone().unwrap_or_default();
        let arguments_value = tool.parameters.clone().unwrap_or_default();
        let working_directory_value = tool
            .working_directory
            .as_deref()
            .map(display_working_directory)
            .unwrap_or_default();
        let output_filters_value = output_filters_text(&tool.output_filters);

        let name_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(name_value)));
        let group_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(group_value)));
        let description_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(description_value))
        });
        let program_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(program_value)));
        let arguments_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(arguments_value))
        });
        let working_directory_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(working_directory_value))
        });
        let output_filters_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(output_filters_value))
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(
            cx.subscribe(&name_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(dialog) = this.external_tools_ui.dialog.as_mut() {
                        dialog.name_touched = true;
                    }
                    cx.notify();
                }
            }),
        );
        subscriptions.push(cx.subscribe(
            &output_filters_input,
            |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(dialog) = this.external_tools_ui.dialog.as_mut() {
                        dialog.filter_touched = true;
                    }
                    cx.notify();
                }
            },
        ));
        for input in [
            &group_input,
            &description_input,
            &program_input,
            &arguments_input,
            &working_directory_input,
        ] {
            subscriptions.push(cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }

        let name_focus = name_input.read(cx).focus_handle(cx);
        window.focus(&name_focus, cx);

        let advanced_expanded = self.external_tools_ui.advanced_expanded;
        self.external_tools_ui.dialog = Some(ExternalToolDialogState {
            mode,
            edit_target,
            name_input,
            group_input,
            description_input,
            program_input,
            arguments_input,
            working_directory_input,
            output_filters_input,
            enabled: tool.enabled,
            use_console: tool.use_console,
            show_console_on_stdout: tool.show_console_on_stdout,
            show_console_on_stderr: tool.show_console_on_stderr,
            synchronize_after_run: tool.synchronize_after_run,
            group_open: false,
            advanced_expanded,
            name_touched: false,
            filter_touched: false,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn external_tools_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.external_tools_ui.dialog.as_ref() else {
            return;
        };
        let name_raw = dialog.name_input.read(cx).value().to_string();
        let filter_raw = dialog.output_filters_input.read(cx).value().to_string();
        let name_invalid = name_raw.trim().is_empty();
        let filter_invalid = !output_filters_valid(&filter_raw);
        if name_invalid || filter_invalid {
            if let Some(dialog) = self.external_tools_ui.dialog.as_mut() {
                dialog.name_touched = true;
                dialog.filter_touched = true;
                if filter_invalid {
                    dialog.advanced_expanded = true;
                }
            }
            if filter_invalid {
                self.external_tools_ui.advanced_expanded = true;
            }
            cx.notify();
            return;
        }

        let mode = dialog.mode;
        let edit_target = dialog.edit_target;
        let group_raw = dialog.group_input.read(cx).value().to_string();
        let description_raw = dialog.description_input.read(cx).value().to_string();
        let program_raw = dialog.program_input.read(cx).value().to_string();
        let arguments_raw = dialog.arguments_input.read(cx).value().to_string();
        let working_directory_raw = dialog.working_directory_input.read(cx).value().to_string();
        let new_tool = ExternalTool {
            name: Some(name_raw),
            description: normalize_optional_text(&description_raw),
            enabled: dialog.enabled,
            use_console: dialog.use_console,
            show_console_on_stdout: dialog.show_console_on_stdout,
            show_console_on_stderr: dialog.show_console_on_stderr,
            synchronize_after_run: dialog.synchronize_after_run,
            working_directory: normalize_working_directory(&working_directory_raw),
            program: normalize_optional_text(&program_raw),
            parameters: normalize_optional_text(&arguments_raw),
            output_filters: parse_output_filters(&filter_raw),
        };
        let group_name = normalize_group_name(&group_raw);
        self.external_tools_ui.dialog = None;

        let groups = &mut self.external_tools_ui.groups;
        match mode {
            ExternalToolDialogMode::Add | ExternalToolDialogMode::Copy => {
                let target_group = match groups.iter().position(|entry| entry.name == group_name) {
                    Some(index) => index,
                    None => {
                        groups.push(ExternalToolGroup {
                            name: group_name.clone(),
                            tools: Vec::new(),
                        });
                        groups.len() - 1
                    }
                };
                groups[target_group].tools.push(new_tool);
                let tool_index = groups[target_group].tools.len() - 1;
                self.external_tools_ui.collapsed_groups.remove(&group_name);
                self.external_tools_ui.selected =
                    Some(ExternalToolSelection::Tool(target_group, tool_index));
            }
            ExternalToolDialogMode::Edit => {
                let Some((old_group, old_tool)) = edit_target else {
                    cx.notify();
                    return;
                };
                if old_group >= groups.len() || old_tool >= groups[old_group].tools.len() {
                    cx.notify();
                    return;
                }
                let old_group_name = groups[old_group].name.clone();
                if old_group_name == group_name {
                    groups[old_group].tools[old_tool] = new_tool;
                    self.external_tools_ui.collapsed_groups.remove(&group_name);
                    self.external_tools_ui.selected =
                        Some(ExternalToolSelection::Tool(old_group, old_tool));
                } else {
                    groups[old_group].tools.remove(old_tool);
                    if groups[old_group].tools.is_empty() {
                        let removed_name = groups.remove(old_group).name;
                        self.external_tools_ui
                            .collapsed_groups
                            .remove(&removed_name);
                    }
                    let target_group =
                        match groups.iter().position(|entry| entry.name == group_name) {
                            Some(index) => index,
                            None => {
                                groups.push(ExternalToolGroup {
                                    name: group_name.clone(),
                                    tools: Vec::new(),
                                });
                                groups.len() - 1
                            }
                        };
                    groups[target_group].tools.push(new_tool);
                    let tool_index = groups[target_group].tools.len() - 1;
                    self.external_tools_ui.collapsed_groups.remove(&group_name);
                    self.external_tools_ui.selected =
                        Some(ExternalToolSelection::Tool(target_group, tool_index));
                }
            }
        }
        cx.notify();
    }

    fn external_tools_icon_button(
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

    fn external_tools_plus_icon(color: Hsla) -> AnyElement {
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

    fn external_tools_minus_icon(color: Hsla) -> AnyElement {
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

    fn external_tools_pencil_icon(color: Hsla) -> AnyElement {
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

    fn external_tools_arrow_icon(svg: &'static [u8], color: Hsla) -> AnyElement {
        div()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(svg)
                    .size(px(16.))
                    .text_color(color),
            )
            .into_any_element()
    }

    fn external_tools_copy_icon(color: Hsla) -> AnyElement {
        div()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(COPY_SVG)
                    .size(px(16.))
                    .text_color(color),
            )
            .into_any_element()
    }

    fn external_tools_confirm_overlay(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.external_tools_ui.confirm_delete?;
        let weak_cancel = cx.weak_entity();
        let weak_ok = cx.weak_entity();
        let weak_backdrop = cx.weak_entity();
        let panel = div()
            .id("settings-external-tools-confirm")
            .test_support()
            .absolute()
            .left(px(CONFIRM_LEFT))
            .top(px(CONFIRM_TOP))
            .w(px(CONFIRM_WIDTH))
            .h(px(CONFIRM_HEIGHT))
            .p(px(DIALOG_PADDING))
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
                    .id("settings-external-tools-confirm-title")
                    .aria_label(CONFIRM_TITLE)
                    .test_support()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(CONFIRM_TITLE),
            )
            .child(
                div()
                    .id("settings-external-tools-confirm-message")
                    .aria_label(CONFIRM_MESSAGE)
                    .test_support()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(CONFIRM_MESSAGE),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-external-tools-confirm-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_cancel.update(cx, |this, cx| {
                                this.external_tools_cancel_delete_confirm(cx);
                            });
                        },
                    ))
                    .child(controls::outline_button(
                        "settings-external-tools-confirm-ok",
                        "确定",
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_ok.update(cx, |this, cx| {
                                this.external_tools_confirm_delete(cx);
                            });
                        },
                    )),
            );

        Some(
            div()
                .id("settings-external-tools-confirm-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(
                    div()
                        .id("settings-external-tools-confirm-backdrop")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size_full()
                        .occlude()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_backdrop.update(cx, |this, cx| {
                                this.external_tools_cancel_delete_confirm(cx);
                            });
                        }),
                )
                .child(panel)
                .into_any_element(),
        )
    }

    fn external_tools_dialog_checkbox_row(
        id: &'static str,
        label: &'static str,
        checked: bool,
        enabled: bool,
        indented: bool,
        s: &Settings,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        div()
            .h(px(18.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .when(indented, |this| this.pl(px(20.)))
            .child(controls::checkbox_box(
                SharedString::from(id),
                checked,
                enabled,
                s,
                on_toggle,
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if enabled { s.text } else { s.text_disabled })
                    .whitespace_nowrap()
                    .child(label),
            )
            .into_any_element()
    }

    fn external_tools_dialog_overlay(
        &self,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.external_tools_ui.dialog.as_ref()?;
        let name_error = dialog_name_error(dialog, cx);
        let filter_error = dialog_filter_error(dialog, cx);
        let choices = group_choices(&self.external_tools_ui.groups);
        let dialog_scroll = &self.external_tools_ui.dialog_scroll;

        let name_input = Input::new(&dialog.name_input)
            .aria_label("工具名称")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(if name_error.is_some() {
                s.error
            } else {
                s.input_border
            })
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let group_input = Input::new(&dialog.group_input)
            .aria_label("工具分组")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let description_input = Input::new(&dialog.description_input)
            .aria_label("工具描述")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let program_input = Input::new(&dialog.program_input)
            .aria_label("外部工具程序")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let arguments_input = Input::new(&dialog.arguments_input)
            .aria_label("外部工具实参")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let working_directory_input = Input::new(&dialog.working_directory_input)
            .aria_label("外部工具工作目录")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let output_filters_input = Input::new(&dialog.output_filters_input)
            .aria_label("输出筛选器")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(if filter_error.is_some() {
                s.error
            } else {
                s.input_border
            })
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));

        let label = |id: &'static str, text: &'static str| -> AnyElement {
            div()
                .id(id)
                .test_support()
                .w(px(DIALOG_LABEL_WIDTH))
                .flex_none()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .child(text)
                .into_any_element()
        };
        let row = |label_el: AnyElement, control: AnyElement| -> AnyElement {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(DIALOG_ROW_HEIGHT))
                .w_full()
                .child(label_el)
                .child(control)
                .into_any_element()
        };
        let error_row = |id: &'static str, error: &'static str| -> AnyElement {
            div()
                .id(id)
                .aria_label(error)
                .test_support()
                .h(px(16.))
                .w_full()
                .pl(px(DIALOG_LABEL_WIDTH + 8.))
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(s.error)
                .whitespace_nowrap()
                .child(error)
                .into_any_element()
        };

        let name_row = row(
            label("settings-external-tools-dialog-name-label", NAME_LABEL),
            div()
                .id("settings-external-tools-dialog-name")
                .test_support()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    name_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .into_any_element(),
        );
        let weak_group_toggle = cx.weak_entity();
        let group_row = row(
            label("settings-external-tools-dialog-group-label", GROUP_LABEL),
            div()
                .id("settings-external-tools-dialog-group")
                .test_support()
                .relative()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    group_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .child(
                    div()
                        .id("settings-external-tools-dialog-group-toggle")
                        .aria_label("现有分组")
                        .test_support()
                        .absolute()
                        .right(px(2.))
                        .top(px(2.))
                        .size(px(24.))
                        .rounded(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_group_toggle.update(cx, |this, cx| {
                                this.external_tools_toggle_group_dropdown(cx);
                            });
                        })
                        .child(
                            keyide_ui::api::kit::component::Icon::default()
                                .data(CHEVRON_DOWN_SVG)
                                .size(px(8.))
                                .text_color(s.text_secondary),
                        ),
                )
                .into_any_element(),
        );
        let description_row = row(
            label(
                "settings-external-tools-dialog-description-label",
                DESCRIPTION_LABEL,
            ),
            div()
                .id("settings-external-tools-dialog-description")
                .test_support()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    description_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .into_any_element(),
        );
        let section_header = div()
            .id("settings-external-tools-dialog-section-tools")
            .aria_label(TOOL_SETTINGS_LABEL)
            .test_support()
            .h(px(16.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(TOOL_SETTINGS_LABEL),
            )
            .child(div().flex_1().h(px(1.)).bg(s.menu_border))
            .into_any_element();
        let program_row = row(
            label(
                "settings-external-tools-dialog-program-label",
                PROGRAM_LABEL,
            ),
            div()
                .id("settings-external-tools-dialog-program")
                .test_support()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    program_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .into_any_element(),
        );
        let arguments_row = row(
            label(
                "settings-external-tools-dialog-arguments-label",
                ARGUMENTS_LABEL,
            ),
            div()
                .id("settings-external-tools-dialog-arguments")
                .test_support()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    arguments_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .into_any_element(),
        );
        let working_directory_row = row(
            label(
                "settings-external-tools-dialog-working-directory-label",
                WORKING_DIRECTORY_LABEL,
            ),
            div()
                .id("settings-external-tools-dialog-working-directory")
                .test_support()
                .flex_1()
                .h(px(DIALOG_ROW_HEIGHT))
                .child(keyide_ui::api::kit::Styled::h(
                    working_directory_input,
                    px(DIALOG_ROW_HEIGHT),
                ))
                .into_any_element(),
        );

        let weak_advanced = cx.weak_entity();
        let advanced_header = div()
            .id("settings-external-tools-dialog-advanced")
            .aria_label(ADVANCED_LABEL)
            .test_support()
            .h(px(24.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, _, cx| {
                let _ = weak_advanced.update(cx, |this, cx| {
                    this.external_tools_toggle_advanced(cx);
                });
            })
            .child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(if dialog.advanced_expanded {
                        CHEVRON_DOWN_SVG
                    } else {
                        CHEVRON_RIGHT_SVG
                    })
                    .size(px(8.))
                    .text_color(s.text_secondary),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child(ADVANCED_LABEL),
            )
            .into_any_element();

        let mut panel = div()
            .id("settings-external-tools-dialog")
            .test_support()
            .absolute()
            .left(px(DIALOG_LEFT))
            .top(px(DIALOG_TOP))
            .w(px(DIALOG_WIDTH))
            .h(px(DIALOG_HEIGHT))
            .p(px(DIALOG_PADDING))
            .rounded(px(6.))
            .border_1()
            .border_color(s.menu_border)
            .bg(s.menu_bg)
            .flex()
            .flex_col()
            .gap(px(DIALOG_GAP))
            .occlude()
            .child(
                div()
                    .id("settings-external-tools-dialog-title")
                    .aria_label(dialog.mode.title())
                    .test_support()
                    .h(px(16.))
                    .w_full()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(dialog.mode.title()),
            )
            .child(name_row);
        if let Some(error) = name_error {
            panel = panel.child(error_row(
                "settings-external-tools-dialog-name-error",
                error,
            ));
        }
        panel = panel
            .child(group_row)
            .child(description_row)
            .child(section_header)
            .child(program_row)
            .child(arguments_row)
            .child(working_directory_row)
            .child(advanced_header);

        if dialog.advanced_expanded {
            let weak_sync = cx.weak_entity();
            let sync_row = Self::external_tools_dialog_checkbox_row(
                "settings-external-tools-dialog-sync-checkbox",
                SYNC_LABEL,
                dialog.synchronize_after_run,
                true,
                false,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_sync.update(cx, |this, cx| {
                        this.external_tools_toggle_dialog_synchronize(cx);
                    });
                },
            );
            let weak_console = cx.weak_entity();
            let console_row = Self::external_tools_dialog_checkbox_row(
                "settings-external-tools-dialog-use-console-checkbox",
                USE_CONSOLE_LABEL,
                dialog.use_console,
                true,
                false,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_console.update(cx, |this, cx| {
                        this.external_tools_toggle_dialog_use_console(cx);
                    });
                },
            );
            let weak_stdout = cx.weak_entity();
            let stdout_row = Self::external_tools_dialog_checkbox_row(
                "settings-external-tools-dialog-stdout-checkbox",
                STDOUT_LABEL,
                dialog.show_console_on_stdout,
                dialog.use_console,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_stdout.update(cx, |this, cx| {
                        this.external_tools_toggle_dialog_stdout(cx);
                    });
                },
            );
            let weak_stderr = cx.weak_entity();
            let stderr_row = Self::external_tools_dialog_checkbox_row(
                "settings-external-tools-dialog-stderr-checkbox",
                STDERR_LABEL,
                dialog.show_console_on_stderr,
                dialog.use_console,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_stderr.update(cx, |this, cx| {
                        this.external_tools_toggle_dialog_stderr(cx);
                    });
                },
            );
            let filters_row = row(
                label(
                    "settings-external-tools-dialog-output-filters-label",
                    OUTPUT_FILTERS_LABEL,
                ),
                div()
                    .id("settings-external-tools-dialog-output-filters")
                    .test_support()
                    .flex_1()
                    .h(px(DIALOG_ROW_HEIGHT))
                    .child(keyide_ui::api::kit::Styled::h(
                        output_filters_input,
                        px(DIALOG_ROW_HEIGHT),
                    ))
                    .into_any_element(),
            );
            panel = panel
                .child(sync_row)
                .child(console_row)
                .child(stdout_row)
                .child(stderr_row)
                .child(filters_row);
            if let Some(error) = filter_error {
                panel = panel.child(error_row(
                    "settings-external-tools-dialog-filter-error",
                    error,
                ));
            }
            panel = panel.child(
                div()
                    .id("settings-external-tools-dialog-output-filters-helper")
                    .aria_label(OUTPUT_FILTERS_HELPER)
                    .test_support()
                    .h(px(16.))
                    .w_full()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(s.text_secondary)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(OUTPUT_FILTERS_HELPER),
            );
        }

        let weak_cancel = cx.weak_entity();
        let weak_ok = cx.weak_entity();
        panel = panel.child(div().flex_1()).child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(controls::outline_button(
                    "settings-external-tools-dialog-cancel",
                    "取消",
                    72.,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak_cancel.update(cx, |this, cx| {
                            this.external_tools_cancel_dialog(cx);
                        });
                    },
                ))
                .child(controls::outline_button(
                    "settings-external-tools-dialog-ok",
                    "确定",
                    72.,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak_ok.update(cx, |this, cx| {
                            this.external_tools_confirm_dialog(cx);
                        });
                    },
                )),
        );

        let dropdown: Option<AnyElement> = if dialog.group_open && !choices.is_empty() {
            let current_group = dialog.group_input.read(cx).value().to_string();
            let mut option_rows = div().flex().flex_col().w_full();
            for (index, choice) in choices.iter().enumerate() {
                let is_selected = current_group == *choice;
                let weak = cx.weak_entity();
                let choice_click = choice.clone();
                option_rows = option_rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-external-tools-dialog-group-option-{index}"
                        )))
                        .aria_label(choice.clone())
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
                        .on_click(move |_: &ClickEvent, window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.external_tools_pick_group(choice_click.clone(), window, cx);
                            });
                        })
                        .child(choice.clone()),
                );
            }
            let height =
                ((choices.len() as f32) * ROW_HEIGHT + 10.).min(DIALOG_GROUP_DROPDOWN_MAX_HEIGHT);
            Some(
                div()
                    .id("settings-external-tools-dialog-group-dropdown")
                    .test_support()
                    .absolute()
                    .left(px(DIALOG_GROUP_DROPDOWN_LEFT))
                    .top(px(DIALOG_GROUP_DROPDOWN_TOP))
                    .w(px(DIALOG_GROUP_DROPDOWN_WIDTH))
                    .h(px(height))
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
                                    .id("settings-external-tools-dialog-group-list")
                                    .test_support()
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(dialog_scroll)
                                    .child(option_rows),
                            )
                            .child(
                                keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                                    dialog_scroll,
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
            .id("settings-external-tools-dialog-layer")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(
                div()
                    .id("settings-external-tools-dialog-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .size_full()
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak_backdrop.update(cx, |this, cx| {
                            this.external_tools_cancel_dialog(cx);
                        });
                    }),
            )
            .child(panel);
        if let Some(dropdown) = dropdown {
            layer = layer.child(dropdown);
        }
        Some(layer.into_any_element())
    }

    pub(super) fn external_tools_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.external_tools_ui;
        let add_enabled = state.action_enabled("add").unwrap_or(false);
        let remove_enabled = state.action_enabled("remove").unwrap_or(false);
        let edit_enabled = state.action_enabled("edit").unwrap_or(false);
        let up_enabled = state.action_enabled("move_up").unwrap_or(false);
        let down_enabled = state.action_enabled("move_down").unwrap_or(false);
        let copy_enabled = state.action_enabled("copy").unwrap_or(false);

        let add_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-add",
                "添加外部工具",
                TOOLBAR_BUTTON_LEFT[0],
                add_enabled,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_open_dialog(ExternalToolDialogMode::Add, window, cx);
                    });
                },
                Self::external_tools_plus_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-remove",
                "移除外部工具",
                TOOLBAR_BUTTON_LEFT[1],
                remove_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_open_delete_confirm(cx);
                    });
                },
                Self::external_tools_minus_icon(if remove_enabled {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let edit_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-edit",
                "编辑外部工具",
                TOOLBAR_BUTTON_LEFT[2],
                edit_enabled,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_open_dialog(ExternalToolDialogMode::Edit, window, cx);
                    });
                },
                Self::external_tools_pencil_icon(if edit_enabled {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let up_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-move-up",
                "上移",
                TOOLBAR_BUTTON_LEFT[3],
                up_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_move_selected(-1, cx);
                    });
                },
                Self::external_tools_arrow_icon(
                    MOVE_UP_SVG,
                    if up_enabled {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let down_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-move-down",
                "下移",
                TOOLBAR_BUTTON_LEFT[4],
                down_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_move_selected(1, cx);
                    });
                },
                Self::external_tools_arrow_icon(
                    MOVE_DOWN_SVG,
                    if down_enabled {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let copy_button = {
            let weak = cx.weak_entity();
            Self::external_tools_icon_button(
                "settings-external-tools-copy",
                "复制外部工具",
                TOOLBAR_BUTTON_LEFT[5],
                copy_enabled,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.external_tools_open_dialog(ExternalToolDialogMode::Copy, window, cx);
                    });
                },
                Self::external_tools_copy_icon(if copy_enabled {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let toolbar = div()
            .id("settings-external-tools-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button)
            .child(edit_button)
            .child(up_button)
            .child(down_button)
            .child(copy_button);

        let body: AnyElement = if state.groups.is_empty() {
            div()
                .id("settings-external-tools-body")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .top(px(EMPTY_TEXT_TOP_REL_BODY))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("settings-external-tools-empty")
                                .aria_label(EMPTY_TEXT)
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
            for (group_index, group) in state.groups.iter().enumerate() {
                let collapsed = state.collapsed_groups.contains(&group.name);
                let group_selected =
                    state.selected == Some(ExternalToolSelection::Group(group_index));
                let weak_row = cx.weak_entity();
                let weak_toggle = cx.weak_entity();
                let weak_check = cx.weak_entity();
                let group_check = group_check_state(group);
                let toggle_icon = div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        keyide_ui::api::kit::component::Icon::default()
                            .data(if collapsed {
                                CHEVRON_RIGHT_SVG
                            } else {
                                CHEVRON_DOWN_SVG
                            })
                            .size(px(8.))
                            .text_color(s.text_secondary),
                    )
                    .into_any_element();
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-external-tools-group-{group_index}"
                        )))
                        .aria_label(group.name.clone())
                        .test_support()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .pl(px(4.))
                        .pr(px(8.))
                        .cursor_pointer()
                        .when(group_selected, |this| this.bg(s.row_selected_bg))
                        .when(!group_selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_row.update(cx, |this, cx| {
                                this.external_tools_group_row_click(group_index, cx);
                            });
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-external-tools-group-toggle-{group_index}"
                                )))
                                .aria_label(if collapsed {
                                    "展开分组"
                                } else {
                                    "折叠分组"
                                })
                                .test_support()
                                .size(px(16.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    let _ = weak_toggle.update(cx, |this, cx| {
                                        this.external_tools_toggle_group_collapsed(group_index, cx);
                                    });
                                })
                                .child(toggle_icon),
                        )
                        .child(controls::checkbox_box_state(
                            SharedString::from(format!(
                                "settings-external-tools-group-checkbox-{group_index}"
                            )),
                            group_check,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_check.update(cx, |this, cx| {
                                    this.external_tools_toggle_group_enabled(group_index, cx);
                                });
                            },
                        ))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(s.text)
                                .child(group.name.clone()),
                        ),
                );

                if collapsed {
                    continue;
                }
                for (tool_index, tool) in group.tools.iter().enumerate() {
                    let is_selected = state.selected
                        == Some(ExternalToolSelection::Tool(group_index, tool_index));
                    let weak_tool_row = cx.weak_entity();
                    let weak_tool_check = cx.weak_entity();
                    let display_name = tool.name.clone().unwrap_or_default();
                    rows = rows.child(
                        div()
                            .id(SharedString::from(format!(
                                "settings-external-tools-tool-{group_index}-{tool_index}"
                            )))
                            .aria_label(display_name.clone())
                            .test_support()
                            .h(px(ROW_HEIGHT))
                            .w_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pl(px(24.))
                            .pr(px(8.))
                            .cursor_pointer()
                            .when(is_selected, |this| this.bg(s.row_selected_bg))
                            .when(!is_selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .on_click(move |event: &ClickEvent, window, cx| {
                                let clicks = event.click_count();
                                let _ = weak_tool_row.update(cx, |this, cx| {
                                    this.external_tools_tool_row_click(
                                        group_index,
                                        tool_index,
                                        clicks,
                                        window,
                                        cx,
                                    );
                                });
                            })
                            .child(controls::checkbox_box(
                                SharedString::from(format!(
                                    "settings-external-tools-tool-checkbox-{group_index}-{tool_index}"
                                )),
                                tool.enabled,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_tool_check.update(cx, |this, cx| {
                                        this.external_tools_toggle_tool_enabled(
                                            group_index,
                                            tool_index,
                                            cx,
                                        );
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(s.text)
                                    .child(display_name),
                            ),
                    );
                }
            }
            div()
                .id("settings-external-tools-body")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .id("settings-external-tools-scroll")
                        .test_support()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&state.list_scroll)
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
            .id("settings-external-tools-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(body);

        let dialog_overlay = self.external_tools_dialog_overlay(s, cx);
        let confirm_overlay = self.external_tools_confirm_overlay(s, cx);
        let mut page = div()
            .id("settings-external-tools-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(list_box);
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        if let Some(confirm) = confirm_overlay {
            page = page.child(confirm);
        }
        page.into_any_element()
    }
}
