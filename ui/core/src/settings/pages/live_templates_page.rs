//! 设置窗口「实时模板」页（`editor.live-templates`，源码真值 + 参考几何实现）。
//!
//! 规格来自 `.scratch/specs/editor.live-templates.md` 与 `_ref/intellij-community` 的
//! `LiveTemplatesConfigurable.java` / `TemplateListPanel.java` / `LiveTemplateTree.java` /
//! `LiveTemplateSettingsEditor.java` / `TemplateSettings.java`：
//! - 顶部「默认展开方式」行：固定布局 label `(0,14,131,16)` + 100×28 下拉框 `(138,6)`，
//!   默认 `Tab`，选项 `空格 / Tab / Enter / 自定义…`；
//! - 596×254 树盒 `(0,40)`：1px `#26282C` 边框、24px 工具栏 + 1px 底线、4 个 24×24 槽位
//!   `(2/28/54/80, 41)`（+ 带下拉小三角 / − / 复制 / 还原已删除默认模板；图标按参考
//!   §4.3 逐像素自绘矢量，不复制 JVM 图标资产）；树体 594×227，首行 `(1,70,594,24)`
//!   步进 24，展开箭头 6×8 `(18,78+24i)`、16×16 复选框 `(36,74+24i)`、粗体组名 x=58；
//! - 7px 不可见 Splitter 后详情组件 `(0,301,596,239)`，内容区顶部 10px 空边
//!   `(0,311,596,229)`；空态「未选择任何实时模板」13px #D1D3D9 居中（中心 x≈298）；
//! - 默认模板目录为真实 IDEA Community 默认模板（本机安装 jar 内 Apache-2.0 资源
//!   `liveTemplates/{html_xml,Java,JavaImplicitClass,JavaNormalClassesWithInstanceMain,`
//!   `ShellScript,ShellScriptArray,zen_html,zen_xsl}.xml`，共 7 组 339 个模板：HTML/XML 2、
//!   Java 43 + `Java//…` 子组 4+4、Shell Script 26、Zen HTML 220、Zen XSL 40；隐藏组
//!   `Shell Script Hidden` 不展示）；描述取自中文语言包对应 bundle key。主会话需按
//!   CONVENTIONS §7 在 `THIRD_PARTY_NOTICES.md` 登记该数据来源；
//! - 交互按源码语义：组/模板三态复选框（组级联全部后代模板，模板取消勾选 → `deactivated`）、
//!   展开/折叠、`//` 子组、单选模板显示编辑区、`+` 菜单（实时模板 / 模板组…）、− 删除
//!   （模板选后一项、组递归删除）、复制（key 重置为 `<abbreviation>`）、还原已删除默认模板、
//!   缩写/描述/模板文本编辑、Edit Variables 弹层（解析 `$VAR$`，排除 `END`/`SELECTION*`）、
//!   Expand with（`默认(…) / 空格 / Tab / Enter / 无`）、Reformat、上下文弹层（仅真实注册的
//!   `OTHER`/所有位置）、组名输入弹层、Apply 校验（LangBundle 中文精确文案）、Reset/放弃、
//!   重开读回；Application 作用域 raw key：`idea.settings.editor.live-templates.default_shortcut`
//!   （`SPACE|TAB|ENTER|CUSTOM`，默认 `TAB`）、`...user_templates`、`...deleted_defaults`；
//!   合并视图 = 默认目录 → 删 `deleted_defaults` → 应用 `user_templates`（同键用户优先）→
//!   组名忽略大小写 / 模板 key 忽略大小写排序、空组剔除；Apply 仅写有变化的 key。
//!
//! 运行时与视觉未接线/近似（诚实登记，不宣称像素对齐）：
//! - 实时模板展开引擎、`$VAR$` 宏求值、上下文按文件/offset 判定、可选处理器
//!   （`TemplateOptionalProcessor`）、`ExpandLiveTemplateByTab/Enter` 快捷键与搜索 top-hit
//!   toggle 均未接线；页面只做真实数据管理与持久化；
//! - 参考截图只有初始空态：选中模板后的编辑区、Edit Variables / 组名弹层、上下文弹层、
//!   `+` 菜单无参考截图，布局为源码语义近似；未提供多选（DISCONTIGUOUS）、拖拽换组、
//!   剪贴板 XML 复制粘贴、SpeedSearch、右键菜单（Rename/Move/Change context/Restore defaults）
//!   与逐项还原默认；当前仅单选组/模板；
//! - 模板文本编辑使用统一输入实体接口要求的单行 `InputState`（数据保留换行，但无多行排版与
//!   `$VAR$` 高亮，属近似）；行选中底色/修改模板蓝色取自主题令牌（参考图未测量）；
//! - 顶部 Custom 选项保留（无 `ACTION_EXPAND_LIVE_TEMPLATE_CUSTOM` 键位动作，故隐藏
//!   “更改”链接并记录 gap）；
//! - 上下文注册表仅 `OTHER`（所有位置），未伪造 Java/XML 等上下文类型；
//! - Edit Variables 表格变量名来自模板文本解析（不支持在表格内改名），表达式不执行。

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls::{self, CheckState};
use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.live-templates");
const KEY_DEFAULT_SHORTCUT: &str = "default_shortcut";
const KEY_USER_TEMPLATES: &str = "user_templates";
const KEY_DELETED_DEFAULTS: &str = "deleted_defaults";

const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;
const TREE_ARROW: u32 = 0x84_86_8C;
const COMBO_ARROW: u32 = 0x9F_A3_AA;
const WARNING_YELLOW: u32 = 0xEB_B8_46;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const LABEL_LEFT: f32 = 0.;
const LABEL_TOP: f32 = 14.;
const LABEL_WIDTH: f32 = 131.;
const LABEL_HEIGHT: f32 = 16.;
const TOP_COMBO_LEFT: f32 = 138.;
const TOP_COMBO_TOP: f32 = 6.;
const TOP_COMBO_WIDTH: f32 = 100.;
const TREE_BOX_TOP: f32 = 40.;
const TREE_BOX_HEIGHT: f32 = 254.;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
const TREE_INDENT: f32 = 14.;
const ARROW_LEFT: f32 = 17.;
const ARROW_TOP: f32 = 8.;
const CHECKBOX_LEFT: f32 = 35.;
const CHECKBOX_TOP: f32 = 4.;
const ROW_LABEL_LEFT: f32 = 57.;
const SPLITTER_TOP: f32 = 294.;
const SPLITTER_HEIGHT: f32 = 7.;
const DETAILS_TOP: f32 = 301.;
const DETAILS_HEIGHT: f32 = 239.;
const DETAILS_CONTENT_TOP: f32 = 10.;
const DETAILS_CONTENT_HEIGHT: f32 = 229.;

const ABBREVIATION: &str = "<abbreviation>";
const USER_GROUP: &str = "user";
const CONTEXT_OTHER_ID: &str = "OTHER";

const DEFAULT_EXPAND_LABEL: &str = "默认展开方式";
const EMPTY_SELECTION_TEXT: &str = "未选择任何实时模板";
const ADD_TEMPLATE_LABEL: &str = "实时模板";
const ADD_GROUP_LABEL: &str = "模板组…";
const GROUP_DIALOG_TITLE: &str = "创建新组";
const GROUP_DIALOG_LABEL: &str = "输入新的组名称:";
const GROUP_DIALOG_HINT: &str = "使用 \"//\" 分隔组和子组名称";
const EDIT_ABBREVIATION_LABEL: &str = "缩写:";
const EDIT_DESCRIPTION_LABEL: &str = "描述:";
const EDIT_TEMPLATE_TEXT_LABEL: &str = "模板文本:";
const EDIT_VARIABLES_LABEL: &str = "编辑变量…";
const OPTIONS_TITLE: &str = "选项";
const EXPAND_WITH_LABEL: &str = "展开方式:";
const REFORMAT_LABEL: &str = "按照样式重新设置格式";
const NO_CONTEXTS_LABEL: &str = "无适用上下文";
const APPLICABLE_PREFIX: &str = "适用于 ";
const CONTEXT_OTHER_DISPLAY: &str = "其他";
const CONTEXT_ALL_PLACES: &str = "所有位置";
const LINK_CHANGE: &str = "更改";
const LINK_DEFINE: &str = "定义";
const VARIABLES_DIALOG_TITLE: &str = "编辑模板变量";
const VARIABLES_COLUMN_NAME: &str = "名称";
const VARIABLES_COLUMN_EXPRESSION: &str = "表达式";
const VARIABLES_COLUMN_DEFAULT: &str = "默认值";
const VARIABLES_COLUMN_SKIP: &str = "如果定义则跳过";
const BUTTON_CANCEL: &str = "取消";
const BUTTON_OK: &str = "确定";

const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4.4L7 1" stroke="#000000" stroke-width="1.1" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHEVRON_RIGHT_TREE_SVG: &[u8] = br##"<svg width="6" height="8" viewBox="0 0 6 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1.5 1L4.5 4L1.5 7" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHEVRON_DOWN_TREE_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4.4L7 1" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const COPY_SVG: &[u8] = br##"<svg width="12" height="13" viewBox="0 0 12 13" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="0.5" y="0.5" width="8" height="10" stroke="#000000" stroke-width="1"/><path d="M3.5 2.5H11.5V11.5H5.5" stroke="#000000" stroke-width="1"/><path d="M3.5 5H7.5M3.5 7H7.5M3.5 9H7.5" stroke="#000000" stroke-width="1"/></svg>"##;
const RESTORE_SVG: &[u8] = br##"<svg width="14" height="13" viewBox="0 0 14 13" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4 5.5H8.5C11 5.5 13 7 13 9C13 10.4 11.8 11.4 10.5 11.5H4.5" stroke="#000000" stroke-width="1.1"/><path d="M5.5 2.5L2.5 5.5L5.5 8.5" stroke="#000000" stroke-width="1.1" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const WARNING_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8 2L15 14H1Z" fill="#000000"/><path d="M8 6V9.2" stroke="#191A1C" stroke-width="1.2"/><rect x="7.4" y="10.5" width="1.2" height="1.4" fill="#191A1C"/></svg>"##;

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

fn compare_ignore_case(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn group_in_subtree(group: &str, path: &str) -> bool {
    group == path || group.starts_with(&format!("{path}//"))
}

fn group_last_segment(path: &str) -> &str {
    path.rsplit("//").next().unwrap_or(path)
}

fn parent_path(path: &str) -> Option<&str> {
    path.rfind("//").map(|index| &path[..index])
}

fn add_group_path(paths: &mut BTreeSet<String>, group: &str) {
    let mut current = String::new();
    for (index, part) in group.split("//").enumerate() {
        if index > 0 {
            current.push_str("//");
        }
        current.push_str(part);
        paths.insert(current.clone());
    }
}

fn group_paths_in_use(templates: &[DraftTemplate], extra_groups: &[String]) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    for draft in templates {
        add_group_path(&mut paths, &draft.template.group);
    }
    for group in extra_groups {
        add_group_path(&mut paths, group);
    }
    paths
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DefaultShortcut {
    Space,
    Tab,
    Enter,
    Custom,
}

impl DefaultShortcut {
    const OPTIONS: [(DefaultShortcut, &'static str); 4] = [
        (DefaultShortcut::Space, "空格"),
        (DefaultShortcut::Tab, "Tab"),
        (DefaultShortcut::Enter, "Enter"),
        (DefaultShortcut::Custom, "自定义…"),
    ];

    fn storage(self) -> &'static str {
        match self {
            Self::Space => "SPACE",
            Self::Tab => "TAB",
            Self::Enter => "ENTER",
            Self::Custom => "CUSTOM",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "SPACE" => Some(Self::Space),
            "TAB" => Some(Self::Tab),
            "ENTER" => Some(Self::Enter),
            "CUSTOM" => Some(Self::Custom),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Space => "空格",
            Self::Tab => "Tab",
            Self::Enter => "Enter",
            Self::Custom => "自定义…",
        }
    }

    fn option_key(self) -> &'static str {
        match self {
            Self::Space => "space",
            Self::Tab => "tab",
            Self::Enter => "enter",
            Self::Custom => "custom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TemplateShortcut {
    Default,
    Space,
    Tab,
    Enter,
    None,
}

impl TemplateShortcut {
    fn storage(self) -> &'static str {
        match self {
            Self::Default => "DEFAULT",
            Self::Space => "SPACE",
            Self::Tab => "TAB",
            Self::Enter => "ENTER",
            Self::None => "NONE",
        }
    }

    fn parse(text: &str) -> Self {
        match text.trim().to_ascii_uppercase().as_str() {
            "SPACE" => Self::Space,
            "TAB" => Self::Tab,
            "ENTER" => Self::Enter,
            "NONE" => Self::None,
            _ => Self::Default,
        }
    }

    fn option_key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Space => "space",
            Self::Tab => "tab",
            Self::Enter => "enter",
            Self::None => "none",
        }
    }
}

