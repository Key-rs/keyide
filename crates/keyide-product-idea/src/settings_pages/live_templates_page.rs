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

use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{
    Input, InputEvent, InputState, Textarea, TextareaState,
};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls::{self, CheckState};

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.editor.live-templates";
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

fn parse_default_templates() -> Vec<LiveTemplate> {
    let Ok(value) = keyide_platform::serde_json::from_str::<Value>(DEFAULT_TEMPLATES_JSON) else {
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
    tree_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl LiveTemplatesUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let defaults = parse_default_templates();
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
            tree_scroll: keyide_ui::api::kit::ScrollHandle::new(),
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

    fn load_selected_inputs(&self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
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
        cx: &mut Context<IdeaSettingsPages>,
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
    cx: &mut Context<IdeaSettingsPages>,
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
            keyide_ui::api::kit::component::Icon::default()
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

impl IdeaSettingsPages {
    pub(super) fn live_templates_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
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
                keyide_ui::api::kit::component::scroll::Scrollbar::vertical(&state.tree_scroll)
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
                        .child(keyide_ui::api::kit::Styled::h(abbreviation_input, px(28.))),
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
                        .child(keyide_ui::api::kit::Styled::h(description_input, px(28.))),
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
                        .child(keyide_ui::api::kit::Styled::h(text_input, px(28.))),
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
                        .child(keyide_ui::api::kit::Styled::h(input_element, px(28.))),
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
                                .child(keyide_ui::api::kit::Styled::h(expression_input, px(28.))),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!(
                                    "settings-live-templates-variable-default-{index}"
                                )))
                                .test_support()
                                .w(px(120.))
                                .h(px(28.))
                                .child(keyide_ui::api::kit::Styled::h(default_input, px(28.))),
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

const DEFAULT_TEMPLATES_JSON: &str = r#"[{"group":"HTML/XML","templates":[{"key":"T","text":"<$TAG$>$SELECTION$</$TAGNAME$>","description":"使用 <tag></tag> 包围","shortcut":"TAB","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"TAG","expression":"","default_value":"","always_stop_at":true},{"name":"TAGNAME","expression":"firstWord(TAG)","default_value":"\"\"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_COMMENT":true,"JAVA_STRING":false,"XML":false,"XML_TEXT":true,"XML_TAG":true,"HTML":true,"JSX_HTML":true,"TSX_HTML":true,"JSP":true,"COMPLETION":false,"OTHER":false}},{"key":"CD","text":"<![CDATA[\n$SELECTION$\n]]>","description":"使用 CDATA 部分包围","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XML_TEXT":true,"HTML":false,"JSP":true,"COMPLETION":false,"OTHER":false}}]},{"group":"Java","templates":[{"key":"fori","text":"for(int $INDEX$ = 0; $INDEX$ < $LIMIT$; $INDEX$++) {\n  $END$\n}","description":"Create iteration loop","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"INDEX","expression":"suggestIndexName()","default_value":"","always_stop_at":true},{"name":"LIMIT","expression":"","default_value":"","always_stop_at":true}],"context":{"JAVA_STATEMENT":true}},{"key":"else-if","text":"else if($CONDITION$){\n$END$\n} ","description":"Add else-if branch","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"CONDITION","expression":"","default_value":"","always_stop_at":true}],"context":{"JAVA_ELSE_PLACE":true}},{"key":"itar","text":"for(int $INDEX$ = 0; $INDEX$ < $ARRAY$.length; $INDEX$++) {\n  $ELEMENT_TYPE$ $VAR$ = $ARRAY$[$INDEX$];\n  $END$\n}","description":"遍历数组元素","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"INDEX","expression":"suggestIndexName()","default_value":"","always_stop_at":true},{"name":"ARRAY","expression":"arrayVariable()","default_value":"\"array\"","always_stop_at":true},{"name":"ELEMENT_TYPE","expression":"componentTypeOf(ARRAY)","default_value":"","always_stop_at":false},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"itco","text":"for($ITER_TYPE$ $ITER$ = $COLLECTION$.iterator(); $ITER$.hasNext(); ) {\n  $ELEMENT_TYPE$ $VAR$ =$CAST$ $ITER$.next();\n  $END$\n}","description":"遍历 java.util.Collection 的元素","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ITER","expression":"suggestVariableName()","default_value":"","always_stop_at":true},{"name":"COLLECTION","expression":"variableOfType(\"java.util.Collection\")","default_value":"\"collection\"","always_stop_at":true},{"name":"ELEMENT_TYPE","expression":"guessElementType(COLLECTION)","default_value":"\"Object\"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true},{"name":"ITER_TYPE","expression":"rightSideType()","default_value":"\"java.util.Iterator\"","always_stop_at":false},{"name":"CAST","expression":"castToLeftSideType()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"iten","text":"while($ENUM$.hasMoreElements()){\n  $TYPE$ $VAR$ = $CAST$ $ENUM$.nextElement();\n  $END$\n}","description":"遍历 java.util.Enumeration","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ENUM","expression":"variableOfType(\"java.util.Enumeration\")","default_value":"\"enumeration\"","always_stop_at":true},{"name":"TYPE","expression":"rightSideType()","default_value":"\"Object\"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true},{"name":"CAST","expression":"castToLeftSideType()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"itit","text":"while($ITER$.hasNext()){\n  $TYPE$ $VAR$ = $CAST$ $ITER$.next();\n  $END$\n}","description":"遍历 java.util.Iterator","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ITER","expression":"variableOfType(\"java.util.Iterator\")","default_value":"\"iterator\"","always_stop_at":true},{"name":"TYPE","expression":"rightSideType()","default_value":"\"Object\"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true},{"name":"CAST","expression":"castToLeftSideType()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"itli","text":"for (int $INDEX$ = 0; $INDEX$ < $LIST$.size(); $INDEX$++) {\n  $ELEMENT_TYPE$ $VAR$ = $CAST$ $LIST$.get($INDEX$);\n  $END$\n}","description":"遍历 java.util.List 的元素","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"INDEX","expression":"suggestIndexName()","default_value":"","always_stop_at":true},{"name":"LIST","expression":"variableOfType(\"java.util.List\")","default_value":"\"list\"","always_stop_at":true},{"name":"ELEMENT_TYPE","expression":"guessElementType(LIST)","default_value":"\"Object\"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"\"o\"","always_stop_at":true},{"name":"CAST","expression":"castToLeftSideType()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"itm","text":"for (java.util.Map.Entry<$KEY_TYPE$, $VALUE_TYPE$> $ENTRY$: $MAP$.entrySet()) {\n  $KEY_TYPE$ $KEY$ = $ENTRY$.getKey();\n  $VALUE_TYPE$ $VALUE$ = $ENTRY$.getValue();\n  $END$\n}","description":"迭代 java.util.Map 的键和值","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"MAP","expression":"variableOfType(\"java.util.Map\")","default_value":"\"map\"","always_stop_at":true},{"name":"KEY_TYPE","expression":"typeParameterOf(MAP,\"0\")","default_value":"","always_stop_at":false},{"name":"VALUE_TYPE","expression":"typeParameterOf(MAP,\"1\")","default_value":"","always_stop_at":false},{"name":"ENTRY","expression":"suggestVariableName()","default_value":"\"entry\"","always_stop_at":true},{"name":"KEY","expression":"suggestVariableName()","default_value":"\"key\"","always_stop_at":true},{"name":"VALUE","expression":"suggestVariableName()","default_value":"\"value\"","always_stop_at":true}],"context":{"JAVA_STATEMENT":true}},{"key":"ittok","text":"for (java.util.StringTokenizer $TOKENIZER$ = new java.util.StringTokenizer($STRING$); $TOKENIZER$.hasMoreTokens(); ) {\n    String $VAR$ = $TOKENIZER_COPY$.nextToken();\n    $END$\n}\n","description":"从字符串遍历标记","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"TOKENIZER","expression":"suggestVariableName()","default_value":"\"tokenizer\"","always_stop_at":true},{"name":"STRING","expression":"variableOfType(\"java.lang.String\")","default_value":"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"\"token\"","always_stop_at":true},{"name":"TOKENIZER_COPY","expression":"TOKENIZER  ","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"ritar","text":"for(int $INDEX$ = $ARRAY$.length - 1; $INDEX$ >= 0; $INDEX$--) {\n  $ELEMENT_TYPE$ $VAR$ = $ARRAY$[$INDEX$];\n  $END$\n}","description":"以相反顺序遍历数组的元素","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"INDEX","expression":"suggestIndexName()","default_value":"","always_stop_at":true},{"name":"ARRAY","expression":"arrayVariable()","default_value":"\"array\"","always_stop_at":true},{"name":"ELEMENT_TYPE","expression":"componentTypeOf(ARRAY)","default_value":"","always_stop_at":false},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"iter","text":"for ($ELEMENT_TYPE$ $VAR$ : $ITERABLE_TYPE$) {\n  $END$\n}","description":"迭代可迭代对象或数组","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ITERABLE_TYPE","expression":"iterableVariable()","default_value":"","always_stop_at":true},{"name":"ELEMENT_TYPE","expression":"iterableComponentType(ITERABLE_TYPE)","default_value":"\"java.lang.Object\"","always_stop_at":false},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"inst","text":"if ($EXPR$ instanceof $TYPE$) {\r\n  $TYPE$ $VAR$ = ($TYPE$)$EXPR$;\r\n  $END$\r\n}","description":"检查包含 instanceof 的对象类型并向下转换","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"EXPR","expression":"variableOfType(\"Object\")","default_value":"expr","always_stop_at":true},{"name":"TYPE","expression":"subtypes(typeOfVariable(EXPR))","default_value":"","always_stop_at":true},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"lst","text":"$ARRAY$[$ARRAY$.length - 1]","description":"提取数组的最后一个元素","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"arrayVariable()","default_value":"array","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_EXPRESSION":true}},{"key":"mn","text":"$VAR$ = Math.min($VAR$, $END$);","description":"为变量设置较小的值","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR","expression":"variableOfType(\"double\")","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"mx","text":"$VAR$ = Math.max($VAR$, $END$);","description":"为变量设置较大的值","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR","expression":"variableOfType(\"double\")","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"psvm","text":"public static void main(String[] args){\r\n  $END$\r\n}","description":"main() 方法声明","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITHOUT_INSTANCE_MAIN":true}},{"key":"main","text":"public static void main(String[] args){\r\n  $END$\r\n}","description":"main() 方法声明","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITHOUT_INSTANCE_MAIN":true}},{"key":"toar","text":"$COLLECTION$.toArray(new $COMPONENT_TYPE$[0])$END$","description":"将 java.util.Collection 的元素存储到数组中","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"COMPONENT_TYPE","expression":"componentTypeOf(expectedType())","default_value":"\"Object\"","always_stop_at":true},{"name":"COLLECTION","expression":"variableOfType(\"java.util.Collection\")","default_value":"collection","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_EXPRESSION":true}},{"key":"lazy","text":"if ($VAR$ == null) {\n  $VAR$ = new $TYPE$($END$);\n}","description":"执行延迟初始化","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR","expression":"variableOfType(\"java.lang.Object\")","default_value":"","always_stop_at":true},{"name":"TYPE","expression":"subtypes(typeOfVariable(VAR))","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"inn","text":"if ($VAR$ != null) {\n$END$\n}","description":"插入 'if not null' 语句","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR","expression":"suggestFirstVariableName(\"Object\")","default_value":"var","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"ifn","text":"if ($VAR$ == null) {\n$END$\n}","description":"插入 'if null' 语句","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR","expression":"suggestFirstVariableName(\"Object\")","default_value":"var","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"geti","text":"public static $CLASS_NAME$ getInstance() {\r\n  return $VALUE$;\r\n}","description":"插入单一实例方法 getInstance","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"CLASS_NAME","expression":"className","default_value":"","always_stop_at":false},{"name":"VALUE","expression":"variableOfType(CLASS_NAME)","default_value":"null","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_DECLARATION":true}},{"key":"St","text":"String ","description":"String","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true,"JAVA_DECLARATION":true,"JAVA_EXPRESSION":false}},{"key":"psf","text":"public static final ","description":"public static final","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_DECLARATION":true}},{"key":"prsf","text":"private static final ","description":"private static final","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_DECLARATION":true}},{"key":"psfi","text":"public static final int ","description":"public static final int","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_DECLARATION":true}},{"key":"psfs","text":"public static final String ","description":"public static final String","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_DECLARATION":true}},{"key":"thr","text":"throw new ","description":"抛出新","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"serr","text":"System.err.println($END$);","description":"将一个字符串打印到 System.err","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"serrc","text":"System.err::println","description":"System.err::println","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_CONSUMER":true}},{"key":"sout","text":"System.out.println($END$);","description":"将一个字符串打印到 System.out","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"iop","text":"IO.println($END$);","description":"使用 IO 软件包打印字符串","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_LANG_IO_STATEMENT":true}},{"key":"ior","text":"IO.readln($END$);","description":"使用 IO 软件包读取字符串","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_LANG_IO_STATEMENT":true}},{"key":"soutc","text":"System.out::println","description":"System.out::println","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_CONSUMER":true}},{"key":"souf","text":"System.out.printf(\"$END$\");","description":"将一个格式化字符串打印到 System.out","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"soutm","text":"System.out.println(\"$CLASS_NAME$.$METHOD_NAME$\");","description":"将当前类和方法名称打印到 System.out","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"CLASS_NAME","expression":"className()","default_value":"","always_stop_at":false},{"name":"METHOD_NAME","expression":"methodName()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"soutp","text":"System.out.println($FORMAT$);","description":"将方法形参名称和值打印到 System.out","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"FORMAT","expression":"parameterInfo()","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"soutv","text":"System.out.println(\"$EXPR_COPY$ = \" + $EXPR$);","description":"将一个值打印到 System.out","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"EXPR","expression":"variableOfType(\"\")","default_value":"\"expr\"","always_stop_at":true},{"name":"EXPR_COPY","expression":"escapeString(EXPR)","default_value":"","always_stop_at":false}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"C","text":"java.util.concurrent.Callable<$RET$> callable = new java.util.concurrent.Callable<$RET$>() {\n  public $RET$ call() throws Exception {\n    $SELECTION$\n    $END$ \n  }\n};","description":"使用可调用对象包围","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"RET","expression":"","default_value":"\"java.lang.Object\"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"RL","text":"$LOCK$.readLock().lock();\ntry { \n  $SELECTION$\n} finally {\n  $LOCK$.readLock().unlock();\n}\n","description":"使用 ReadWriteLock.readLock 包围","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"LOCK","expression":"variableOfType(\"java.util.concurrent.locks.ReadWriteLock\")","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"WL","text":"$LOCK$.writeLock().lock();\ntry { \n  $SELECTION$\n} finally {\n  $LOCK$.writeLock().unlock();\n}\n","description":"使用 ReadWriteLock.writeLock 包围","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"LOCK","expression":"variableOfType(\"java.util.concurrent.locks.ReadWriteLock\")","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"I","text":"for ($ELEMENT_TYPE$ $VAR$ : $SELECTION$) {\n  $END$\n}\n","description":"迭代可迭代对象或数组","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ELEMENT_TYPE","expression":"iterableComponentType(SELECTION)","default_value":"\"java.lang.Object\"","always_stop_at":false},{"name":"VAR","expression":"suggestVariableName()","default_value":"","always_stop_at":true}],"context":{"JAVA_CODE":false,"JAVA_STATEMENT":true}},{"key":"sts","text":"try (var scope = java.util.concurrent.StructuredTaskScope.open()) {\n    $END$\n    scope.join();\n} catch (InterruptedException e) {\n    // TODO: handle interrupted exception\n}  catch (java.util.concurrent.ExecutionException e) {\n    // TODO: handle execution exception\n}","description":"创建并打开 StructuredTaskScope","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_CODE":false,"JAVA_STATEMENT_WITH_STRUCTURED_CONCURRENCY_STATIC_FACTORY_METHODS_WITH_EXECUTION_EXCEPTION":true}}]},{"group":"Java//Instance 'main' methods for implicitly declared classes","templates":[{"key":"psvm","text":"void main(){\r\n  $END$\r\n}","description":"void main()","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_IMPLICIT_CLASS_DECLARATION":true}},{"key":"main","text":"void main(){\r\n  $END$\r\n}","description":"void main()","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_IMPLICIT_CLASS_DECLARATION":true}},{"key":"psvma","text":"void main(String[] args){\r\n  $END$\r\n}","description":"void main(String[] args)","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_IMPLICIT_CLASS_DECLARATION":true}},{"key":"maina","text":"void main(String[] args){\r\n  $END$\r\n}","description":"void main(String[] args)","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_IMPLICIT_CLASS_DECLARATION":true}}]},{"group":"Java//Instance 'main' methods for normal classes","templates":[{"key":"psvm","text":"static void main(){\r\n  $END$\r\n}","description":"static void main()","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITH_INSTANCE_MAIN":true}},{"key":"main","text":"static void main(){\r\n  $END$\r\n}","description":"static void main()","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITH_INSTANCE_MAIN":true}},{"key":"psvma","text":"static void main(String[] args){\r\n  $END$\r\n}","description":"static void main(String[] args)","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITH_INSTANCE_MAIN":true}},{"key":"maina","text":"static void main(String[] args){\r\n  $END$\r\n}","description":"static void main(String[] args)","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JAVA_NORMAL_CLASS_DECLARATION_WITH_INSTANCE_MAIN":true}}]},{"group":"Shell Script","templates":[{"key":"fori","text":"for $INDEX$ in $LOOP_ITEMS$ ; do\n    $END$$SELECTION$\ndone","description":"For loop in list","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"INDEX","expression":"","default_value":"\"i\"","always_stop_at":true},{"name":"LOOP_ITEMS","expression":"","default_value":"\"{1..5}\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"cmd","text":"`$COMMAND$`","description":"命令替换","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"COMMAND","expression":"","default_value":"\"command\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"cmd success check","text":"if [[ $? == 0 ]]; then\n    echo \"Succeed\"$END$\nelse\n    echo \"Failed\"\nfi","description":"Cmd 成功检查","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"tar compress","text":"tar -czvf $ARCHIVE$.tar.gz $DIRECTORY$","description":"tar 压缩","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARCHIVE","expression":"","default_value":"\"/path/to/archive\"","always_stop_at":true},{"name":"DIRECTORY","expression":"","default_value":"\"/path/to/directory\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"tar decompress","text":"tar -C $DIRECTORY$ -xzvf $ARCHIVE$.tar.gz","description":"tar 解压缩","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"DIRECTORY","expression":"","default_value":"\"/extract/to/path\"","always_stop_at":true},{"name":"ARCHIVE","expression":"","default_value":"\"/path/to/archive\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"mkdir","text":"mkdir \"$DIRECTORY$\"","description":"创建目录","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"DIRECTORY","expression":"","default_value":"\"dirname\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"git branch create","text":"git checkout -b $BRANCH$","description":"创建分支","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"BRANCH","expression":"","default_value":"\"branch_name\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"git push","text":"git push origin $BRANCH$","description":"将分支推送到远程","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"BRANCH","expression":"","default_value":"\"branch_name\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"git commit","text":"git commit -m \"$MESSAGE$\"","description":"提交更改","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"MESSAGE","expression":"","default_value":"\"commit_message\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"curl","text":"curl --request $METHOD$ -sL \\\n     --url '$URL$'\\\n     --output '$FILE$'","description":"HTTP 请求","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"METHOD","expression":"enum(\"GET\",\"POST\",\"PUT\",\"DELETE\")","default_value":"","always_stop_at":true},{"name":"URL","expression":"","default_value":"\"http://example.com\"","always_stop_at":true},{"name":"FILE","expression":"","default_value":"\"./path/to/file\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"rm","text":"rm $PARAM$ $PATH$","description":"移除文件或目录","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"PARAM","expression":"enum(\"-f\",\"-d\")","default_value":"","always_stop_at":true},{"name":"PATH","expression":"","default_value":"\"./path/file\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"find","text":"find $PATH$ -type $PARAM$ -name \"$NAME$\"","description":"查找文件或目录","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"PATH","expression":"","default_value":"\"./path\"","always_stop_at":true},{"name":"PARAM","expression":"enum(\"f\",\"d\")","default_value":"","always_stop_at":true},{"name":"NAME","expression":"","default_value":"\"file_name\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"heredoc","text":"<<EOF\n    $TEXT$$END$\nEOF","description":"多行字符串","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"TEXT","expression":"","default_value":"\"text\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"xargs","text":" | xargs $COMMAND$","description":"从标准输入执行命令","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"COMMAND","expression":"","default_value":"\"command\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"system info linux","text":"lsb_release -a","description":"Linux 系统信息","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"system info mac","text":"sw_vers","description":"Mac OS 系统信息","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"system kernel info","text":"uname -a","description":"内核信息","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array create","text":"$ARRAY$=($ITEMS$)\n","description":"创建数组","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true},{"name":"ITEMS","expression":"","default_value":"\"item1 item2 item3\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array all","text":"${$ARRAY$[@]}\n","description":"所有数组元素","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array at index","text":"${$ARRAY$[$INDEX$]}\n","description":"索引处的元素","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true},{"name":"INDEX","expression":"","default_value":"\"index\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array length","text":"${#$ARRAY$[@]}\n","description":"数组长度","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array delete","text":"unset $ARRAY$\n","description":"删除数组","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array delete at","text":"unset $ARRAY$[$INDEX$]\n","description":"从数组中删除","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true},{"name":"INDEX","expression":"","default_value":"\"index\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array set element","text":"$ARRAY$[$INDEX$]=$VALUE$\n","description":"索引处的数组集合元素","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true},{"name":"INDEX","expression":"","default_value":"\"index\"","always_stop_at":true},{"name":"VALUE","expression":"","default_value":"\"value\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array add","text":"$ARRAY$+=($ITEM$)\n","description":"将新条目添加到数组末尾","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true},{"name":"ITEM","expression":"","default_value":"\"item\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}},{"key":"array iteration","text":"for item in ${$ARRAY$[@]}; do\n    echo \"$item\"$END$\ndone\n","description":"遍历数组","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":false,"use_static_import":null,"deactivated":false,"variables":[{"name":"ARRAY","expression":"","default_value":"\"myArray\"","always_stop_at":true}],"context":{"SHELL_SCRIPT":true,"OTHER":false}}]},{"group":"Zen HTML","templates":[{"key":"!!!","text":"<!doctype html>","description":"<!doctype html>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!!!4t","text":"<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \"http://www.w3.org/TR/html4/loose.dtd\">","description":"<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\" \"http://www.w3.org/TR/html4/loose.dtd\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!!!4s","text":"<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\" \"http://www.w3.org/TR/html4/strict.dtd\">","description":"<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\" \"http://www.w3.org/TR/html4/strict.dtd\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!!!xt","text":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">","description":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!!!xs","text":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">","description":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!!!xxs","text":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">","description":"<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"c","text":"<!-- $END$ -->","description":"<!-- -->","shortcut":"NONE","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"cc:ie6","text":"<!--[if lte IE 6]>\n  $END$\n<![endif]-->","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"cc:ie","text":"<!--[if IE]>\n  $END$\n<![endif]-->","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"cc:noie","text":"<!--[if !IE]><!-->\n  $END$\n<!--<![endif]-->","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"!","text":"<!doctype html>\n<html lang=\"$ENV_LOCALE$\">\n<head>\n<meta charset=\"$CHARSET$\">\n             <meta name=\"viewport\" content=\"width=$WIDTH$, user-scalable=$SCALABLE$, initial-scale=$INITIAL_SCALE$, maximum-scale=$MAX_SCALE$, minimum-scale=$MIN_SCALE$\">\n                         <meta http-equiv=\"X-UA-Compatible\" content=\"ie=$IE$\">\n             <title>$TITLE$</title>\n</head>\n<body>\n  $END$\n</body>\n</html>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ENV_LOCALE","expression":"","default_value":"\"en\"","always_stop_at":true},{"name":"CHARSET","expression":"","default_value":"\"UTF-8\"","always_stop_at":true},{"name":"WIDTH","expression":"","default_value":"\"device-width\"","always_stop_at":true},{"name":"SCALABLE","expression":"","default_value":"\"no\"","always_stop_at":true},{"name":"INITIAL_SCALE","expression":"","default_value":"\"1.0\"","always_stop_at":true},{"name":"MAX_SCALE","expression":"","default_value":"\"1.0\"","always_stop_at":true},{"name":"MIN_SCALE","expression":"","default_value":"\"1.0\"","always_stop_at":true},{"name":"IE","expression":"","default_value":"\"edge\"","always_stop_at":true},{"name":"TITLE","expression":"","default_value":"\"Document\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"a","text":"<a href=\"$VAR0$\">$END$</a>","description":"<a href=\"...\">...</a>","shortcut":"NONE","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"a:link","text":"<a href=\"http://$VAR0$\">$END$</a>","description":"<a href=\"http://...\">...</a>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"a:mail","text":"<a href=\"mailto:$VAR0$\">$END$</a>","description":"<a href=\"mailto:...\">...</a>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"a:tel","text":"<a href=\"tel:+$VAR0$\">$END$</a>","description":"<a href=\"tel:+...\">...</a>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"abbr","text":"<abbr title=\"$VAR0$\">$END$</abbr>","description":"<abbr title=\"...\">...</abbr>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"acronym","text":"<acronym title=\"$VAR0$\">$END$</acronym>","description":"<acronym title=\"...\">...</acronym>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"base","text":"<base href=\"$VAR0$\">","description":"<base href=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"basefont","text":"<basefont>","description":"<basefont>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"br","text":"<br>","description":"<br>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true}},{"key":"frame","text":"<frame>","description":"<frame>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"hr","text":"<hr>","description":"<hr>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true}},{"key":"bdo","text":"<bdo dir=\"$VAR0$\">$END$</bdo>","description":"<bdo dir=\"...\">...</bdo>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"bdo:r","text":"<bdo dir=\"rtl\">$END$</bdo>","description":"<bdo dir=\"rtl\">...</bdo>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"bdo:l","text":"<bdo dir=\"ltr\">$END$</bdo>","description":"<bdo dir=\"ltr\">...</bdo>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"col","text":"<col>","description":"<col>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link","text":"<link rel=\"stylesheet\" href=\"$END$\">","description":"<link rel=\"stylesheet\" href=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:css","text":"<link rel=\"stylesheet\" href=\"$STYLE$.css\" >","description":"<link rel=\"stylesheet\" href=\"style.css\" >","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"STYLE","expression":"","default_value":"\"style\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:import","text":"<link rel=\"import\" href=\"$HTML$.html\">","description":"<link rel=\"import\" href=\"\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"HTML","expression":"","default_value":"\"component\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:im","text":"<link rel=\"import\" href=\"$HTML$.html\">","description":"<link rel=\"import\" href=\"\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"HTML","expression":"","default_value":"\"component\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:print","text":"<link rel=\"stylesheet\" href=\"$STYLE$.css\" media=\"print\">","description":"<link rel=\"stylesheet\" href=\"print.css\" media=\"print\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"STYLE","expression":"","default_value":"\"print\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:favicon","text":"<link rel=\"shortcut icon\" href=\"$FAVICON$\" type=\"image/x-icon\">","description":"<link rel=\"shortcut icon\" href=\"favicon.ico\" type=\"image/x-icon\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"FAVICON","expression":"","default_value":"\"favicon.ico\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:touch","text":"<link rel=\"apple-touch-icon\" href=\"$FAVICON$\">","description":"<link rel=\"apple-touch-icon\" href=\"favicon.png\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"FAVICON","expression":"","default_value":"\"favicon.png\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:rss","text":"<link rel=\"alternate\" href=\"$RSS$\" type=\"application/rss+xml\" title=\"RSS\">","description":"<link rel=\"alternate\" href=\"rss.xml\" type=\"application/rss+xml\" title=\"RSS\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"RSS","expression":"","default_value":"\"rss.xml\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"link:atom","text":"<link rel=\"alternate\" href=\"$ATOM$\" type=\"application/atom+xml\" title=\"Atom\">","description":"<link rel=\"alternate\" href=\"atom.xml\" type=\"application/atom+xml\" title=\"Atom\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ATOM","expression":"","default_value":"\"atom.xml\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta","text":"<meta>","description":"<meta>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:utf","text":"<meta http-equiv=\"Content-Type\" content=\"text/html;charset=UTF-8\">","description":"<meta http-equiv=\"Content-Type\" content=\"text/html;charset=UTF-8\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:win","text":"<meta http-equiv=\"Content-Type\" content=\"text/html;charset=windows-1251\">","description":"<meta http-equiv=\"Content-Type\" content=\"text/html;charset=Win-1251\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:edge","text":"<meta http-equiv=\"X-UA-Compatible\" content=\"ie=$IE$\">","description":"<meta http-equiv=\"X-UA-Compatible\" content=\"ie=edge\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"IE","expression":"","default_value":"\"edge\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:vp","text":"<meta name=\"viewport\" content=\"width=$WIDTH$, initial-scale=$INITIAL_SCALE$\">","description":"<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"WIDTH","expression":"","default_value":"\"device-width\"","always_stop_at":true},{"name":"INITIAL_SCALE","expression":"","default_value":"\"1.0\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:compat","text":"<meta http-equiv=\"X-UA-Compatible\" content=\"$VAR0$\">","description":"<meta http-equiv=\"X-UA-Compatible\" content=\"IE=7\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"IE=7\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"meta:redirect","text":"<meta http-equiv=\"refresh\" content=\"0; url=$URL$\">","description":"<meta http-equiv=\"refresh\" content=\"0; url=http://example.com\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"URL","expression":"","default_value":"\"http://example.com\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"style","text":"<style>$END$</style>","description":"<style>...</style>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true}},{"key":"script","text":"<script !src=\"\">$END$</script>","description":"<script>...</script>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"script:src","text":"<script src=\"$END$\"></script>","description":"<script src=\"...\">...</script>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"img","text":"<img src=\"$VAR0$\" alt=\"$VAR1$\">","description":"<img src=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"img:s","text":"<img src=\"$VAR1$\" alt=\"$VAR2$\" srcset=\"$VAR0$\">","description":"<img src=\"...\" alt=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"img:srcset","text":"<img src=\"$VAR1$\" alt=\"$VAR2$\" srcset=\"$VAR0$\">","description":"<img src=\"...\" alt=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"img:z","text":"<img src=\"$VAR2$\" alt=\"$VAR3$\" sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<img src=\"...\" alt=\"...\" sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"img:sizes","text":"<img src=\"$VAR2$\" alt=\"$VAR3$\" sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<img src=\"...\" alt=\"...\" sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"picture","text":"<picture></picture>","description":"<picture></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src","text":"<source>","description":"<source>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:sc","text":"<source src=\"$VAR0$\" type=\"$VAR1$\">","description":"<source src=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:src","text":"<source src=\"$VAR0$\" type=\"$VAR1$\">","description":"<source src=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:s","text":"<source srcset=\"$VAR0$\">","description":"<source srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:srcset","text":"<source srcset=\"$VAR0$\">","description":"<source srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:m","text":"<source media=\"($VAR0$)\" srcset=\"$VAR1$\">","description":"<source media=\"(...)\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:media","text":"<source media=\"($VAR0$)\" srcset=\"$VAR1$\">","description":"<source media=\"(...)\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:t","text":"<source srcset=\"$VAR0$\" type=\"$VAR1$\">","description":"<source srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:type","text":"<source srcset=\"$VAR0$\" type=\"$VAR1$\">","description":"<source srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:z","text":"<source sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<source sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:sizes","text":"<source sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<source sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:mt","text":"<source media=\"($VAR0$)\" srcset=\"$VAR1$\" type=\"$VAR2$\">","description":"<source media=\"(...)\" srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:media:type","text":"<source media=\"($VAR0$)\" srcset=\"$VAR1$\" type=\"$VAR2$\">","description":"<source media=\"(...)\" srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:mz","text":"<source media=\"($VAR0$)\" srcset=\"$VAR2$\" sizes=\"$VAR1$\">","description":"<source media=\"(...)\" srcset=\"...\" sizes=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:media:sizes","text":"<source media=\"($VAR0$)\" srcset=\"$VAR2$\" sizes=\"$VAR1$\">","description":"<source media=\"(...)\" srcset=\"...\" sizes=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"src:zt","text":"<source sizes=\"$VAR0$\" srcset=\"$VAR1$\" type=\"$VAR2$\">","description":"<source sizes=\"...\" srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"source:sizes:type","text":"<source sizes=\"$VAR0$\" srcset=\"$VAR1$\" type=\"$VAR2$\">","description":"<source sizes=\"...\" srcset=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"image/\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"iframe","text":"<iframe src=\"$VAR0$\" frameborder=\"0\">$END$</iframe>","description":"<iframe src=\"...\" frameborder=\"0\">...</iframe>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"embed","text":"<embed src=\"$VAR0$\" type=\"$VAR1$\">","description":"<embed src=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"object","text":"<object data=\"$VAR0$\" type=\"$VAR1$\">$END$</object>","description":"<object data=\"...\" type=\"...\">...</object>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"param","text":"<param name=\"$VAR0$\" value=\"$VAR1$\">","description":"<param name=\"...\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"map","text":"<map name=\"$VAR0$\">$END$</map>","description":"<map name=\"...\">...</map>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"area","text":"<area shape=\"$VAR0$\" coords=\"$VAR1$\" href=\"$VAR2$\" alt=\"$VAR3$\">","description":"<area shape=\"...\" coords=\"...\" href=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"area:d","text":"<area shape=\"default\" coords=\"$COORDS$\" href=\"$VAR0$\" alt=\"$VAR1$\">","description":"<area shape=\"default\" coords=\"...\" href=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"COORDS","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"area:c","text":"<area shape=\"circle\" coords=\"$VAR0$\" href=\"$VAR1$\" alt=\"$VAR2$\">","description":"<area shape=\"circle\" coords=\"...\" href=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"area:r","text":"<area shape=\"rect\" coords=\"$VAR0$\" href=\"$VAR1$\" alt=\"$VAR2$\">","description":"<area shape=\"rect\" coords=\"...\" href=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"area:p","text":"<area shape=\"poly\" coords=\"$VAR0$\" href=\"$VAR1$\" alt=\"$VAR2$\">","description":"<area shape=\"poly\" coords=\"...\" href=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"form","text":"<form action=\"$VAR0$\">$END$</form>","description":"<form action=\"...\">...</form>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"form:get","text":"<form action=\"$VAR0$\" method=\"get\">$END$</form>","description":"<form action=\"...\" method=\"get\">...</form>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"form:post","text":"<form action=\"$VAR0$\" method=\"post\">$END$</form>","description":"<form action=\"...\" method=\"post\">...</form>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"label","text":"<label for=\"$VAR0$\">$END$</label>","description":"<label for=\"...\">...</label>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input","text":"<input type=\"$VAR0$\">","description":"<input type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"text\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"inp","text":"<input type=\"$VAR0$\" name=\"$NAME$\" id=\"$ID$\">","description":"<input type=\"...\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"text\"","always_stop_at":true},{"name":"NAME","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"ID","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:hidden","text":"<input type=\"hidden\" name=\"$VAR0$\" >","description":"<input type=\"hidden\" name=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:h","text":"<input type=\"hidden\" name=\"$VAR0$\">","description":"<input type=\"hidden\" name=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:text","text":"<input type=\"text\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"text\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:t","text":"<input type=\"text\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"text\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:search","text":"<input type=\"search\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"search\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:email","text":"<input type=\"email\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"email\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:url","text":"<input type=\"url\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"url\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:password","text":"<input type=\"password\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"password\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:p","text":"<input type=\"password\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"password\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:datetime","text":"<input type=\"datetime\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"datetime\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:date","text":"<input type=\"date\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"date\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:datetime-local","text":"<input type=\"datetime-local\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"datetime-local\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:month","text":"<input type=\"month\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"month\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:week","text":"<input type=\"week\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"week\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:time","text":"<input type=\"time\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"time\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:tel","text":"<input type=\"tel\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"tel\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:number","text":"<input type=\"number\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"number\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:color","text":"<input type=\"color\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"color\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:checkbox","text":"<input type=\"checkbox\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"checkbox\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:c","text":"<input type=\"checkbox\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"checkbox\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:radio","text":"<input type=\"radio\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"radio\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:r","text":"<input type=\"radio\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"radio\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:range","text":"<input type=\"range\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"range\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:file","text":"<input type=\"file\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"file\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:f","text":"<input type=\"file\" name=\"$VAR0$\" id=\"$VAR1$\">","description":"<input type=\"file\" name=\"...\" id=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:submit","text":"<input type=\"submit\" value=\"$VAR0$\">","description":"<input type=\"submit\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:s","text":"<input type=\"submit\" value=\"$VAR0$\">","description":"<input type=\"submit\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:image","text":"<input type=\"image\" src=\"$VAR0$\" alt=\"$VAR1$\">","description":"<input type=\"image\" src=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:i","text":"<input type=\"image\" src=\"$VAR0$\" alt=\"$VAR1$\">","description":"<input type=\"image\" src=\"...\" alt=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:button","text":"<input type=\"button\" value=\"$VAR0$\">","description":"<input type=\"button\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:b","text":"<input type=\"button\" value=\"$VAR0$\">","description":"<input type=\"button\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"isindex","text":"<isindex>","description":"<isindex>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"input:reset","text":"<input type=\"reset\" value=\"$VAR0$\">","description":"<input type=\"reset\" value=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"select","text":"<select name=\"$VAR0$\" id=\"$VAR1$\">$END$</select>","description":"<select name=\"...\" id=\"...\">...</select>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"select:disabled","text":"<select name=\"$VAR0$\" id=\"$VAR1$\" disabled>$END$</select>","description":"<select name=\"...\" id=\"...\" disabled>...</select>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"select:d","text":"<select name=\"$VAR0$\" id=\"$VAR1$\" disabled>$END$</select>","description":"<select name=\"...\" id=\"...\" disabled>...</select>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"option","text":"<option value=\"$VAR0$\">$END$</option>","description":"<option value=\"...\">...</option>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"textarea","text":"<textarea name=\"$VAR0$\" id=\"$VAR1$\" cols=\"$COL$\" rows=\"$ROWS$\">$END$</textarea>","description":"<textarea name=\"...\" id=\"...\" cols=\"30\" rows=\"10\">...</textarea>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"COL","expression":"","default_value":"\"30\"","always_stop_at":true},{"name":"ROWS","expression":"","default_value":"\"10\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"marquee","text":"<marquee behavior=\"$BEHAVIOR$\" direction=\"$DIRECTION$\">$END$</marquee>","description":"<marquee behavior=\"...\" direction=\"...\">...</marquee>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"BEHAVIOR","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"DIRECTION","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"menu:context","text":"<menu type=\"context\">$END$</menu>","description":"<menu type=\"context\">...</menu>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"menu:c","text":"<menu type=\"context\">$END$</menu>","description":"<menu type=\"context\">...</menu>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"menu:toolbar","text":"<menu type=\"toolbar\">$END$</menu>","description":"<menu type=\"toolbar\">...</menu>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"menu:t","text":"<menu type=\"toolbar\">$END$</menu>","description":"<menu type=\"toolbar\">...</menu>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"video","text":"<video src=\"$VAR0$\">$END$</video>","description":"<video src=\"...\">...</video>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"audio","text":"<audio src=\"$VAR0$\">$END$</audio>","description":"<audio src=\"...\">...</audio>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"keygen","text":"<keygen>","description":"<keygen>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"command","text":"<command>","description":"<command>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:submit","text":"<button type=\"submit\">$END$</button>","description":"<button type=\"submit\"></button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:s","text":"<button type=\"submit\">$END$</button>","description":"<button type=\"submit\"></button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:reset","text":"<button type=\"reset\">$END$</button>","description":"<button type=\"reset\"></button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:r","text":"<button type=\"reset\">$END$</button>","description":"<button type=\"reset\"></button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:disabled","text":"<button disabled>$END$</button>","description":"<button disabled>...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"button:d","text":"<button disabled>$END$</button>","description":"<button disabled>...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fieldset:disabled","text":"<fieldset disabled>$END$</fieldset>","description":"<fieldset disabled>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fieldset:d","text":"<fieldset disabled>$END$</fieldset>","description":"<fieldset disabled>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"bq","text":"<blockquote>$END$</blockquote>","description":"<blockquote>...</blockquote>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"acr","text":"<acronym title=\"$VAR0$\">$END$</acronym>","description":"<acronym title=\"...\">...</acronym>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fig","text":"<figure>$END$</figure>","description":"<figure>...</figure>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"figc","text":"<figcaption>$END$</figcaption>","description":"<figcaption>...</figcaption>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"pic","text":"<picture></picture>","description":"<picture></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ifr","text":"<iframe src=\"$VAR0$\" frameborder=\"0\">$END$</iframe>","description":"<iframe src=\"...\" frameborder=\"0\">...</iframe>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"emb","text":"<embed src=\"$VAR0$\" type=\"$VAR1$\">","description":"<embed src=\"...\" type=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"obj","text":"<object data=\"$VAR0$\" type=\"$VAR1$\">$END$</object>","description":"<object data=\"...\" type=\"...\">...</object>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"cap","text":"<caption>$END$</caption>","description":"<caption>...</caption>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"colg","text":"<colgroup>$END$</colgroup>","description":"<colgroup>...</colgroup>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fst","text":"<fieldset>$END$</fieldset>","description":"<fieldset>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fst:d","text":"<fieldset disabled>$END$</fieldset>","description":"<fieldset disabled>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"btn","text":"<button>$END$</button>","description":"<button>...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"btn:b","text":"<button type=\"button\">$END$</button>","description":"<button type=\"button\">...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"btn:r","text":"<button type=\"reset\">$END$</button>","description":"<button type=\"reset\">...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"btn:s","text":"<button type=\"submit\">$END$</button>","description":"<button type=\"submit\">...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"btn:d","text":"<button disabled>$END$</button>","description":"<button disabled>...</button>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"optg","text":"<optgroup>$END$</optgroup>","description":"<optgroup>...</optgroup>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"opt","text":"<option value=\"$VAR0$\">$END$</option>","description":"<option value=\"...\">...</option>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"tarea","text":"<textarea name=\"$VAR0$\" id=\"$VAR1$\" cols=\"$COL$\" rows=\"$ROWS$\">$END$</textarea>","description":"<textarea name=\"...\" id=\"...\" cols=\"30\" rows=\"10\">...</textarea>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"COL","expression":"","default_value":"\"30\"","always_stop_at":true},{"name":"ROWS","expression":"","default_value":"\"10\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"leg","text":"<legend>$END$</legend>","description":"<legend>...</legend>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"sect","text":"<section>$END$</section>","description":"<section>...</section>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"art","text":"<article>$END$</article>","description":"<article>...</article>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"hdr","text":"<header>$END$</header>","description":"<header>...</header>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ftr","text":"<footer>$END$</footer>","description":"<footer>...</footer>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"adr","text":"<address>$END$</address>","description":"<address>...</address>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"dlg","text":"<dialog>$END$</dialog>","description":"<dialog>...</dialog>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"str","text":"<strong>$END$</strong>","description":"<strong>...</strong>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"prog","text":"<progress>$END$</progress>","description":"<progress>...</progress>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"mn","text":"<main>$END$</main>","description":"<main>...</main>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"tem","text":"<template>$END$</template>","description":"<template>...</template>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fset","text":"<fieldset>$END$</fieldset>","description":"<fieldset>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"fset:d","text":"<fieldset disabled>$END$</fieldset>","description":"<fieldset disabled>...</fieldset>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"datag","text":"<datagrid>$END$</datagrid>","description":"<datagrid>...</datagrid>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"datal","text":"<datalist>$END$</datalist>","description":"<datalist>...</datalist>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"kg","text":"<keygen>","description":"<keygen>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"out","text":"<output>$END$</output>","description":"<output>...</output>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"det","text":"<details>$END$</details>","description":"<details>...</details>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"cmd","text":"<command>","description":"<command>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"doc","text":"<html lang=\"en\">\n<head>\n<meta charset=\"$CHARSET$\">\n             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n             <title>$TITLE$</title>\n</head>\n<body>\n  $END$\n</body>\n</html>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"CHARSET","expression":"","default_value":"\"UTF-8\"","always_stop_at":true},{"name":"TITLE","expression":"","default_value":"\"Document\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"doc4","text":"<html>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html;charset=UTF-8\">\n<title>$TITLE$</title>\n</head>\n<body>\n  $END$\n</body>\n</html>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"TITLE","expression":"","default_value":"\"Document\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:d","text":"<img src=\"$VAR1$\" alt=\"$VAR2$\" srcset=\"$VAR0$\">","description":"<img src=\"...\" alt=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:dpr","text":"<img src=\"$VAR1$\" alt=\"$VAR2$\" srcset=\"$VAR0$\">","description":"<img src=\"...\" alt=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:v","text":"<img src=\"$VAR2$\" alt=\"$VAR3$\" sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<img src=\"...\" alt=\"...\" sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:viewport","text":"<img src=\"$VAR2$\" alt=\"$VAR3$\" sizes=\"$VAR0$\" srcset=\"$VAR1$\">","description":"<img src=\"...\" alt=\"...\" sizes=\"...\" srcset=\"...\">","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:a","text":"<picture>\n<source media=\"($VAR0$)\" srcset=\"$VAR1$\">\n<img src=\"$VAR2$\" alt=\"$VAR3$\"></picture>","description":"<picture><source media=\"(...)\" srcset=\"...\"><img src=\"...\" alt=\"...\"></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:art","text":"<picture>\n<source media=\"($VAR0$)\" srcset=\"$VAR1$\">\n<img src=\"$VAR2$\" alt=\"$VAR3$\"></picture>","description":"<picture><source media=\"(...)\" srcset=\"...\"><img src=\"...\" alt=\"...\"></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"min-width: \"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:t","text":"<picture>\n<source srcset=\"$VAR0$\" type=\"$VAR1$\">\n<img src=\"$VAR2$\" alt=\"$VAR3$\"></picture>","description":"<picture><source srcset=\"...\" type=\"...\"><img src=\"...\" alt=\"...\"></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"image/\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ri:type","text":"<picture>\n<source srcset=\"$VAR0$\" type=\"$VAR1$\">\n<img src=\"$VAR2$\" alt=\"$VAR3$\"></picture>","description":"<picture><source srcset=\"...\" type=\"...\"><img src=\"...\" alt=\"...\"></picture>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"image/\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"html:5","text":"<!doctype html>\n<html lang=\"$ENV_LOCALE$\">\n<head>\n<meta charset=\"$CHARSET$\">\n             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n             <title>$TITLE$</title>\n</head>\n<body>\n  $END$\n</body>\n</html>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"ENV_LOCALE","expression":"","default_value":"\"en\"","always_stop_at":true},{"name":"CHARSET","expression":"","default_value":"\"UTF-8\"","always_stop_at":true},{"name":"TITLE","expression":"","default_value":"\"Document\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ol+","text":"<ol>\n<li>$END$</li>\n</ol>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"ul+","text":"<ul>\n<li>$END$</li>\n</ul>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"dl+","text":"<dl>\n<dt>$VAR0$</dt>\n<dd>$END$</dd>\n</dl>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"map+","text":"<map name=\"$VAR0$\">\n<area shape=\"$VAR1$\" coords=\"$VAR2$\" href=\"$VAR3$\" alt=\"$VAR4$\">$END$\n</map>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR3","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR4","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"table+","text":"<table>\n<tr>\n<td>$END$</td>\n</tr>\n</table>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"colgroup+","text":"<colgroup>\n<col>\n</colgroup>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"colg+","text":"<colgroup>\n<col>\n</colgroup>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"tr+","text":"<tr>\n<td>$END$</td>\n</tr>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"select+","text":"<select name=\"$VAR0$\" id=\"$VAR1$\">\n<option value=\"$VAR2$\">$END$</option>\n</select>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"optgroup+","text":"<optgroup>\n<option value=\"$VAR0$\">$END$</option>\n</optgroup>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"optg+","text":"<optgroup>\n<option value=\"$VAR0$\">$END$</option>\n</optgroup>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"pic+","text":"<picture>\n<source srcset=\"$VAR0$\">\n<img src=\"$VAR1$\" alt=\"$VAR2$\"></picture>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"HTML_TEXT":true,"JSX_HTML":true,"TSX_HTML":true}},{"key":"div","text":"<div>$END$</div>","description":"<div>...</div>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"span","text":"<span>$END$</span>","description":"<span>...</span>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h1","text":"<h1>$END$</h1>","description":"<h1>...</h1>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h2","text":"<h2>$END$</h2>","description":"<h2>...</h2>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h3","text":"<h3>$END$</h3>","description":"<h3>...</h3>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h4","text":"<h4>$END$</h4>","description":"<h4>...</h4>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h5","text":"<h5>$END$</h5>","description":"<h5>...</h5>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"h6","text":"<h6>$END$</h6>","description":"<h6>...</h6>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"ol","text":"<ol>$END$</ol>","description":"<ol>...</ol>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"ul","text":"<ul>$END$</ul>","description":"<ul>...</ul>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"title","text":"<title>$END$</title>","description":"<title>...</title>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"p","text":"<p>$END$</p>","description":"<p>...</p>","shortcut":"NONE","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"head","text":"<head>$END$</head>","description":"<head>...</head>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"header","text":"<header>$END$</header>","description":"<header>...</header>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"b","text":"<b>$END$</b>","description":"<b>...</b>","shortcut":"NONE","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"i","text":"<i>$END$</i>","description":"<i>...</i>","shortcut":"NONE","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"table","text":"<table>$END$</table>","description":"<table>...</table>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"td","text":"<td>$END$</td>","description":"<td>...</td>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}},{"key":"li","text":"<li>$END$</li>","description":"<li>...</li>","shortcut":"DEFAULT","to_reformat":false,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"JSX_HTML":true,"TSX_HTML":true}}]},{"group":"Zen XSL","templates":[{"key":"tmatch","text":"<xsl:template match=\"$VAR0$\" mode=\"$VAR1$\">$END$</xsl:template>","description":"<xsl:template match=\"...\" mode=\"...\">...</xsl:template>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"tm","text":"<xsl:template match=\"$VAR0$\" mode=\"$VAR1$\">$END$</xsl:template>","description":"<xsl:template match=\"...\" mode=\"...\">...</xsl:template>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"par","text":"<xsl:param name=\"$VAR0$\" >$END$</xsl:param>","description":"<xsl:param name=\"...\">...</xsl:param>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"pare","text":"<xsl:param name=\"$VAR0$\" select=\"$VAR1$\" />","description":"<xsl:param name=\"...\" select=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"co","text":"<xsl:copy-of select=\"$VAR0$\" />","description":"<xsl:copy-of select=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"attr","text":"<xsl:attribute name=\"$VAR0$\">$END$</xsl:attribute>","description":"<xsl:attribute name=\"...\">...</xsl:attribute>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"val","text":"<xsl:value-of select=\"$VAR0$\" />","description":"<xsl:value-of select=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"xsl:when","text":"<xsl:when test=\"$VAR0$\">$END$</xsl:when>","description":"<xsl:when test=\"...\">...</xsl:when>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"each","text":"<xsl:for-each select=\"$VAR0$\">$END$</xsl:for-each>","description":"<xsl:for-each select=\"...\">...</xsl:for-each>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"var","text":"<xsl:variable name=\"$VAR0$\">$END$</xsl:variable>","description":"<xsl:variable name=\"...\">...</xsl:variable>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"wh","text":"<xsl:when test=\"$VAR0$\">$END$</xsl:when>","description":"<xsl:when test=\"...\">...</xsl:when>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"ap","text":"<xsl:apply-templates select=\"$VAR0$\" mode=\"$VAR1$\" />","description":"<xsl:apply-templates select=\"...\" mode=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"call","text":"<xsl:call-template name=\"$VAR0$\" />","description":"<xsl:call-template name=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"ch","text":"<xsl:choose>$END$</xsl:choose>","description":"<xsl:choose>...</xsl:choose>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"choose","text":"<xsl:choose>\n  <xsl:when test=\"$VAR0$\">$VAR1$</xsl:when>\n  <xsl:otherwise>$END$</xsl:otherwise>\n</xsl:choose>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"vare","text":"<xsl:variable name=\"$VAR0$\" select=\"$VAR1$\" />","description":"<xsl:variable name=\"...\" select=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"tname","text":"<xsl:template name=\"$VAR0$\">$END$</xsl:template>","description":"<xsl:template name=\"...\">...</xsl:template>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"tn","text":"<xsl:template name=\"$VAR0$\">$END$</xsl:template>","description":"<xsl:template name=\"...\">...</xsl:template>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"if","text":"<xsl:if test=\"$VAR0$\">$END$</xsl:if>","description":"<xsl:if test=\"...\">...</xsl:if>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"sort","text":"<xsl:sort select=\"$VAR0$\" order=\"$VAR1$\" />","description":"<xsl:sort select=\"...\" order=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"proc","text":"<xsl:processing-instruction name=\"$VAR0$\">$END$</xsl:processing-instruction>","description":"<xsl:processing-instruction name=\"...\">...</xsl:processing-instruction>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"for","text":"<xsl:for-each select=\"$VAR0$\">$END$</xsl:for-each>","description":"<xsl:for-each select=\"...\">...</xsl:for-each>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"strip","text":"<xsl:strip-space elements=\"$END$\" />","description":"<xsl:strip-space elements=\"...\" />>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"pres","text":"<xsl:preserve-space elements=\"$END$\" />","description":"<xsl:preserve-space elements=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"nam","text":"<namespace-alias stylesheet-prefix=\"$VAR0$\" result-prefix=\"$END$\" />","description":"<namespace-alias stylesheet-prefix=\"...\" result-prefix=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"num","text":"<xsl:number value=\"$END$\" />","description":"<xsl:number value=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"fall","text":"<xsl:fallback>$END$</xsl:fallback>","description":"<xsl:fallback>...</xsl:fallback>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"msg","text":"<xsl:message terminate=\"no\">$END$</xsl:message>","description":"<xsl:message terminate=\"no\">...</xsl:message>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"com","text":"<xsl:comment>$END$</xsl:comment>","description":"<xsl:comment>...</xsl:comment>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"ot","text":"<xsl:otherwise>$END$</xsl:otherwise>","description":"<xsl:otherwise></xsl:otherwise>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"tex","text":"<xsl:text>$END$</xsl:text>","description":"<xsl:text></xsl:text>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"api","text":"<xsl:apply-imports/>","description":"<xsl:apply-imports/>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}},{"key":"cp","text":"<xsl:copy select=\"$VAR0$\"/>","description":"<xsl:copy select=\"...\"/>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"attrs","text":"<xsl:attribute-set name=\"$VAR0$\">$END$</xsl:attribute-set>","description":"<xsl:attribute-set name=\"...\">...</xsl:attribute-set>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"elem","text":"<xsl:element name=\"$VAR0$\">$END$</xsl:element>","description":"<xsl:element name=\"...\">...</xsl:element>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"inc","text":"<xsl:include href=\"$VAR0$\"/>","description":"<xsl:include href=\"...\"/>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"imp","text":"<xsl:import href=\"$VAR0$\"/>","description":"<xsl:import href=\"...\"/>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"xsl","text":"<?xml version=\"1.0\" encoding=\"UTF-8\"?>   <xsl:stylesheet version=\"1.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">\n$VAR0$\n</xsl:stylesheet>","description":"","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"key","text":"<xsl:key name=\"$VAR0$\" match=\"$VAR1$\" use=\"$VAR2$\" />","description":"<xsl:key name=\"...\" match=\"...\" use=\"...\" />","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[{"name":"VAR0","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR1","expression":"","default_value":"\"\"","always_stop_at":true},{"name":"VAR2","expression":"","default_value":"\"\"","always_stop_at":true}],"context":{"XSL_TEXT":true}},{"key":"!!!","text":"<?xml version=\"1.0\" encoding=\"UTF-8\"?>","description":"<?xml version=\"1.0\" encoding=\"UTF-8\"?>","shortcut":"DEFAULT","to_reformat":true,"to_shorten_fq_names":true,"use_static_import":null,"deactivated":false,"variables":[],"context":{"XSL_TEXT":true}}]}]"#;