fn template_shortcut_label(shortcut: TemplateShortcut, default: DefaultShortcut) -> String {
    match shortcut {
        TemplateShortcut::Default => format!("默认({})", default.label()),
        TemplateShortcut::Space => "空格".to_string(),
        TemplateShortcut::Tab => "Tab".to_string(),
        TemplateShortcut::Enter => "Enter".to_string(),
        TemplateShortcut::None => "无".to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TemplateVariable {
    name: String,
    expression: String,
    default_value: String,
    always_stop_at: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveTemplate {
    group: String,
    key: String,
    text: String,
    description: String,
    shortcut: TemplateShortcut,
    to_reformat: bool,
    to_shorten_fq_names: bool,
    use_static_import: Option<bool>,
    deactivated: bool,
    variables: Vec<TemplateVariable>,
    context: BTreeMap<String, bool>,
}

impl LiveTemplate {
    fn new_user(group: String) -> Self {
        Self {
            group,
            key: ABBREVIATION.to_string(),
            text: String::new(),
            description: String::new(),
            shortcut: TemplateShortcut::Default,
            to_reformat: false,
            to_shorten_fq_names: true,
            use_static_import: None,
            deactivated: false,
            variables: Vec::new(),
            context: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct DraftTemplate {
    uid: u64,
    template: LiveTemplate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Selection {
    Template(u64),
    Group(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenMenu {
    DefaultExpand,
    Add,
    ExpandWith,
    Context,
}

impl OpenMenu {
    fn storage(self) -> &'static str {
        match self {
            Self::DefaultExpand => "default_expand",
            Self::Add => "add",
            Self::ExpandWith => "expand_with",
            Self::Context => "context",
        }
    }
}

#[derive(Clone, Debug)]
enum TreeRow {
    Group {
        path: String,
        depth: usize,
        expanded: bool,
        state: CheckState,
    },
    Template {
        uid: u64,
        key: String,
        description: String,
        depth: usize,
        deactivated: bool,
    },
}

struct GroupView {
    templates: Vec<DraftTemplate>,
    children: Vec<String>,
}

struct GroupDialogState {
    input: Entity<InputState>,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

struct VariableRow {
    name: String,
    expression_input: Entity<InputState>,
    default_input: Entity<InputState>,
    always_stop_at: bool,
}

struct VariablesDialogState {
    rows: Vec<VariableRow>,
    _subscriptions: Vec<Subscription>,
}

fn template_cmp(a: &LiveTemplate, b: &LiveTemplate) -> Ordering {
    compare_ignore_case(&a.group, &b.group).then_with(|| compare_ignore_case(&a.key, &b.key))
}

fn variables_equal(a: &[TemplateVariable], b: &[TemplateVariable]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left = a.to_vec();
    let mut right = b.to_vec();
    let variable_cmp = |x: &TemplateVariable, y: &TemplateVariable| {
        x.name
            .cmp(&y.name)
            .then_with(|| x.expression.cmp(&y.expression))
            .then_with(|| x.default_value.cmp(&y.default_value))
            .then_with(|| x.always_stop_at.cmp(&y.always_stop_at))
    };
    left.sort_by(variable_cmp);
    right.sort_by(variable_cmp);
    left == right
}

fn templates_differ(a: &LiveTemplate, b: &LiveTemplate) -> bool {
    a.group != b.group
        || a.key != b.key
        || a.text != b.text
        || a.description != b.description
        || a.shortcut != b.shortcut
        || a.to_reformat != b.to_reformat
        || a.to_shorten_fq_names != b.to_shorten_fq_names
        || a.use_static_import != b.use_static_import
        || a.deactivated != b.deactivated
        || a.context != b.context
        || !variables_equal(&a.variables, &b.variables)
}

fn templates_equal_sequence(a: &[LiveTemplate], b: &[LiveTemplate]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(left, right)| !templates_differ(left, right))
}

fn template_is_modified(template: &LiveTemplate, defaults: &[LiveTemplate]) -> bool {
    match defaults
        .iter()
        .find(|default| default.group == template.group && default.key == template.key)
    {
        Some(default) => templates_differ(template, default),
        None => true,
    }
}

fn parse_variable_value(value: &Value) -> Option<TemplateVariable> {
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_string();
    let expression = object
        .get("expression")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let default_value = object
        .get("default_value")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let always_stop_at = object
        .get("always_stop_at")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Some(TemplateVariable {
        name,
        expression,
        default_value,
        always_stop_at,
    })
}

fn parse_template_value(value: &Value, group_override: Option<&str>) -> Option<LiveTemplate> {
    let object = value.as_object()?;
    let group = match group_override {
        Some(group) => group.trim().to_string(),
        None => object.get("group")?.as_str()?.trim().to_string(),
    };
    let key = object.get("key")?.as_str()?.trim().to_string();
    let text = object
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let description = object
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let shortcut = object
        .get("shortcut")
        .and_then(Value::as_str)
        .map(TemplateShortcut::parse)
        .unwrap_or(TemplateShortcut::Default);
    let to_reformat = object
        .get("to_reformat")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let to_shorten_fq_names = object
        .get("to_shorten_fq_names")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let use_static_import = object.get("use_static_import").and_then(Value::as_bool);
    let deactivated = object
        .get("deactivated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let variables = object
        .get("variables")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(parse_variable_value)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let context = object
        .get("context")
        .and_then(Value::as_object)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|(id, enabled)| enabled.as_bool().map(|enabled| (id.clone(), enabled)))
                .collect::<BTreeMap<String, bool>>()
        })
        .unwrap_or_default();
    Some(LiveTemplate {
        group,
        key,
        text,
        description,
        shortcut,
        to_reformat,
        to_shorten_fq_names,
        use_static_import,
        deactivated,
        variables,
        context,
    })
}

fn parse_default_templates(cx: &App) -> Vec<LiveTemplate> {
    let json = crate::api::settings::pages::product_data::live_templates_json(cx);
    let Ok(value) = keyide_platform::serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut templates = Vec::new();
    if let Some(groups) = value.as_array() {
        for group in groups {
            let group_name = group
                .get("group")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some(entries) = group.get("templates").and_then(Value::as_array) {
                for entry in entries {
                    if let Some(template) = parse_template_value(entry, Some(group_name)) {
                        templates.push(template);
                    }
                }
            }
        }
    }
    templates.sort_by(template_cmp);
    templates
}

fn parse_user_templates_value(value: &Value) -> Vec<LiveTemplate> {
    let mut map: BTreeMap<(String, String), LiveTemplate> = BTreeMap::new();
    if let Some(entries) = value.as_array() {
        for entry in entries {
            if let Some(template) = parse_template_value(entry, None) {
                map.insert((template.group.clone(), template.key.clone()), template);
            }
        }
    }
    let mut templates: Vec<LiveTemplate> = map.into_values().collect();
    templates.sort_by(template_cmp);
    templates
}

fn parse_deleted_value(value: &Value) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if let Some(items) = value.as_array() {
        for item in items {
            let Some(object) = item.as_object() else {
                continue;
            };
            let group = object.get("group").and_then(Value::as_str);
            let key = object.get("key").and_then(Value::as_str);
            if let (Some(group), Some(key)) = (group, key) {
                entries.push((group.trim().to_string(), key.trim().to_string()));
            }
        }
    }
    entries.sort_by(|a, b| {
        compare_ignore_case(&a.0, &b.0).then_with(|| compare_ignore_case(&a.1, &b.1))
    });
    entries.dedup();
    entries
}

fn serialize_user_templates(templates: &[LiveTemplate]) -> Value {
    Value::Array(
        templates
            .iter()
            .map(|template| {
                let mut object = Map::new();
                object.insert("group".to_string(), Value::String(template.group.clone()));
                object.insert("key".to_string(), Value::String(template.key.clone()));
                object.insert("text".to_string(), Value::String(template.text.clone()));
                object.insert(
                    "description".to_string(),
                    Value::String(template.description.clone()),
                );
                object.insert(
                    "shortcut".to_string(),
                    Value::String(template.shortcut.storage().to_string()),
                );
                object.insert("to_reformat".to_string(), Value::Bool(template.to_reformat));
                object.insert(
                    "to_shorten_fq_names".to_string(),
                    Value::Bool(template.to_shorten_fq_names),
                );
                if let Some(use_static_import) = template.use_static_import {
                    object.insert(
                        "use_static_import".to_string(),
                        Value::Bool(use_static_import),
                    );
                }
                object.insert("deactivated".to_string(), Value::Bool(template.deactivated));
                object.insert(
                    "variables".to_string(),
                    Value::Array(
                        template
                            .variables
                            .iter()
                            .map(|variable| {
                                let mut entry = Map::new();
                                entry.insert(
                                    "name".to_string(),
                                    Value::String(variable.name.clone()),
                                );
                                entry.insert(
                                    "expression".to_string(),
                                    Value::String(variable.expression.clone()),
                                );
                                entry.insert(
                                    "default_value".to_string(),
                                    Value::String(variable.default_value.clone()),
                                );
                                entry.insert(
                                    "always_stop_at".to_string(),
                                    Value::Bool(variable.always_stop_at),
                                );
                                Value::Object(entry)
                            })
                            .collect(),
                    ),
                );
                let mut context = Map::new();
                for (id, enabled) in &template.context {
                    context.insert(id.clone(), Value::Bool(*enabled));
                }
                object.insert("context".to_string(), Value::Object(context));
                Value::Object(object)
            })
            .collect(),
    )
}

fn serialize_deleted_defaults(deleted: &[(String, String)]) -> Value {
    Value::Array(
        deleted
            .iter()
            .map(|(group, key)| {
                let mut object = Map::new();
                object.insert("group".to_string(), Value::String(group.clone()));
                object.insert("key".to_string(), Value::String(key.clone()));
                Value::Object(object)
            })
            .collect(),
    )
}

fn compute_user_templates(
    templates: &[LiveTemplate],
    defaults: &[LiveTemplate],
) -> Vec<LiveTemplate> {
    templates
        .iter()
        .filter(|template| {
            match defaults
                .iter()
                .find(|default| default.group == template.group && default.key == template.key)
            {
                Some(default) => templates_differ(template, default),
                None => true,
            }
        })
        .cloned()
        .collect()
}

fn compute_deleted_defaults(
    templates: &[LiveTemplate],
    defaults: &[LiveTemplate],
) -> Vec<(String, String)> {
    let present: BTreeSet<(String, String)> = templates
        .iter()
        .map(|template| (template.group.clone(), template.key.clone()))
        .collect();
    let mut deleted: Vec<(String, String)> = defaults
        .iter()
        .filter(|default| !present.contains(&(default.group.clone(), default.key.clone())))
        .map(|default| (default.group.clone(), default.key.clone()))
        .collect();
    deleted.sort_by(|a, b| {
        compare_ignore_case(&a.0, &b.0).then_with(|| compare_ignore_case(&a.1, &b.1))
    });
    deleted
}

fn defaults_missing(effective: &[LiveTemplate], defaults: &[LiveTemplate]) -> bool {
    let present: BTreeSet<(String, String)> = effective
        .iter()
        .map(|template| (template.group.clone(), template.key.clone()))
        .collect();
    defaults
        .iter()
        .any(|default| !present.contains(&(default.group.clone(), default.key.clone())))
}

fn merge_templates(
    defaults: &[LiveTemplate],
    user: &[LiveTemplate],
    deleted: &[(String, String)],
) -> Vec<LiveTemplate> {
    let mut map: BTreeMap<(String, String), LiveTemplate> = BTreeMap::new();
    for template in defaults {
        map.insert(
            (template.group.clone(), template.key.clone()),
            template.clone(),
        );
    }
    for (group, key) in deleted {
        map.remove(&(group.clone(), key.clone()));
    }
    for template in user {
        map.insert(
            (template.group.clone(), template.key.clone()),
            template.clone(),
        );
    }
    let mut merged: Vec<LiveTemplate> = map.into_values().collect();
    merged.sort_by(template_cmp);
    merged
}

fn load_raw(settings: Option<&SettingsService>, key: &str) -> Value {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .unwrap_or(Value::Null)
}

fn load_default_shortcut(settings: Option<&SettingsService>) -> DefaultShortcut {
    load_raw(settings, KEY_DEFAULT_SHORTCUT)
        .as_str()
        .and_then(DefaultShortcut::parse)
        .unwrap_or(DefaultShortcut::Tab)
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_DEFAULT_SHORTCUT),
        owner,
        SettingScope::Application,
        Value::String("TAB".to_string()),
        |value| match value.as_str() {
            Some("SPACE" | "TAB" | "ENTER" | "CUSTOM") => Ok(()),
            Some(_) => Err("默认展开方式取值非法".to_string()),
            None => Err("默认展开方式需要字符串".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_USER_TEMPLATES),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        validate_user_templates,
    );
    let _ = settings.register_raw(
        storage_key(KEY_DELETED_DEFAULTS),
        owner,
        SettingScope::Application,
        Value::Array(Vec::new()),
        validate_deleted_defaults,
    );
}

fn validate_user_templates(value: &Value) -> Result<(), String> {
    let Some(entries) = value.as_array() else {
        return Err("实时模板需要数组".to_string());
    };
    for (index, entry) in entries.iter().enumerate() {
        let Some(object) = entry.as_object() else {
            return Err(format!("实时模板第 {} 项需要对象", index + 1));
        };
        for field in ["group", "key", "text"] {
            match object.get(field) {
                Some(Value::String(_)) => {}
                Some(_) => {
                    return Err(format!("实时模板第 {} 项的 {field} 需要字符串", index + 1));
                }
                None => return Err(format!("实时模板第 {} 项缺少 {field}", index + 1)),
            }
        }
        if let Some(description) = object.get("description")
            && !description.is_string()
        {
            return Err(format!(
                "实时模板第 {} 项的 description 需要字符串",
                index + 1
            ));
        }
        if let Some(shortcut) = object.get("shortcut") {
            match shortcut.as_str() {
                Some("DEFAULT" | "SPACE" | "TAB" | "ENTER" | "NONE") => {}
                Some(_) => {
                    return Err(format!("实时模板第 {} 项的 shortcut 取值非法", index + 1));
                }
                None => {
                    return Err(format!("实时模板第 {} 项的 shortcut 需要字符串", index + 1));
                }
            }
        }
        for field in ["to_reformat", "to_shorten_fq_names", "deactivated"] {
            if let Some(item) = object.get(field)
                && !item.is_boolean()
            {
                return Err(format!("实时模板第 {} 项的 {field} 需要布尔值", index + 1));
            }
        }
        if let Some(item) = object.get("use_static_import")
            && !item.is_boolean()
        {
            return Err(format!(
                "实时模板第 {} 项的 use_static_import 需要布尔值",
                index + 1
            ));
        }
        if let Some(variables) = object.get("variables") {
            let Some(items) = variables.as_array() else {
                return Err(format!("实时模板第 {} 项的 variables 需要数组", index + 1));
            };
            for (variable_index, item) in items.iter().enumerate() {
                let Some(variable) = item.as_object() else {
                    return Err(format!(
                        "实时模板第 {} 项变量第 {} 项需要对象",
                        index + 1,
                        variable_index + 1
                    ));
                };
                match variable.get("name") {
                    Some(Value::String(_)) => {}
                    _ => {
                        return Err(format!(
                            "实时模板第 {} 项变量第 {} 项缺少字符串 name",
                            index + 1,
                            variable_index + 1
                        ));
                    }
                }
                for field in ["expression", "default_value"] {
                    if let Some(field_value) = variable.get(field)
                        && !field_value.is_string()
                    {
                        return Err(format!(
                            "实时模板第 {} 项变量第 {} 项的 {field} 需要字符串",
                            index + 1,
                            variable_index + 1
                        ));
                    }
                }
                if let Some(field_value) = variable.get("always_stop_at")
                    && !field_value.is_boolean()
                {
                    return Err(format!(
                        "实时模板第 {} 项变量第 {} 项的 always_stop_at 需要布尔值",
                        index + 1,
                        variable_index + 1
                    ));
                }
            }
        }
        if let Some(context) = object.get("context") {
            let Some(map) = context.as_object() else {
                return Err(format!("实时模板第 {} 项的 context 需要对象", index + 1));
            };
            if map.values().any(|enabled| !enabled.is_boolean()) {
                return Err(format!(
                    "实时模板第 {} 项的 context 取值需要布尔值",
                    index + 1
                ));
            }
        }
    }
    Ok(())
}

fn validate_deleted_defaults(value: &Value) -> Result<(), String> {
    let Some(entries) = value.as_array() else {
        return Err("已删除的默认模板需要数组".to_string());
    };
    for (index, entry) in entries.iter().enumerate() {
        let Some(object) = entry.as_object() else {
            return Err(format!("已删除的默认模板第 {} 项需要对象", index + 1));
        };
        for field in ["group", "key"] {
            match object.get(field) {
                Some(Value::String(_)) => {}
                _ => {
                    return Err(format!(
                        "已删除的默认模板第 {} 项的 {field} 需要字符串",
                        index + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

fn parse_variable_names(text: &str) -> Vec<String> {
    const RESERVED: [&str; 4] = ["END", "SELECTION", "SELECTION_START", "SELECTION_END"];
    let bytes = text.as_bytes();
    let mut names: Vec<String> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'$' {
            index += 1;
            continue;
        }
        let Some(relative_end) = bytes[index + 1..].iter().position(|byte| *byte == b'$') else {
            index += 1;
            continue;
        };
        let end = index + 1 + relative_end;
        if end > index + 1 {
            let name = &text[index + 1..end];
            if name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                && !RESERVED.contains(&name)
                && !names.iter().any(|existing| existing.as_str() == name)
            {
                names.push(name.to_string());
            }
        }
        index = end + 1;
    }
    names
}

fn context_other_enabled(context: &BTreeMap<String, bool>) -> bool {
    context.get(CONTEXT_OTHER_ID).copied().unwrap_or(false)
}

fn context_label(context: &BTreeMap<String, bool>) -> String {
    if context_other_enabled(context) {
        format!("{APPLICABLE_PREFIX}{CONTEXT_OTHER_DISPLAY}")
    } else {
        NO_CONTEXTS_LABEL.to_string()
    }
}

fn check_state_name(state: CheckState) -> &'static str {
    match state {
        CheckState::On => "on",
        CheckState::Partial => "partial",
        CheckState::Off => "off",
    }
}

fn group_check_state(
    effective: &[DraftTemplate],
    path: &str,
    empty_checked: &BTreeMap<String, bool>,
) -> CheckState {
    let mut total = 0usize;
    let mut active = 0usize;
    for draft in effective {
        if group_in_subtree(&draft.template.group, path) {
            total += 1;
            if !draft.template.deactivated {
                active += 1;
            }
        }
    }
    if total == 0 {
        let checked = empty_checked.get(path).copied().unwrap_or(true);
        return if checked {
            CheckState::On
        } else {
            CheckState::Off
        };
    }
    if active == total {
        CheckState::On
    } else if active == 0 {
        CheckState::Off
    } else {
        CheckState::Partial
    }
}

fn build_group_map(
    effective: &[DraftTemplate],
    extra_groups: &[String],
) -> (BTreeMap<String, GroupView>, Vec<String>) {
    let paths = group_paths_in_use(effective, extra_groups);
    let mut map: BTreeMap<String, GroupView> = BTreeMap::new();
    for path in &paths {
        map.insert(
            path.clone(),
            GroupView {
                templates: Vec::new(),
                children: Vec::new(),
            },
        );
    }
    for path in &paths {
        if let Some(parent) = parent_path(path)
            && let Some(parent_view) = map.get_mut(parent)
        {
            parent_view.children.push(path.clone());
        }
    }
    let mut roots: Vec<String> = paths
        .iter()
        .filter(|path| parent_path(path).is_none())
        .cloned()
        .collect();
    roots.sort_by(|a, b| compare_ignore_case(a, b));
    for draft in effective {
        if let Some(view) = map.get_mut(&draft.template.group) {
            view.templates.push(draft.clone());
        }
    }
    for view in map.values_mut() {
        view.children.sort_by(|a, b| compare_ignore_case(a, b));
        view.templates
            .sort_by(|a, b| template_cmp(&a.template, &b.template));
    }
    (map, roots)
}

#[allow(clippy::too_many_arguments)]
fn collect_rows(
    path: &str,
    depth: usize,
    map: &BTreeMap<String, GroupView>,
    expanded_groups: &BTreeSet<String>,
    empty_checked: &BTreeMap<String, bool>,
    effective: &[DraftTemplate],
    rows: &mut Vec<TreeRow>,
) {
    let Some(group) = map.get(path) else {
        return;
    };
    let state = group_check_state(effective, path, empty_checked);
    let expanded = expanded_groups.contains(path);
    rows.push(TreeRow::Group {
        path: path.to_string(),
        depth,
        expanded,
        state,
    });
    if !expanded {
        return;
    }
    for child in &group.children {
        collect_rows(
            child,
            depth + 1,
            map,
            expanded_groups,
            empty_checked,
            effective,
            rows,
        );
    }
    for draft in &group.templates {
        rows.push(TreeRow::Template {
            uid: draft.uid,
            key: draft.template.key.clone(),
            description: draft.template.description.clone(),
            depth: depth + 1,
            deactivated: draft.template.deactivated,
        });
    }
}

fn row_template_text(key: &str, description: &str) -> String {
    if description.is_empty() {
        key.to_string()
    } else {
        format!("{key} ({description})")
    }
}

fn selected_draft(state: &LiveTemplatesUiState) -> Option<&DraftTemplate> {
    let uid = match &state.selection {
        Some(Selection::Template(uid)) => *uid,
        _ => return None,
    };
    state.templates.iter().find(|draft| draft.uid == uid)
}

/// 实时模板页草稿状态。
pub(super) struct LiveTemplatesUiState {
    defaults: Vec<LiveTemplate>,
    default_shortcut: DefaultShortcut,
    baseline_default_shortcut: DefaultShortcut,
    templates: Vec<DraftTemplate>,
    baseline_templates: Vec<LiveTemplate>,
    baseline_user_templates: Value,
    baseline_deleted_defaults: Value,
    extra_groups: Vec<String>,
    empty_group_checked: BTreeMap<String, bool>,
    expanded_groups: BTreeSet<String>,
    selection: Option<Selection>,
    next_uid: u64,
    open_menu: Option<OpenMenu>,
    group_dialog: Option<GroupDialogState>,
    variables_dialog: Option<VariablesDialogState>,
    abbreviation_input: Entity<InputState>,
    description_input: Entity<InputState>,
    text_input: Entity<TextareaState>,
    tree_scroll: crate::api::kit::ScrollHandle,
}

impl LiveTemplatesUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        register_schema(settings);
        let defaults = parse_default_templates(cx);
        let abbreviation_input = cx.new(|cx| InputState::new(window, cx));
        let description_input = cx.new(|cx| InputState::new(window, cx));
        let text_input = cx.new(|cx| TextareaState::new(window, cx));
        let mut state = Self {
            defaults,
            default_shortcut: DefaultShortcut::Tab,
            baseline_default_shortcut: DefaultShortcut::Tab,
            templates: Vec::new(),
            baseline_templates: Vec::new(),
            baseline_user_templates: Value::Array(Vec::new()),
            baseline_deleted_defaults: Value::Array(Vec::new()),
            extra_groups: Vec::new(),
            empty_group_checked: BTreeMap::new(),
            expanded_groups: BTreeSet::new(),
            selection: None,
            next_uid: 1,
            open_menu: None,
            group_dialog: None,
            variables_dialog: None,
            abbreviation_input,
            description_input,
            text_input,
            tree_scroll: crate::api::kit::ScrollHandle::new(),
        };
        state.reload(settings, window, cx);
        state
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        let mut inputs = vec![
            self.abbreviation_input.clone(),
            self.description_input.clone(),
        ];
        if let Some(dialog) = &self.group_dialog {
            inputs.push(dialog.input.clone());
        }
        if let Some(dialog) = &self.variables_dialog {
            for row in &dialog.rows {
                inputs.push(row.expression_input.clone());
                inputs.push(row.default_input.clone());
            }
        }
        inputs
    }

    fn effective_draft_templates(&self, cx: &App) -> Vec<DraftTemplate> {
        let mut list = self.templates.clone();
        if let Some(Selection::Template(uid)) = &self.selection {
            let uid = *uid;
            let key = self.abbreviation_input.read(cx).value().trim().to_string();
            let description = self.description_input.read(cx).value().trim().to_string();
            let text = self.text_input.read(cx).value().to_string();
            if let Some(draft) = list.iter_mut().find(|draft| draft.uid == uid) {
                draft.template.key = key;
                draft.template.description = description;
                draft.template.text = text;
            }
        }
        list.sort_by(|a, b| template_cmp(&a.template, &b.template));
        list
    }

    fn effective_templates(&self, cx: &App) -> Vec<LiveTemplate> {
        self.effective_draft_templates(cx)
            .into_iter()
            .map(|draft| draft.template)
            .collect()
    }

    fn visible_rows(&self, cx: &App) -> Vec<TreeRow> {
        let effective = self.effective_draft_templates(cx);
        self.visible_rows_for(&effective)
    }

    fn visible_rows_for(&self, effective: &[DraftTemplate]) -> Vec<TreeRow> {
        let (map, roots) = build_group_map(effective, &self.extra_groups);
        let mut rows = Vec::new();
        for root in roots {
            collect_rows(
                &root,
                0,
                &map,
                &self.expanded_groups,
                &self.empty_group_checked,
                effective,
                &mut rows,
            );
        }
        rows
    }

    fn sync_selected_inputs_to_draft(&mut self, cx: &App) {
        let Some(Selection::Template(uid)) = &self.selection else {
            return;
        };
        let uid = *uid;
        let key = self.abbreviation_input.read(cx).value().trim().to_string();
        let description = self.description_input.read(cx).value().trim().to_string();
        let text = self.text_input.read(cx).value().to_string();
        if let Some(draft) = self.templates.iter_mut().find(|draft| draft.uid == uid) {
            draft.template.key = key;
            draft.template.description = description;
            draft.template.text = text;
        }
    }

    fn load_selected_inputs(&self, window: &mut Window, cx: &mut Context<SettingsPagesHost>) {
        let (key, description, text) = match &self.selection {
            Some(Selection::Template(uid)) => self
                .templates
                .iter()
                .find(|draft| draft.uid == *uid)
                .map(|draft| {
                    (
                        draft.template.key.clone(),
                        draft.template.description.clone(),
                        draft.template.text.clone(),
                    )
                })
                .unwrap_or_default(),
            _ => (String::new(), String::new(), String::new()),
        };
        self.abbreviation_input
            .update(cx, |input, cx| input.set_value(key, window, cx));
        self.description_input
            .update(cx, |input, cx| input.set_value(description, window, cx));
        self.text_input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.default_shortcut != self.baseline_default_shortcut {
            return true;
        }
        let current = self.effective_templates(cx);
        !templates_equal_sequence(&current, &self.baseline_templates)
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let templates = self.effective_templates(cx);
        let mut groups: Vec<String> = Vec::new();
        for template in &templates {
            if !groups.iter().any(|group| group == &template.group) {
                groups.push(template.group.clone());
            }
        }
        for group in groups {
            let mut names: BTreeSet<String> = BTreeSet::new();
            for template in templates.iter().filter(|template| template.group == group) {
                let key = template.key.trim();
                if key.is_empty() {
                    return Err(format!(
                        "在 '{group}' 组中找到了带有空缩写的活动模板，不允许使用此类活动模板"
                    ));
                }
                if template.text.trim().is_empty() {
                    return Err(format!(
                        "在 '{group}' 组中找到了带有空文本的活动模板 '{key}'，此类活动模板没有意义"
                    ));
                }
                if !names.insert(key.to_string()) {
                    return Err(format!("{group} 组中存在重复的 `{key}` 活动模板"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let templates = self.effective_templates(cx);
        let user = compute_user_templates(&templates, &self.defaults);
        let deleted = compute_deleted_defaults(&templates, &self.defaults);
        let user_value = serialize_user_templates(&user);
        let deleted_value = serialize_deleted_defaults(&deleted);
        let mut updates = Vec::new();
        if self.default_shortcut != self.baseline_default_shortcut {
            updates.push((
                storage_key(KEY_DEFAULT_SHORTCUT),
                SettingScope::Application,
                Value::String(self.default_shortcut.storage().to_string()),
            ));
        }
        if user_value != self.baseline_user_templates {
            updates.push((
                storage_key(KEY_USER_TEMPLATES),
                SettingScope::Application,
                user_value,
            ));
        }
        if deleted_value != self.baseline_deleted_defaults {
            updates.push((
                storage_key(KEY_DELETED_DEFAULTS),
                SettingScope::Application,
                deleted_value,
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let current = self.effective_templates(cx);
        let user = compute_user_templates(&current, &self.defaults);
        let deleted = compute_deleted_defaults(&current, &self.defaults);
        self.baseline_user_templates = serialize_user_templates(&user);
        self.baseline_deleted_defaults = serialize_deleted_defaults(&deleted);
        self.baseline_default_shortcut = self.default_shortcut;
        self.baseline_templates = current;
        let mut drafts = self.effective_draft_templates(cx);
        drafts.sort_by(|a, b| template_cmp(&a.template, &b.template));
        let selected_uid = match &self.selection {
            Some(Selection::Template(uid)) => Some(*uid),
            _ => None,
        };
        self.templates = drafts;
        self.extra_groups.clear();
        self.empty_group_checked.clear();
        let next_selection = selected_uid.and_then(|uid| {
            self.templates
                .iter()
                .any(|draft| draft.uid == uid)
                .then_some(Selection::Template(uid))
        });
        self.selection = next_selection;
        self.group_dialog = None;
        self.variables_dialog = None;
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        let shortcut = load_default_shortcut(settings);
        let user = parse_user_templates_value(&load_raw(settings, KEY_USER_TEMPLATES));
        let deleted = parse_deleted_value(&load_raw(settings, KEY_DELETED_DEFAULTS));
        let merged = merge_templates(&self.defaults, &user, &deleted);
        let user_value = serialize_user_templates(&compute_user_templates(&merged, &self.defaults));
        let deleted_value =
            serialize_deleted_defaults(&compute_deleted_defaults(&merged, &self.defaults));
        self.default_shortcut = shortcut;
        self.baseline_default_shortcut = shortcut;
        self.baseline_user_templates = user_value;
        self.baseline_deleted_defaults = deleted_value;
        let mut baseline = merged.clone();
        baseline.sort_by(template_cmp);
        self.baseline_templates = baseline;
        self.templates.clear();
        for template in merged {
            let uid = self.next_uid;
            self.next_uid += 1;
            self.templates.push(DraftTemplate { uid, template });
        }
        self.extra_groups.clear();
        self.empty_group_checked.clear();
        self.expanded_groups.clear();
        self.selection = None;
        self.open_menu = None;
        self.group_dialog = None;
        self.variables_dialog = None;
        self.abbreviation_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.description_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.text_input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }
}

pub(super) fn watch_inputs(
    state: &LiveTemplatesUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for input in [&state.abbreviation_input, &state.description_input] {
        subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.live_templates_sync_editor_inputs(cx);
                cx.notify();
            }
        }));
    }
    subscriptions.push(
        cx.subscribe(&state.text_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.live_templates_sync_editor_inputs(cx);
                cx.notify();
            }
        }),
    );
    subscriptions
}

fn icon(svg: &'static [u8], width: f32, height: f32, color: Hsla) -> AnyElement {
    div()
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .child(
            crate::api::kit::component::Icon::default()
                .data(svg)
                .size(px(width.max(height)))
                .text_color(color),
        )
        .into_any_element()
}

fn plus_dropdown_icon(color: Hsla) -> AnyElement {
    div()
        .relative()
        .w(px(15.))
        .h(px(15.))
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
        .child(
            div()
                .absolute()
                .left(px(14.))
                .top(px(11.))
                .w(px(1.))
                .h(px(1.))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .left(px(13.))
                .top(px(12.))
                .w(px(2.))
                .h(px(1.))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .left(px(12.))
                .top(px(13.))
                .w(px(3.))
                .h(px(1.))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .left(px(11.))
                .top(px(14.))
                .w(px(4.))
                .h(px(1.))
                .bg(color),
        )
        .into_any_element()
}

fn minus_icon(color: Hsla) -> AnyElement {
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

fn toolbar_button(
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

fn settings_combo(
    id: &'static str,
    label: String,
    width: f32,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(label.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .items_center()
        .pl(px(9.))
        .pr(px(9.))
        .rounded(px(4.))
        .border_1()
        .border_color(s.input_border)
        .bg(s.menu_bg)
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .child(label),
        )
        .child(div().flex_1())
        .child(icon(CHEVRON_DOWN_SVG, 8., 6., hsla(COMBO_ARROW)))
        .into_any_element()
}

fn menu_item(
    id: String,
    label: String,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .aria_label(label.clone())
        .test_support()
        .h(px(24.))
        .w_full()
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(2.))
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .cursor_pointer()
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(!selected, |this| {
            this.hover(|style| style.bg(s.row_hover_bg))
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

impl SettingsPagesHost {
    pub(super) fn live_templates_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> LiveTemplatesUiState {
        LiveTemplatesUiState::new(settings, window, cx)
    }

    fn live_templates_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn live_templates_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.live_templates_settings();
        self.live_templates_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn live_templates_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.live_templates_ui.build_updates(cx)
    }

    pub(super) fn live_templates_mark_saved(&mut self, cx: &App) {
        self.live_templates_ui.mark_saved(cx);
    }

    pub(super) fn live_templates_dirty(&self, cx: &App) -> bool {
        self.live_templates_ui.is_dirty(cx)
    }

    pub(super) fn live_templates_validate(&self, cx: &App) -> Result<(), String> {
        self.live_templates_ui.validate(cx)
    }

    pub fn live_templates_is_dirty(&self, cx: &App) -> bool {
        self.live_templates_ui.is_dirty(cx)
    }

    pub fn live_templates_text_input(&self) -> Entity<TextareaState> {
        self.live_templates_ui.text_input.clone()
    }

    pub fn live_templates_input(&self, field: &str) -> Option<Entity<InputState>> {
        let state = &self.live_templates_ui;
        match field {
            "abbreviation" | "key" => Some(state.abbreviation_input.clone()),
            "description" => Some(state.description_input.clone()),
            "group_name" | "dialog_group_name" => state
                .group_dialog
                .as_ref()
                .map(|dialog| dialog.input.clone()),
            other => {
                if let Some(rest) = other.strip_prefix("variable_expression_") {
                    let index: usize = rest.parse().ok()?;
                    state
                        .variables_dialog
                        .as_ref()?
                        .rows
                        .get(index)
                        .map(|row| row.expression_input.clone())
                } else if let Some(rest) = other.strip_prefix("variable_default_") {
                    let index: usize = rest.parse().ok()?;
                    state
                        .variables_dialog
                        .as_ref()?
                        .rows
                        .get(index)
                        .map(|row| row.default_input.clone())
                } else {
                    None
                }
            }
        }
    }

    pub fn live_templates_value(&self, field: &str) -> Option<String> {
        let state = &self.live_templates_ui;
        match field {
            "default_shortcut" | "default_expand" => {
                Some(state.default_shortcut.storage().to_string())
            }
            "default_shortcut_label" | "default_expand_label" => {
                Some(state.default_shortcut.label().to_string())
            }
            "open_menu" => state.open_menu.map(|menu| menu.storage().to_string()),
            "selection_kind" => Some(
                match &state.selection {
                    None => "none",
                    Some(Selection::Group(_)) => "group",
                    Some(Selection::Template(_)) => "template",
                }
                .to_string(),
            ),
            "selected_group" | "template_group" => match &state.selection {
                Some(Selection::Group(path)) => Some(path.clone()),
                Some(Selection::Template(uid)) => state
                    .templates
                    .iter()
                    .find(|draft| draft.uid == *uid)
                    .map(|draft| draft.template.group.clone()),
                None => None,
            },
            "selected_key" | "abbreviation" | "template_key" => {
                selected_draft(state).map(|draft| draft.template.key.clone())
            }
            "selected_description" | "description" | "template_description" => {
                selected_draft(state).map(|draft| draft.template.description.clone())
            }
            "selected_text" | "text" | "template_text" => {
                selected_draft(state).map(|draft| draft.template.text.clone())
            }
            "expand_with" | "shortcut" => {
                selected_draft(state).map(|draft| draft.template.shortcut.storage().to_string())
            }
            "expand_with_label" => selected_draft(state).map(|draft| {
                template_shortcut_label(draft.template.shortcut, state.default_shortcut)
            }),
            "to_reformat" => {
                selected_draft(state).map(|draft| draft.template.to_reformat.to_string())
            }
            "context_label" => {
                selected_draft(state).map(|draft| context_label(&draft.template.context))
            }
            "context_other" => selected_draft(state)
                .map(|draft| context_other_enabled(&draft.template.context).to_string()),
            "dialog" => {
                if state.group_dialog.is_some() {
                    Some("group".to_string())
                } else if state.variables_dialog.is_some() {
                    Some("variables".to_string())
                } else {
                    None
                }
            }
            "dialog_title" => {
                if state.group_dialog.is_some() {
                    Some(GROUP_DIALOG_TITLE.to_string())
                } else if state.variables_dialog.is_some() {
                    Some(VARIABLES_DIALOG_TITLE.to_string())
                } else {
                    None
                }
            }
            "group_dialog_error" => state
                .group_dialog
                .as_ref()
                .and_then(|dialog| dialog.error.clone()),
            "deleted_defaults_count" => {
                let present: BTreeSet<(String, String)> = state
                    .templates
                    .iter()
                    .map(|draft| (draft.template.group.clone(), draft.template.key.clone()))
                    .collect();
                let count = state
                    .defaults
                    .iter()
                    .filter(|default| {
                        !present.contains(&(default.group.clone(), default.key.clone()))
                    })
                    .count();
                Some(count.to_string())
            }
            "add_enabled" => Some("true".to_string()),
            "remove_enabled" => Some(state.selection.is_some().to_string()),
            "duplicate_enabled" => {
                Some(matches!(&state.selection, Some(Selection::Template(_))).to_string())
            }
            "restore_enabled" => {
                let present: BTreeSet<(String, String)> = state
                    .templates
                    .iter()
                    .map(|draft| (draft.template.group.clone(), draft.template.key.clone()))
                    .collect();
                let missing = state.defaults.iter().any(|default| {
                    !present.contains(&(default.group.clone(), default.key.clone()))
                });
                Some(missing.to_string())
            }
            "group_dialog_open" => Some(state.group_dialog.is_some().to_string()),
            "variables_dialog_open" => Some(state.variables_dialog.is_some().to_string()),
            "dialog_open" => {
                Some((state.group_dialog.is_some() || state.variables_dialog.is_some()).to_string())
            }
            _ => None,
        }
    }

    pub fn live_templates_visible_rows(&self, cx: &App) -> Vec<(bool, String)> {
        self.live_templates_ui
            .visible_rows(cx)
            .into_iter()
            .map(|row| match row {
                TreeRow::Group { path, .. } => (true, group_last_segment(&path).to_string()),
                TreeRow::Template {
                    key, description, ..
                } => (false, row_template_text(&key, &description)),
            })
            .collect()
    }

    pub fn live_templates_row_count(&self, cx: &App) -> usize {
        self.live_templates_ui.visible_rows(cx).len()
    }

    pub fn live_templates_row_text(&self, index: usize, cx: &App) -> Option<String> {
        let rows = self.live_templates_ui.visible_rows(cx);
        rows.get(index).map(|row| match row {
            TreeRow::Group { path, .. } => group_last_segment(path).to_string(),
            TreeRow::Template {
                key, description, ..
            } => row_template_text(key, description),
        })
    }

    pub fn live_templates_row_check_state(&self, index: usize, cx: &App) -> Option<&'static str> {
        let rows = self.live_templates_ui.visible_rows(cx);
        match rows.get(index)? {
            TreeRow::Group { state, .. } => Some(check_state_name(*state)),
            TreeRow::Template { deactivated, .. } => Some(if *deactivated { "off" } else { "on" }),
        }
    }

    pub fn live_templates_row_expanded(&self, index: usize, cx: &App) -> Option<bool> {
        let rows = self.live_templates_ui.visible_rows(cx);
        match rows.get(index)? {
            TreeRow::Group { expanded, .. } => Some(*expanded),
            TreeRow::Template { .. } => None,
        }
    }

    pub fn live_templates_groups(&self, cx: &App) -> Vec<String> {
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        let (_, roots) = build_group_map(&effective, &self.live_templates_ui.extra_groups);
        roots
            .into_iter()
            .map(|path| group_last_segment(&path).to_string())
            .collect()
    }

    pub fn live_templates_group_direct_count(&self, group: &str, cx: &App) -> usize {
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        effective
            .iter()
            .filter(|draft| draft.template.group == group)
            .count()
    }

    pub fn live_templates_group_template_count(&self, group: &str, cx: &App) -> usize {
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        effective
            .iter()
            .filter(|draft| group_in_subtree(&draft.template.group, group))
            .count()
    }

    pub fn live_templates_expanded_groups(&self) -> Vec<String> {
        self.live_templates_ui
            .expanded_groups
            .iter()
            .cloned()
            .collect()
    }

    pub fn live_templates_selected(&self, cx: &App) -> Option<(String, String, String, String)> {
        let state = &self.live_templates_ui;
        let uid = match &state.selection {
            Some(Selection::Template(uid)) => *uid,
            _ => return None,
        };
        state
            .effective_draft_templates(cx)
            .into_iter()
            .find(|draft| draft.uid == uid)
            .map(|draft| {
                (
                    draft.template.group,
                    draft.template.key,
                    draft.template.description,
                    draft.template.text,
                )
            })
    }

    pub fn live_templates_selected_variables(
        &self,
        cx: &App,
    ) -> Vec<(String, String, String, bool)> {
        let state = &self.live_templates_ui;
        let uid = match &state.selection {
            Some(Selection::Template(uid)) => *uid,
            _ => return Vec::new(),
        };
        state
            .effective_draft_templates(cx)
            .into_iter()
            .find(|draft| draft.uid == uid)
            .map(|draft| -> Vec<(String, String, String, bool)> {
                draft
                    .template
                    .variables
                    .into_iter()
                    .map(|variable| {
                        (
                            variable.name,
                            variable.expression,
                            variable.default_value,
                            variable.always_stop_at,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn live_templates_template_state(
        &self,
        group: &str,
        key: &str,
        cx: &App,
    ) -> Option<(bool, String, String)> {
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        effective
            .into_iter()
            .find(|draft| draft.template.group == group && draft.template.key == key)
            .map(|draft| {
                (
                    draft.template.deactivated,
                    draft.template.text,
                    draft.template.description,
                )
            })
    }

    pub fn live_templates_restore_enabled(&self, cx: &App) -> bool {
        let effective = self.live_templates_ui.effective_templates(cx);
        defaults_missing(&effective, &self.live_templates_ui.defaults)
    }

    pub(crate) fn live_templates_sync_editor_inputs(&mut self, cx: &App) {
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
    }

    fn live_templates_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.live_templates_ui.open_menu.take().is_some() {
            cx.notify();
        }
    }

    fn live_templates_toggle_menu(&mut self, menu: OpenMenu, cx: &mut Context<Self>) {
        self.live_templates_ui.open_menu = if self.live_templates_ui.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    fn live_templates_pick_default_shortcut(
        &mut self,
        shortcut: DefaultShortcut,
        cx: &mut Context<Self>,
    ) {
        self.live_templates_ui.default_shortcut = shortcut;
        self.live_templates_ui.open_menu = None;
        cx.notify();
    }

    fn live_templates_pick_template_shortcut(
        &mut self,
        shortcut: TemplateShortcut,
        cx: &mut Context<Self>,
    ) {
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        if let Some(draft) = self
            .live_templates_ui
            .templates
            .iter_mut()
            .find(|draft| draft.uid == uid)
        {
            draft.template.shortcut = shortcut;
        }
        self.live_templates_ui.open_menu = None;
        cx.notify();
    }

    fn live_templates_toggle_reformat(&mut self, cx: &mut Context<Self>) {
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        if let Some(draft) = self
            .live_templates_ui
            .templates
            .iter_mut()
            .find(|draft| draft.uid == uid)
        {
            draft.template.to_reformat = !draft.template.to_reformat;
        }
        cx.notify();
    }

    fn live_templates_toggle_context_other(&mut self, cx: &mut Context<Self>) {
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        if let Some(draft) = self
            .live_templates_ui
            .templates
            .iter_mut()
            .find(|draft| draft.uid == uid)
        {
            let current = context_other_enabled(&draft.template.context);
            draft
                .template
                .context
                .insert(CONTEXT_OTHER_ID.to_string(), !current);
        }
        cx.notify();
    }

    fn live_templates_toggle_group(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.live_templates_ui.expanded_groups.remove(&path) {
            self.live_templates_ui.expanded_groups.insert(path);
        }
        cx.notify();
    }

    fn live_templates_expand_to_group(&mut self, path: &str) {
        let mut current = String::new();
        for (index, part) in path.split("//").enumerate() {
            if index > 0 {
                current.push_str("//");
            }
            current.push_str(part);
            self.live_templates_ui
                .expanded_groups
                .insert(current.clone());
        }
    }

    fn live_templates_click_row(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.live_templates_ui.visible_rows(cx);
        let Some(row) = rows.get(index).cloned() else {
            return;
        };
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        match row {
            TreeRow::Group { path, .. } => {
                self.live_templates_ui.selection = Some(Selection::Group(path));
            }
            TreeRow::Template { uid, .. } => {
                self.live_templates_ui.selection = Some(Selection::Template(uid));
            }
        }
        self.live_templates_ui.open_menu = None;
        self.live_templates_ui.load_selected_inputs(window, cx);
        cx.notify();
    }

    fn live_templates_toggle_group_check(&mut self, path: String, cx: &mut Context<Self>) {
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        let descendants: BTreeSet<u64> = effective
            .iter()
            .filter(|draft| group_in_subtree(&draft.template.group, &path))
            .map(|draft| draft.uid)
            .collect();
        if descendants.is_empty() {
            let current = self
                .live_templates_ui
                .empty_group_checked
                .get(&path)
                .copied()
                .unwrap_or(true);
            self.live_templates_ui
                .empty_group_checked
                .insert(path, !current);
            cx.notify();
            return;
        }
        let state = group_check_state(
            &effective,
            &path,
            &self.live_templates_ui.empty_group_checked,
        );
        let next_active = state != CheckState::On;
        for draft in &mut self.live_templates_ui.templates {
            if descendants.contains(&draft.uid) {
                draft.template.deactivated = !next_active;
            }
        }
        cx.notify();
    }

    fn live_templates_toggle_template_check(&mut self, uid: u64, cx: &mut Context<Self>) {
        if let Some(draft) = self
            .live_templates_ui
            .templates
            .iter_mut()
            .find(|draft| draft.uid == uid)
        {
            draft.template.deactivated = !draft.template.deactivated;
            cx.notify();
        }
    }

    fn live_templates_add_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        let group = match &self.live_templates_ui.selection {
            Some(Selection::Template(uid)) => self
                .live_templates_ui
                .templates
                .iter()
                .find(|draft| draft.uid == *uid)
                .map(|draft| draft.template.group.clone()),
            Some(Selection::Group(path)) => Some(path.clone()),
            None => None,
        }
        .unwrap_or_else(|| USER_GROUP.to_string());
        let uid = self.live_templates_ui.next_uid;
        self.live_templates_ui.next_uid += 1;
        self.live_templates_ui.templates.push(DraftTemplate {
            uid,
            template: LiveTemplate::new_user(group.clone()),
        });
        self.live_templates_ui
            .extra_groups
            .retain(|existing| existing != &group);
        self.live_templates_ui.selection = Some(Selection::Template(uid));
        self.live_templates_ui.open_menu = None;
        self.live_templates_expand_to_group(&group);
        self.live_templates_ui.load_selected_inputs(window, cx);
        self.live_templates_ui
            .abbreviation_input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn live_templates_open_group_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.live_templates_ui.group_dialog.is_some() {
            return;
        }
        self.live_templates_ui.open_menu = None;
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            if let Some(dialog) = this.live_templates_ui.group_dialog.as_mut() {
                dialog.error = None;
            }
            cx.notify();
        });
        self.live_templates_ui.group_dialog = Some(GroupDialogState {
            input,
            error: None,
            _subscriptions: vec![subscription],
        });
        cx.notify();
    }

    fn live_templates_cancel_group_dialog(&mut self, cx: &mut Context<Self>) {
        self.live_templates_ui.group_dialog = None;
        cx.notify();
    }

    fn live_templates_confirm_group_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self
            .live_templates_ui
            .group_dialog
            .as_ref()
            .map(|dialog| dialog.input.read(cx).value().trim().to_string())
        else {
            return;
        };
        let invalid_message = if name.is_empty() {
            Some("组名称不能为空")
        } else if name.split("//").any(|part| part.is_empty()) {
            Some("组名称不能包含空的子组名称")
        } else {
            None
        };
        if let Some(message) = invalid_message {
            if let Some(dialog) = self.live_templates_ui.group_dialog.as_mut() {
                dialog.error = Some(message.to_string());
            }
            cx.notify();
            return;
        }
        let effective = self.live_templates_ui.effective_draft_templates(cx);
        let paths = group_paths_in_use(&effective, &self.live_templates_ui.extra_groups);
        if paths.contains(&name) {
            if let Some(dialog) = self.live_templates_ui.group_dialog.as_mut() {
                dialog.error = Some("已存在同名模板组".to_string());
            }
            cx.notify();
            return;
        }
        if !self.live_templates_ui.extra_groups.contains(&name) {
            self.live_templates_ui.extra_groups.push(name.clone());
        }
        self.live_templates_ui.selection = Some(Selection::Group(name.clone()));
        self.live_templates_ui.group_dialog = None;
        self.live_templates_expand_to_group(&name);
        cx.notify();
    }

    fn live_templates_open_variables_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.live_templates_ui.variables_dialog.is_some() {
            return;
        }
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        let Some(template) = self
            .live_templates_ui
            .templates
            .iter()
            .find(|draft| draft.uid == uid)
            .map(|draft| draft.template.clone())
        else {
            return;
        };
        let names = parse_variable_names(&template.text);
        if names.is_empty() {
            return;
        }
        let mut rows = Vec::new();
        let mut subscriptions = Vec::new();
        for name in names {
            let existing = template
                .variables
                .iter()
                .find(|variable| variable.name == name)
                .cloned();
            let (expression, default_value, always_stop_at) = match existing {
                Some(variable) => (
                    variable.expression,
                    variable.default_value,
                    variable.always_stop_at,
                ),
                None => (String::new(), String::new(), true),
            };
            let expression_input = cx.new(|cx| {
                InputState::new(window, cx).default_value(SharedString::from(expression))
            });
            let default_input = cx.new(|cx| {
                InputState::new(window, cx).default_value(SharedString::from(default_value))
            });
            subscriptions.push(cx.subscribe(
                &expression_input,
                |_this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ));
            subscriptions.push(
                cx.subscribe(&default_input, |_this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
            );
            rows.push(VariableRow {
                name,
                expression_input,
                default_input,
                always_stop_at,
            });
        }
        self.live_templates_ui.variables_dialog = Some(VariablesDialogState {
            rows,
            _subscriptions: subscriptions,
        });
        self.live_templates_ui.open_menu = None;
        cx.notify();
    }

    fn live_templates_cancel_variables_dialog(&mut self, cx: &mut Context<Self>) {
        self.live_templates_ui.variables_dialog = None;
        cx.notify();
    }

    fn live_templates_toggle_variable_skip(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self
            .live_templates_ui
            .variables_dialog
            .as_mut()
            .and_then(|dialog| dialog.rows.get_mut(index))
        {
            row.always_stop_at = !row.always_stop_at;
            cx.notify();
        }
    }

    fn live_templates_confirm_variables_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.live_templates_ui.variables_dialog.take() else {
            return;
        };
        let variables: Vec<TemplateVariable> = dialog
            .rows
            .iter()
            .map(|row| TemplateVariable {
                name: row.name.clone(),
                expression: row.expression_input.read(cx).value().trim().to_string(),
                default_value: row.default_input.read(cx).value().to_string(),
                always_stop_at: row.always_stop_at,
            })
            .collect();
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        if let Some(draft) = self
            .live_templates_ui
            .templates
            .iter_mut()
            .find(|draft| draft.uid == uid)
        {
            draft.template.variables = variables;
        }
        cx.notify();
    }

    fn live_templates_duplicate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Selection::Template(uid)) = &self.live_templates_ui.selection else {
            return;
        };
        let uid = *uid;
        self.live_templates_ui.sync_selected_inputs_to_draft(cx);
        let Some(mut copy) = self
            .live_templates_ui
            .templates
            .iter()
            .find(|draft| draft.uid == uid)
            .map(|draft| draft.template.clone())
        else {
            return;
        };
        copy.key = ABBREVIATION.to_string();
        let group = copy.group.clone();
        let new_uid = self.live_templates_ui.next_uid;
        self.live_templates_ui.next_uid += 1;
        self.live_templates_ui.templates.push(DraftTemplate {
            uid: new_uid,
            template: copy,
        });
        self.live_templates_ui.selection = Some(Selection::Template(new_uid));
        self.live_templates_ui.open_menu = None;
        self.live_templates_expand_to_group(&group);
        self.live_templates_ui.load_selected_inputs(window, cx);
        self.live_templates_ui
            .abbreviation_input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn live_templates_remove_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.live_templates_ui.selection.clone() {
            Some(Selection::Group(path)) => {
                self.live_templates_ui.sync_selected_inputs_to_draft(cx);
                self.live_templates_ui
                    .templates
                    .retain(|draft| !group_in_subtree(&draft.template.group, &path));
                self.live_templates_ui
                    .extra_groups
                    .retain(|group| !group_in_subtree(group, &path));
                self.live_templates_ui
                    .empty_group_checked
                    .retain(|group, _| !group_in_subtree(group, &path));
                self.live_templates_ui
                    .expanded_groups
                    .retain(|group| !group_in_subtree(group, &path));
                self.live_templates_ui.selection = None;
                self.live_templates_ui.open_menu = None;
                self.live_templates_ui.load_selected_inputs(window, cx);
                cx.notify();
            }
            Some(Selection::Template(uid)) => {
                self.live_templates_ui.sync_selected_inputs_to_draft(cx);
                let Some(position) = self
                    .live_templates_ui
                    .templates
                    .iter()
                    .position(|draft| draft.uid == uid)
                else {
                    return;
                };
                let group = self.live_templates_ui.templates[position]
                    .template
                    .group
                    .clone();
                let mut group_templates: Vec<DraftTemplate> = self
                    .live_templates_ui
                    .templates
                    .iter()
                    .filter(|draft| draft.template.group == group)
                    .cloned()
                    .collect();
                group_templates.sort_by(|a, b| template_cmp(&a.template, &b.template));
                let sibling_index = group_templates
                    .iter()
                    .position(|draft| draft.uid == uid)
                    .unwrap_or(0);
                let remaining = group_templates.len();
                let next_uid = if remaining > 1 {
                    if sibling_index + 1 < remaining {
                        Some(group_templates[sibling_index + 1].uid)
                    } else if sibling_index > 0 {
                        Some(group_templates[sibling_index - 1].uid)
                    } else {
                        None
                    }
                } else {
                    None
                };
                self.live_templates_ui.templates.remove(position);
                let has_any_left = self
                    .live_templates_ui
                    .templates
                    .iter()
                    .any(|draft| draft.template.group == group);
                if !has_any_left && !self.live_templates_ui.extra_groups.contains(&group) {
                    self.live_templates_ui.extra_groups.push(group);
                }
                self.live_templates_ui.selection = next_uid.map(Selection::Template);
                self.live_templates_ui.open_menu = None;
                self.live_templates_ui.load_selected_inputs(window, cx);
                cx.notify();
            }
            None => {}
        }
    }

    fn live_templates_restore_defaults(&mut self, cx: &mut Context<Self>) {
        let effective = self.live_templates_ui.effective_templates(cx);
        let present: BTreeSet<(String, String)> = effective
            .iter()
            .map(|template| (template.group.clone(), template.key.clone()))
            .collect();
        let missing: Vec<LiveTemplate> = self
            .live_templates_ui
            .defaults
            .iter()
            .filter(|default| !present.contains(&(default.group.clone(), default.key.clone())))
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        for template in missing {
            let uid = self.live_templates_ui.next_uid;
            self.live_templates_ui.next_uid += 1;
            self.live_templates_ui
                .templates
                .push(DraftTemplate { uid, template });
        }
        self.live_templates_ui.open_menu = None;
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn live_templates_group_row(
        &self,
        index: usize,
        path: &str,
        depth: usize,
        expanded: bool,
        check_state: CheckState,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let indent = depth as f32 * TREE_INDENT;
        let is_selected = matches!(
            &self.live_templates_ui.selection,
            Some(Selection::Group(selected)) if selected == path
        );
        let display_name = group_last_segment(path).to_string();
        let row_id = SharedString::from(format!("settings-live-templates-row-{index}"));
        let label_id = SharedString::from(format!("settings-live-templates-label-{index}"));
        let check_id = SharedString::from(format!("settings-live-templates-check-{index}"));
        let toggle_id = SharedString::from(format!("settings-live-templates-toggle-{index}"));
        let weak_row = cx.weak_entity();
        let weak_toggle = cx.weak_entity();
        let weak_check = cx.weak_entity();
        let toggle_path = path.to_string();
        let check_path = path.to_string();
        let arrow_svg = if expanded {
            CHEVRON_DOWN_TREE_SVG
        } else {
            CHEVRON_RIGHT_TREE_SVG
        };
        let mut row = div()
            .id(row_id)
            .aria_label(display_name.clone())
            .test_support()
            .relative()
            .h(px(ROW_HEIGHT))
            .w_full()
            .flex_none()
            .cursor_pointer()
            .when(is_selected, |this| this.bg(s.row_selected_bg))
            .when(!is_selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(move |_: &ClickEvent, window, cx| {
                let _ = weak_row.update(cx, |this, cx| {
                    this.live_templates_click_row(index, window, cx);
                });
            })
            .child(
                div()
                    .id(toggle_id)
                    .aria_label(if expanded { "折叠" } else { "展开" })
                    .test_support()
                    .absolute()
                    .left(px(ARROW_LEFT + indent))
                    .top(px(ARROW_TOP))
                    .w(px(6.))
                    .h(px(8.))
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let path = toggle_path.clone();
                        let _ = weak_toggle.update(cx, |this, cx| {
                            this.live_templates_toggle_group(path, cx);
                        });
                    })
                    .child(icon(arrow_svg, 6., 8., hsla(TREE_ARROW))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(CHECKBOX_LEFT + indent))
                    .top(px(CHECKBOX_TOP))
                    .child(controls::checkbox_box_state(
                        check_id,
                        check_state,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            let path = check_path.clone();
                            let _ = weak_check.update(cx, |this, cx| {
                                this.live_templates_toggle_group_check(path, cx);
                            });
                        },
                    )),
            );
        row = row.child(
            div()
                .id(label_id)
                .test_support()
                .absolute()
                .left(px(ROW_LABEL_LEFT + indent))
                .top(px(0.))
                .h(px(ROW_HEIGHT))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(s.text)
                .child(display_name),
        );
        row.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn live_templates_template_row(
        &self,
        index: usize,
        uid: u64,
        key: &str,
        description: &str,
        depth: usize,
        deactivated: bool,
        modified: bool,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let indent = depth as f32 * TREE_INDENT;
        let is_selected = matches!(
            &self.live_templates_ui.selection,
            Some(Selection::Template(selected)) if *selected == uid
        );
        let row_text = row_template_text(key, description);
        let row_id = SharedString::from(format!("settings-live-templates-row-{index}"));
        let label_id = SharedString::from(format!("settings-live-templates-label-{index}"));
        let check_id = SharedString::from(format!("settings-live-templates-check-{index}"));
        let weak_row = cx.weak_entity();
        let weak_check = cx.weak_entity();
        let mut row = div()
            .id(row_id)
            .aria_label(row_text)
            .test_support()
            .relative()
            .h(px(ROW_HEIGHT))
            .w_full()
            .flex_none()
            .cursor_pointer()
            .when(is_selected, |this| this.bg(s.row_selected_bg))
            .when(!is_selected, |this| {
                this.hover(|style| style.bg(s.row_hover_bg))
            })
            .on_click(move |_: &ClickEvent, window, cx| {
                let _ = weak_row.update(cx, |this, cx| {
                    this.live_templates_click_row(index, window, cx);
                });
            })
            .child(
                div()
                    .absolute()
                    .left(px(CHECKBOX_LEFT + indent))
                    .top(px(CHECKBOX_TOP))
                    .child(controls::checkbox_box_state(
                        check_id,
                        if deactivated {
                            CheckState::Off
                        } else {
                            CheckState::On
                        },
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            let _ = weak_check.update(cx, |this, cx| {
                                this.live_templates_toggle_template_check(uid, cx);
                            });
                        },
                    )),
            );
        let key_color = if modified { s.link } else { s.text };
        let mut label = div()
            .id(label_id)
            .test_support()
            .absolute()
            .left(px(ROW_LABEL_LEFT + indent))
            .top(px(0.))
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(key_color)
            .child(key.to_string());
        if !description.is_empty() {
            label = label.child(
                div()
                    .text_color(s.text_secondary)
                    .child(format!(" ({description})")),
            );
        }
        row = row.child(label);
        row.into_any_element()
    }

    pub(super) fn live_templates_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.live_templates_ui;
        let effective = state.effective_draft_templates(cx);
        let rows = state.visible_rows_for(&effective);
        let selected_template: Option<LiveTemplate> = match &state.selection {
            Some(Selection::Template(uid)) => effective
                .iter()
                .find(|draft| draft.uid == *uid)
                .map(|draft| draft.template.clone()),
            _ => None,
        };
        let has_selection = state.selection.is_some();
        let has_template_selection = selected_template.is_some();
        let effective_templates: Vec<LiveTemplate> = effective
            .iter()
            .map(|draft| draft.template.clone())
            .collect();
        let has_deleted_defaults = defaults_missing(&effective_templates, &state.defaults);

        // ---------- 顶部「默认展开方式」----------
        let top_label = div()
            .id("settings-live-templates-default-expand-label")
            .test_support()
            .absolute()
            .left(px(LABEL_LEFT))
            .top(px(LABEL_TOP))
            .w(px(LABEL_WIDTH))
            .h(px(LABEL_HEIGHT))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .child(DEFAULT_EXPAND_LABEL);
        let default_expand_combo = {
            let weak = cx.weak_entity();
            settings_combo(
                "settings-live-templates-default-expand",
                state.default_shortcut.label().to_string(),
                TOP_COMBO_WIDTH,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.live_templates_toggle_menu(OpenMenu::DefaultExpand, cx);
                    });
                },
            )
        };
        let top_combo = div()
            .absolute()
            .left(px(TOP_COMBO_LEFT))
            .top(px(TOP_COMBO_TOP))
            .w(px(TOP_COMBO_WIDTH))
            .h(px(28.))
            .child(default_expand_combo);

        // ---------- 工具栏 ----------
        let add_button = {
            let weak = cx.weak_entity();
            toolbar_button(
                "settings-live-templates-add",
                "添加",
                1.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.live_templates_toggle_menu(OpenMenu::Add, cx);
                    });
                },
                plus_dropdown_icon(s.icon),
            )
        };
        let remove_button = {
            let weak = cx.weak_entity();
            toolbar_button(
                "settings-live-templates-remove",
                "移除",
                27.,
                has_selection,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.live_templates_remove_selected(window, cx);
                    });
                },
                minus_icon(if has_selection {
                    s.icon
                } else {
                    hsla(TOOLBAR_DISABLED)
                }),
            )
        };
        let duplicate_button = {
            let weak = cx.weak_entity();
            toolbar_button(
                "settings-live-templates-duplicate",
                "复制",
                53.,
                has_template_selection,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.live_templates_duplicate_selected(window, cx);
                    });
                },
                icon(
                    COPY_SVG,
                    12.,
                    13.,
                    if has_template_selection {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let restore_button = {
            let weak = cx.weak_entity();
            toolbar_button(
                "settings-live-templates-restore",
                "还原已删除的默认模板",
                79.,
                has_deleted_defaults,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.live_templates_restore_defaults(cx);
                    });
                },
                icon(
                    RESTORE_SVG,
                    14.,
                    13.,
                    if has_deleted_defaults {
                        s.icon
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    },
                ),
            )
        };
        let toolbar = div()
            .id("settings-live-templates-toolbar")
            .test_support()
            .relative()
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(remove_button)
            .child(duplicate_button)
            .child(restore_button);

        // ---------- 树体 ----------
        let mut row_elements = div().flex().flex_col().w_full();
        for (index, row) in rows.iter().enumerate() {
            match row {
                TreeRow::Group {
                    path,
                    depth,
                    expanded,
                    state: check_state,
                } => {
                    row_elements = row_elements.child(self.live_templates_group_row(
                        index,
                        path,
                        *depth,
                        *expanded,
                        *check_state,
                        s,
                        cx,
                    ));
                }
                TreeRow::Template {
                    uid,
                    key,
                    description,
                    depth,
                    deactivated,
                } => {
                    let modified = effective
                        .iter()
                        .find(|draft| draft.uid == *uid)
                        .is_some_and(|draft| {
                            template_is_modified(&draft.template, &state.defaults)
                        });
                    row_elements = row_elements.child(self.live_templates_template_row(
                        index,
                        *uid,
                        key,
                        description,
                        *depth,
                        *deactivated,
                        modified,
                        s,
                        cx,
                    ));
                }
            }
        }
        let tree_body = div()
            .id("settings-live-templates-tree")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("settings-live-templates-scroll")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&state.tree_scroll)
                    .pt(px(4.))
                    .pb(px(4.))
                    .child(row_elements),
            )
            .child(
                crate::api::kit::component::scroll::Scrollbar::vertical(&state.tree_scroll)
                    .mode(crate::api::kit::component::scroll::ScrollbarMode::Always)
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
            );
        let tree_box = div()
            .id("settings-live-templates-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(TREE_BOX_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(TREE_BOX_HEIGHT))
            .border_1()
            .border_color(s.border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(toolbar)
            .child(tree_body);

        let splitter = div()
            .id("settings-live-templates-splitter")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(SPLITTER_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(SPLITTER_HEIGHT));

        // ---------- 详情区 ----------
        let details_content: AnyElement = if let Some(template) = selected_template.as_ref() {
            let has_variables = !parse_variable_names(&template.text).is_empty();
            let has_context = context_other_enabled(&template.context);
            let abbreviation_input = Input::new(&state.abbreviation_input)
                .aria_label("缩写")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let description_input = Input::new(&state.description_input)
                .aria_label("描述")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let text_input = Textarea::new(&state.text_input)
                .aria_label("模板文本")
                .appearance(false)
                .bordered(false)
                .w_full()
                .h(px(28.))
                .text_color(s.text)
                .text_size(px(13.));
            let edit_variables_button = {
                let weak = cx.weak_entity();
                controls::outline_button(
                    "settings-live-templates-editor-edit-variables",
                    EDIT_VARIABLES_LABEL,
                    100.,
                    has_variables,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.live_templates_open_variables_dialog(window, cx);
                        });
                    },
                )
            };
            let expand_combo = {
                let weak = cx.weak_entity();
                settings_combo(
                    "settings-live-templates-editor-expand-with",
                    template_shortcut_label(template.shortcut, state.default_shortcut),
                    160.,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.live_templates_toggle_menu(OpenMenu::ExpandWith, cx);
                        });
                    },
                )
            };
            let reformat_row = {
                let weak = cx.weak_entity();
                controls::checkbox_row(
                    "settings-live-templates-editor-reformat",
                    REFORMAT_LABEL,
                    template.to_reformat,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let _ = weak.update(cx, |this, cx| {
                            this.live_templates_toggle_reformat(cx);
                        });
                    },
                )
            };
            let context_row = {
                let weak = cx.weak_entity();
                let mut row = div()
                    .id("settings-live-templates-editor-context-panel")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(200.))
                    .h(px(28.))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.));
                if !has_context {
                    row = row.child(icon(WARNING_SVG, 16., 16., hsla(WARNING_YELLOW)));
                }
                row.child(
                    div()
                        .id("settings-live-templates-editor-context-label")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(context_label(&template.context)),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-context-link")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.link)
                        .cursor_pointer()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.live_templates_toggle_menu(OpenMenu::Context, cx);
                            });
                        })
                        .child(if has_context {
                            LINK_CHANGE
                        } else {
                            LINK_DEFINE
                        }),
                )
            };
            let options_box = div()
                .id("settings-live-templates-editor-options")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(108.))
                .w(px(PAGE_WIDTH))
                .h(px(84.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.border)
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .top(px(4.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(OPTIONS_TITLE),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-expand-with-label")
                        .test_support()
                        .absolute()
                        .left(px(8.))
                        .top(px(28.))
                        .w(px(76.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(EXPAND_WITH_LABEL),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(88.))
                        .top(px(28.))
                        .w(px(160.))
                        .h(px(28.))
                        .child(expand_combo),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(276.))
                        .top(px(28.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .child(reformat_row),
                );
            let editor = div()
                .id("settings-live-templates-editor")
                .test_support()
                .relative()
                .w(px(PAGE_WIDTH))
                .h(px(DETAILS_CONTENT_HEIGHT))
                .child(
                    div()
                        .id("settings-live-templates-editor-abbreviation-label")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .w(px(60.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(EDIT_ABBREVIATION_LABEL),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-abbreviation")
                        .test_support()
                        .absolute()
                        .left(px(64.))
                        .top(px(0.))
                        .w(px(180.))
                        .h(px(28.))
                        .child(crate::api::kit::Styled::h(abbreviation_input, px(28.))),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-description-label")
                        .test_support()
                        .absolute()
                        .left(px(256.))
                        .top(px(0.))
                        .w(px(60.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(EDIT_DESCRIPTION_LABEL),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-description")
                        .test_support()
                        .absolute()
                        .left(px(320.))
                        .top(px(0.))
                        .w(px(276.))
                        .h(px(28.))
                        .child(crate::api::kit::Styled::h(description_input, px(28.))),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-text-label")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(36.))
                        .w(px(80.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(EDIT_TEMPLATE_TEXT_LABEL),
                )
                .child(
                    div()
                        .id("settings-live-templates-editor-text")
                        .test_support()
                        .absolute()
                        .left(px(80.))
                        .top(px(36.))
                        .w(px(516.))
                        .h(px(28.))
                        .child(crate::api::kit::Styled::h(text_input, px(28.))),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(80.))
                        .top(px(72.))
                        .w(px(100.))
                        .h(px(28.))
                        .child(edit_variables_button),
                )
                .child(options_box)
                .child(context_row);
            div()
                .id("settings-live-templates-details-content")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(DETAILS_CONTENT_TOP))
                .w(px(PAGE_WIDTH))
                .h(px(DETAILS_CONTENT_HEIGHT))
                .child(editor)
                .into_any_element()
        } else {
            div()
                .id("settings-live-templates-details-content")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(DETAILS_CONTENT_TOP))
                .w(px(PAGE_WIDTH))
                .h(px(DETAILS_CONTENT_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("settings-live-templates-empty")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(EMPTY_SELECTION_TEXT),
                )
                .into_any_element()
        };
        let details = div()
            .id("settings-live-templates-details")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(DETAILS_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(DETAILS_HEIGHT))
            .child(details_content);

        // ---------- 覆盖层：菜单 ----------
        let mut overlays: Vec<AnyElement> = Vec::new();
        if state.open_menu.is_some() {
            let weak = cx.weak_entity();
            overlays.push(
                div()
                    .id("settings-live-templates-overlay-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.live_templates_close_menu(cx));
                    })
                    .into_any_element(),
            );
        }
        match state.open_menu {
            Some(OpenMenu::DefaultExpand) => {
                let mut menu = div()
                    .id("settings-live-templates-default-expand-menu")
                    .test_support()
                    .absolute()
                    .left(px(TOP_COMBO_LEFT))
                    .top(px(36.))
                    .w(px(TOP_COMBO_WIDTH))
                    .p(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .occlude();
                for (shortcut, label) in DefaultShortcut::OPTIONS {
                    let selected = state.default_shortcut == shortcut;
                    let weak = cx.weak_entity();
                    menu = menu.child(menu_item(
                        format!(
                            "settings-live-templates-default-expand-option-{}",
                            shortcut.option_key()
                        ),
                        label.to_string(),
                        selected,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.live_templates_pick_default_shortcut(shortcut, cx);
                            });
                        },
                    ));
                }
                overlays.push(menu.into_any_element());
            }
            Some(OpenMenu::Add) => {
                let weak_template = cx.weak_entity();
                let weak_group = cx.weak_entity();
                let menu = div()
                    .id("settings-live-templates-add-menu")
                    .test_support()
                    .absolute()
                    .left(px(2.))
                    .top(px(66.))
                    .w(px(180.))
                    .p(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .occlude()
                    .child(menu_item(
                        "settings-live-templates-add-template".to_string(),
                        ADD_TEMPLATE_LABEL.to_string(),
                        false,
                        s,
                        move |_: &ClickEvent, window, cx| {
                            let _ = weak_template.update(cx, |this, cx| {
                                this.live_templates_add_template(window, cx);
                            });
                        },
                    ))
                    .child(menu_item(
                        "settings-live-templates-add-group".to_string(),
                        ADD_GROUP_LABEL.to_string(),
                        false,
                        s,
                        move |_: &ClickEvent, window, cx| {
                            let _ = weak_group.update(cx, |this, cx| {
                                this.live_templates_open_group_dialog(window, cx);
                            });
                        },
                    ));
                overlays.push(menu.into_any_element());
            }
            Some(OpenMenu::ExpandWith) => {
                let current_shortcut = selected_template
                    .as_ref()
                    .map(|template| template.shortcut)
                    .unwrap_or(TemplateShortcut::Default);
                let default_label =
                    template_shortcut_label(TemplateShortcut::Default, state.default_shortcut);
                let options = [
                    (TemplateShortcut::Default, default_label),
                    (TemplateShortcut::Space, "空格".to_string()),
                    (TemplateShortcut::Tab, "Tab".to_string()),
                    (TemplateShortcut::Enter, "Enter".to_string()),
                    (TemplateShortcut::None, "无".to_string()),
                ];
                let mut menu = div()
                    .id("settings-live-templates-editor-expand-with-menu")
                    .test_support()
                    .absolute()
                    .left(px(88.))
                    .top(px(340.))
                    .w(px(160.))
                    .p(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .flex()
                    .flex_col()
                    .occlude();
                for (shortcut, label) in options {
                    let selected = current_shortcut == shortcut;
                    let weak = cx.weak_entity();
                    menu = menu.child(menu_item(
                        format!(
                            "settings-live-templates-editor-expand-with-option-{}",
                            shortcut.option_key()
                        ),
                        label,
                        selected,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.live_templates_pick_template_shortcut(shortcut, cx);
                            });
                        },
                    ));
                }
                overlays.push(menu.into_any_element());
            }
            Some(OpenMenu::Context) => {
                let has_context = selected_template
                    .as_ref()
                    .map(|template| context_other_enabled(&template.context))
                    .unwrap_or(false);
                let weak = cx.weak_entity();
                let popup = div()
                    .id("settings-live-templates-context-popup")
                    .test_support()
                    .absolute()
                    .left(px(120.))
                    .top(px(478.))
                    .w(px(220.))
                    .p(px(8.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(controls::checkbox_box_state(
                                "settings-live-templates-context-option-other",
                                if has_context {
                                    CheckState::On
                                } else {
                                    CheckState::Off
                                },
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    cx.stop_propagation();
                                    let _ = weak.update(cx, |this, cx| {
                                        this.live_templates_toggle_context_other(cx);
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(s.text)
                                    .child(CONTEXT_ALL_PLACES),
                            ),
                    );
                overlays.push(popup.into_any_element());
            }
            None => {}
        }

        // ---------- 覆盖层：组名弹层 ----------
        if let Some(dialog) = state.group_dialog.as_ref() {
            let weak_cancel = cx.weak_entity();
            let weak_ok = cx.weak_entity();
            let weak_backdrop = cx.weak_entity();
            let input_element = Input::new(&dialog.input)
                .aria_label("模板组名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let mut panel = div()
                .id("settings-live-templates-group-dialog")
                .test_support()
                .absolute()
                .left(px(98.))
                .top(px(140.))
                .w(px(400.))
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
                        .child(GROUP_DIALOG_TITLE),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(GROUP_DIALOG_LABEL),
                )
                .child(
                    div()
                        .id("settings-live-templates-group-dialog-input")
                        .test_support()
                        .w_full()
                        .h(px(28.))
                        .child(crate::api::kit::Styled::h(input_element, px(28.))),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(s.text_secondary)
                        .child(GROUP_DIALOG_HINT),
                );
            if let Some(error) = &dialog.error {
                panel = panel.child(
                    div()
                        .id("settings-live-templates-group-dialog-error")
                        .test_support()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(s.error)
                        .child(error.clone()),
                );
            }
            panel = panel.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-live-templates-group-dialog-cancel",
                        BUTTON_CANCEL,
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_cancel.update(cx, |this, cx| {
                                this.live_templates_cancel_group_dialog(cx);
                            });
                        },
                    ))
                    .child(controls::outline_button(
                        "settings-live-templates-group-dialog-ok",
                        BUTTON_OK,
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_ok.update(cx, |this, cx| {
                                this.live_templates_confirm_group_dialog(cx);
                            });
                        },
                    )),
            );
            overlays.push(
                div()
                    .id("settings-live-templates-group-dialog-layer")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .child(
                        div()
                            .id("settings-live-templates-group-dialog-backdrop")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .size_full()
                            .occlude()
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let _ = weak_backdrop.update(cx, |this, cx| {
                                    this.live_templates_cancel_group_dialog(cx);
                                });
                            }),
                    )
                    .child(panel)
                    .into_any_element(),
            );
        }

        // ---------- 覆盖层：Edit Variables 弹层 ----------
        if let Some(dialog) = state.variables_dialog.as_ref() {
            let weak_cancel = cx.weak_entity();
            let weak_ok = cx.weak_entity();
            let weak_backdrop = cx.weak_entity();
            let header_cell = |width: f32, text: &'static str| {
                div()
                    .w(px(width))
                    .flex_none()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(s.text_secondary)
                    .child(text)
                    .into_any_element()
            };
            let mut rows_element = div()
                .id("settings-live-templates-variables-rows")
                .test_support()
                .flex()
                .flex_col()
                .w_full()
                .max_h(px(170.))
                .overflow_y_scroll();
            for (index, row) in dialog.rows.iter().enumerate() {
                let expression_input = Input::new(&row.expression_input)
                    .aria_label(format!("表达式 {}", row.name))
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(6.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                let default_input = Input::new(&row.default_input)
                    .aria_label(format!("默认值 {}", row.name))
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(6.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                let weak_skip = cx.weak_entity();
                rows_element = rows_element.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-live-templates-variable-row-{index}"
                        )))
                        .test_support()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(28.))
                        .child(
                            div()
                                .w(px(86.))
                                .flex_none()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .child(row.name.clone()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-live-templates-variable-expression-{index}"
                                )))
                                .test_support()
                                .w(px(130.))
                                .h(px(28.))
                                .child(crate::api::kit::Styled::h(expression_input, px(28.))),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-live-templates-variable-default-{index}"
                                )))
                                .test_support()
                                .w(px(120.))
                                .h(px(28.))
                                .child(crate::api::kit::Styled::h(default_input, px(28.))),
                        )
                        .child(div().w(px(76.)).flex_none().flex().items_center().child(
                            controls::checkbox_box_state(
                                SharedString::from(format!(
                                    "settings-live-templates-variable-skip-{index}"
                                )),
                                if row.always_stop_at {
                                    CheckState::On
                                } else {
                                    CheckState::Off
                                },
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    cx.stop_propagation();
                                    let _ = weak_skip.update(cx, |this, cx| {
                                        this.live_templates_toggle_variable_skip(index, cx);
                                    });
                                },
                            ),
                        )),
                );
            }
            let panel = div()
                .id("settings-live-templates-variables-dialog")
                .test_support()
                .absolute()
                .left(px(68.))
                .top(px(110.))
                .w(px(460.))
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
                        .child(VARIABLES_DIALOG_TITLE),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(header_cell(86., VARIABLES_COLUMN_NAME))
                        .child(header_cell(130., VARIABLES_COLUMN_EXPRESSION))
                        .child(header_cell(120., VARIABLES_COLUMN_DEFAULT))
                        .child(header_cell(76., VARIABLES_COLUMN_SKIP)),
                )
                .child(rows_element)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-live-templates-variables-dialog-cancel",
                            BUTTON_CANCEL,
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.live_templates_cancel_variables_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-live-templates-variables-dialog-ok",
                            BUTTON_OK,
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.live_templates_confirm_variables_dialog(cx);
                                });
                            },
                        )),
                );
            overlays.push(
                div()
                    .id("settings-live-templates-variables-dialog-layer")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .child(
                        div()
                            .id("settings-live-templates-variables-dialog-backdrop")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .size_full()
                            .occlude()
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let _ = weak_backdrop.update(cx, |this, cx| {
                                    this.live_templates_cancel_variables_dialog(cx);
                                });
                            }),
                    )
                    .child(panel)
                    .into_any_element(),
            );
        }

        let mut page = div()
            .id("settings-live-templates-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(top_label)
            .child(top_combo)
            .child(tree_box)
            .child(splitter)
            .child(details);
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
