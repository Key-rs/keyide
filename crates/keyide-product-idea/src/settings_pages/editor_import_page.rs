//! 设置窗口「自动导入」页（`editor.general.import`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格依据（只读参考 `_ref/intellij-community` 与本机 IDEA OSS jar 反汇编，详见
//! `.scratch/specs/editor-general-import.md`）：
//! - `AutoImportOptionsConfigurable.kt`：页面是 `BoundCompositeConfigurable<AutoImportOptionsProvider>`，
//!   实现 `Configurable.VariableProjectAppLevel` 且 `isProjectLevel() == false`，所以页头与侧栏
//!   **没有**工程作用域图标；`editor.preferences.import` 仍是 `projectConfigurable`（`parentId=preferences.editor`、
//!   `groupWeight=1`）。参考配置禁用了 Kotlin 插件，本页只实现 XML 与 Java 两段，不伪造 Kotlin 段。
//! - XML 段（`XmlAutoImportOptionsProvider.kt` + `XmlSettings.java`）：唯一复选框
//!   `SHOW_XML_ADD_IMPORT_HINTS`，默认 `true`。
//! - Java 段（`JavaAutoImportOptions.kt` + `ImportTable.java` + `ListTableWithButtons.java`）：
//!   「Show auto-import tooltip for: Classes / Static methods and fields」、「Insert imports on paste:
//!   Always / Never / Ask」、`Add unambiguous imports on the fly`、`Optimize imports on the fly`
//!   （工程级，行右侧工程图标）、两张 `ImportTable`（`Include auto-import of static members in
//!   completion:` 与 `Exclude from auto-import and completion:`）。
//! - 布局对照 `.scratch/idea-ref/settings/editor.general.import.png`（884×692，Islands Dark，页面原点
//!   (272,85)）：内容列宽 **582**（右侧 14px 留给竖向滚动条）、内容高 **590**（由滚动条 thumb 比例与
//!   注释块位置反推）。页面内全部控件按参考实测 rel 坐标绝对定位；框/工具栏/表体/空态/注释坐标见
//!   §4.2/§5.3。`page_content_width("editor.general.import") == Some(582.)` 由组合根控制器提供。
//!
//! 持久化（raw key，owner = `generic::STORAGE_PREFIX`，键前缀 `idea.settings.editor.general.import`，
//! 严格按规格映射真实 IDEA 字段与作用域，全部经 `SettingsService` schema 校验）：
//! - Application：`show_xml_auto_import_tooltip`（bool，默认 true）、
//!   `show_java_auto_import_tooltip_for_classes`（bool，默认 true）、
//!   `show_java_auto_import_tooltip_for_static_members`（bool，默认 true）、
//!   `insert_imports_on_paste`（`always|never|ask`，默认 `always`；非法值读回回退 `always`）、
//!   `add_unambiguous_imports_on_the_fly`（bool，默认 false）、
//!   `included_auto_static_names_ide` / `excluded_packages_ide`（JSON 字符串数组，默认空）。
//! - Project：`optimize_imports_on_the_fly`（bool，默认 false）、
//!   `included_auto_static_names_project` / `excluded_names_project`（JSON 字符串数组，默认空）。
//! - 两张表每行带 `IDE`/`Project` scope；Apply 按 scope 收集当前行、排序后分别写对应键（不 trim、
//!   不过滤空行，源码 `ImportTable.apply()` 语义）；等值不写。脏态按源码 `ImportTable.isModified()`：
//!   按 scope 分组排序后的当前行与各 scope **原始** baseline 数组逐元素比较。Apply 成功后只更新
//!   baseline 并保留当前行/选择（不重建表模型）；Reload/放弃重新读盘、按 Reset 语义合并排序
//!   （IDE 行在前、Project 行在后，稳定按 row 自然序排序）并清空选择与菜单。
//!
//! 行为口径与未接线边界（登记而非占位）：
//! - **单元格校验非阻断**：源码 `ImportTable.validate` 只驱动单元格错误提示，`apply()` 不重跑校验、
//!   不阻断写入；本页行内显示错误标记并暴露 `非法名称: {text}`，页面级 `validate` 恒 `Ok(())`，
//!   Apply 仍写原样字符串（含空串与非法名）。校验正则 `^([\w*]+\.)*[\w*]+$`；static 表先剥掉一个
//!   前导 `-`（单独的 `-` 剥后为空串，按源码视为合法）。
//! - **空行**：`+` 仅当表为空或最后一行非空时追加空行并聚焦新输入框；空行 Apply 原样写入空串。
//!   `−` 仅在选中时可用，删除后优先选中同下标，否则末行，否则无。
//! - **Scope 切换**：参考图两表均为空态、无有行视觉参考；按任务口径点击 Scope 单元格在 `IDE` 与
//!   `Project` 间切换（新行默认 `IDE`），点击顺序不改变存储分层语义。删除按单行选择简化（源码
//!   `ListTableWithButtons` 支持多选删除，此处登记「多选删除未实现」）。
//! - **不接 Daemon 运行时**：源码 `panel.onApply` 会遍历打开工程重启 `DaemonCodeAnalyzer`，keyide
//!   没有 daemon，本页只持久化设置，不做重启/进度/提示。
//! - **帮助「配置」链接**：源码点击跳 `preferences.sourceCode.JAVA` 的 Imports 标签页（keyide 无
//!   该页面路由），保留 `?` 图标与 help 文案（aria/tooltip），不伪造跳转；行 4 工程图标复用
//!   `controls::scope_icon`（9×9），tooltip 文案来自 `ProjectConceptBundle`。
//! - 页内文本取自本机中文语言包（`XmlBundle` / `JavaBundle` / `ApplicationBundle` /
//!   `ProjectConceptBundle`）；但布局/文案以中文渲染为准，坐标仍按参考图绝对几何定位。

use std::cell::RefCell;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.editor.general.import";

const KEY_SHOW_XML_TOOLTIP: &str = "show_xml_auto_import_tooltip";
const KEY_SHOW_JAVA_CLASSES: &str = "show_java_auto_import_tooltip_for_classes";
const KEY_SHOW_JAVA_STATIC: &str = "show_java_auto_import_tooltip_for_static_members";
const KEY_INSERT_ON_PASTE: &str = "insert_imports_on_paste";
const KEY_ADD_UNAMBIGUOUS: &str = "add_unambiguous_imports_on_the_fly";
const KEY_OPTIMIZE: &str = "optimize_imports_on_the_fly";
const KEY_INCLUDED_STATIC_IDE: &str = "included_auto_static_names_ide";
const KEY_INCLUDED_STATIC_PROJECT: &str = "included_auto_static_names_project";
const KEY_EXCLUDED_IDE: &str = "excluded_packages_ide";
const KEY_EXCLUDED_PROJECT: &str = "excluded_names_project";

const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT: f32 = 590.;
const TABLE_BOX_WIDTH: f32 = 558.;
const TABLE_BOX_HEIGHT: f32 = 117.;
const TOOLBAR_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 24.;
/// 表体高 90 的 StatusText 上 1/3 槽：(90 - 16) / 3 ≈ 24.67，取整 25。
const EMPTY_TEXT_TOP: f32 = 25.;
const NAME_COLUMN_WIDTH: f32 = 460.;
const SCOPE_COLUMN_WIDTH: f32 = 96.;
const STATIC_TABLE_TOP: f32 = 257.;
const EXCLUDE_TABLE_TOP: f32 = 447.;

const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;
const ARROW_ENABLED: u32 = 0x9F_A3_AA;

const MENU_INSERT_ON_PASTE: &str = "insert_on_paste";

const XML_GROUP_TITLE: &str = "XML";
const XML_CHECKBOX_LABEL: &str = "显示自动导入工具提示";
const JAVA_GROUP_TITLE: &str = "Java";
const TOOLTIP_FOR_LABEL: &str = "显示自动导入工具提示:";
const CLASSES_LABEL: &str = "类(C)";
const STATIC_METHODS_LABEL: &str = "Static 方法和字段(S)";
const INSERT_ON_PASTE_LABEL: &str = "粘贴时插入 import(I):";
const ADD_UNAMBIGUOUS_LABEL: &str = "动态添加明确的 import";
const OPTIMIZE_LABEL: &str = "动态优化 import";
const STATIC_TABLE_LABEL: &str = "在自动导入补全中包含 static 成员:";
const STATIC_EMPTY_TEXT: &str = "添加一个类或类成员以包含在自动导入和补全中";
const STATIC_COMMENT: &str = "示例: 'java.util.Objects' 或 'java.util.Objects.requireNonNull'。使用 '-' 排除，例如: '-java.util.Objects.requireNonNull'";
const EXCLUDE_TABLE_LABEL: &str = "从自动导入和补全中排除:";
const EXCLUDE_EMPTY_TEXT: &str = "添加要从自动导入和补全中排除的类、软件包或成员";
const EXCLUDE_COMMENT: &str = "使用 * 通配符排除指定类或软件包的所有成员";
const HELP_ADD_UNAMBIGUOUS: &str =
    "在编辑代码时，当只有一个名称相匹配的可导入声明时，自动添加 import";
const HELP_OPTIMIZE: &str = "移除未使用的 import 并根据代码样式设置对导入进行重新排序";
const PROJECT_TOOLTIP: &str = "标有此图标的设置仅应用于当前\n项目。未标记的设置将应用于所有项目。";

const PASTE_OPTIONS: [(&str, &str, &str); 3] = [
    ("always", "始终", "all"),
    ("never", "从不", "none"),
    ("ask", "询问", "ask"),
];

const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0.75 1.25L4 4.5L7.25 1.25" stroke="#000000" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const HELP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="6.25" stroke="#000000" stroke-width="1"/><path d="M5.25 5.3C5.25 4.25 6 3.55 7 3.55C8 3.55 8.75 4.25 8.75 5.2C8.75 6.55 7 6.5 7 7.9" stroke="#000000" stroke-width="1" stroke-linecap="round"/><circle cx="7" cy="10.15" r="0.65" fill="#000000"/></svg>"##;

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
enum TableKind {
    Static,
    Exclude,
}

impl TableKind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Exclude => "exclude",
        }
    }

    fn box_top(self) -> f32 {
        match self {
            Self::Static => STATIC_TABLE_TOP,
            Self::Exclude => EXCLUDE_TABLE_TOP,
        }
    }

    fn empty_text(self) -> &'static str {
        match self {
            Self::Static => STATIC_EMPTY_TEXT,
            Self::Exclude => EXCLUDE_EMPTY_TEXT,
        }
    }

    fn name_column(self) -> &'static str {
        match self {
            Self::Static => "类或 static 成员",
            Self::Exclude => "类、软件包或成员",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowScope {
    Ide,
    Project,
}

impl RowScope {
    fn label(self) -> &'static str {
        match self {
            Self::Ide => "IDE",
            Self::Project => "Project",
        }
    }

    fn toggled(self) -> Self {
        match self {
            Self::Ide => Self::Project,
            Self::Project => Self::Ide,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoolField {
    ShowXml,
    Classes,
    StaticMembers,
    AddUnambiguous,
    Optimize,
}

struct ImportRow {
    input: Entity<InputState>,
    scope: RowScope,
    /// 渲染/观察用文本镜像：`InputState::set_value` 不触发 `InputEvent::Change`，故在
    /// `sync_texts`/订阅/加载时同步；脏态与更新直接读取 InputState 实体（`cx` 可用时），
    /// 无 `cx` 的测试观察 `editor_import_rows` 读取此镜像（先经一次渲染即可同步）。
    text: RefCell<String>,
}

fn scope_setting_key(table: TableKind, scope: RowScope) -> (&'static str, SettingScope) {
    match (table, scope) {
        (TableKind::Static, RowScope::Ide) => (KEY_INCLUDED_STATIC_IDE, SettingScope::Application),
        (TableKind::Static, RowScope::Project) => {
            (KEY_INCLUDED_STATIC_PROJECT, SettingScope::Project)
        }
        (TableKind::Exclude, RowScope::Ide) => (KEY_EXCLUDED_IDE, SettingScope::Application),
        (TableKind::Exclude, RowScope::Project) => (KEY_EXCLUDED_PROJECT, SettingScope::Project),
    }
}

fn table_from_name(name: &str) -> Option<TableKind> {
    match name {
        "static" | "included" | "static_members" | "included_auto_static_names" => {
            Some(TableKind::Static)
        }
        "exclude" | "excluded" | "excluded_packages" | "excluded_names" => Some(TableKind::Exclude),
        _ => None,
    }
}

fn parse_row_field(field: &str) -> Option<(TableKind, usize)> {
    let (base, index) = field.split_once(':').or_else(|| field.rsplit_once('_'))?;
    let table = match base {
        "static" | "static_row" | "included" | "static_members" => TableKind::Static,
        "exclude" | "exclude_row" | "excluded" => TableKind::Exclude,
        _ => return None,
    };
    let index = index.parse::<usize>().ok()?;
    Some((table, index))
}

/// 源码 `ImportTable.validate` 正则 `^([\w*]+\.)*[\w*]+$`（Java `\w` = `[A-Za-z0-9_]`）；
/// static 表先去掉一个前导 `-`。空串/null 按源码返回合法（`super.validate` 首行空检查）。
fn validate_import_name(text: &str, allow_leading_minus: bool) -> Result<(), String> {
    let candidate = if allow_leading_minus {
        text.strip_prefix('-').unwrap_or(text)
    } else {
        text
    };
    if candidate.is_empty() {
        return Ok(());
    }
    let valid = candidate.split('.').all(|segment| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '*'))
    });
    if valid {
        Ok(())
    } else {
        Err(format!("非法名称: {text}"))
    }
}

fn validate_bool(value: &Value) -> Result<(), String> {
    if value.is_boolean() {
        Ok(())
    } else {
        Err("需要布尔值".to_string())
    }
}

fn validate_paste(value: &Value) -> Result<(), String> {
    match value.as_str() {
        Some("always" | "never" | "ask") => Ok(()),
        Some(other) => Err(format!("无效的粘贴时导入选项: {other}")),
        None => Err("粘贴时的导入选项需要字符串".to_string()),
    }
}

fn validate_string_array(value: &Value) -> Result<(), String> {
    let Some(entries) = value.as_array() else {
        return Err("需要字符串数组".to_string());
    };
    if entries.iter().any(|entry| !entry.is_string()) {
        return Err("数组条目必须为字符串".to_string());
    }
    Ok(())
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for (key, default, scope) in [
        (KEY_SHOW_XML_TOOLTIP, true, SettingScope::Application),
        (KEY_SHOW_JAVA_CLASSES, true, SettingScope::Application),
        (KEY_SHOW_JAVA_STATIC, true, SettingScope::Application),
        (KEY_ADD_UNAMBIGUOUS, false, SettingScope::Application),
        (KEY_OPTIMIZE, false, SettingScope::Project),
    ] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            scope,
            Value::Bool(default),
            validate_bool,
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_INSERT_ON_PASTE),
        owner,
        SettingScope::Application,
        Value::String("always".to_string()),
        validate_paste,
    );
    for (key, scope) in [
        (KEY_INCLUDED_STATIC_IDE, SettingScope::Application),
        (KEY_INCLUDED_STATIC_PROJECT, SettingScope::Project),
        (KEY_EXCLUDED_IDE, SettingScope::Application),
        (KEY_EXCLUDED_PROJECT, SettingScope::Project),
    ] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            scope,
            Value::Array(Vec::new()),
            validate_string_array,
        );
    }
}

fn load_bool(
    settings: Option<&SettingsService>,
    key: &str,
    scope: SettingScope,
    default: bool,
) -> bool {
    settings
        .and_then(|service| service.get_raw_in(&storage_key(key), scope).ok().flatten())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_paste(settings: Option<&SettingsService>) -> &'static str {
    let stored = settings
        .and_then(|service| {
            service
                .get_raw_in(&storage_key(KEY_INSERT_ON_PASTE), SettingScope::Application)
                .ok()
                .flatten()
        })
        .and_then(|value| value.as_str().map(str::to_string));
    match stored.as_deref() {
        Some("never") => "never",
        Some("ask") => "ask",
        _ => "always",
    }
}

fn load_array(settings: Option<&SettingsService>, key: &str, scope: SettingScope) -> Vec<String> {
    settings
        .and_then(|service| service.get_raw_in(&storage_key(key), scope).ok().flatten())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn paste_label(value: &str) -> &'static str {
    match value {
        "never" => "从不",
        "ask" => "询问",
        _ => "始终",
    }
}

fn build_rows(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    ide_rows: &[String],
    project_rows: &[String],
) -> Vec<ImportRow> {
    // 源码 `ImportTable.reset`：先 IDE 后 Project，再按 row 自然序稳定排序（相同 row 时 IDE 在前）。
    let mut entries: Vec<(String, RowScope)> = ide_rows
        .iter()
        .cloned()
        .map(|text| (text, RowScope::Ide))
        .chain(
            project_rows
                .iter()
                .cloned()
                .map(|text| (text, RowScope::Project)),
        )
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
        .into_iter()
        .map(|(text, scope)| {
            let initial = text.clone();
            let input = cx.new(|cx| {
                InputState::new(window, cx).default_value(SharedString::from(initial.clone()))
            });
            ImportRow {
                input,
                scope,
                text: RefCell::new(text),
            }
        })
        .collect()
}

/// 自动导入页草稿状态（标量 + 两表行模型/各 scope baseline + 输入实体）。
pub(super) struct EditorImportUiState {
    show_xml_tooltip: bool,
    baseline_show_xml_tooltip: bool,
    show_java_classes: bool,
    baseline_show_java_classes: bool,
    show_java_static: bool,
    baseline_show_java_static: bool,
    insert_on_paste: &'static str,
    baseline_insert_on_paste: &'static str,
    add_unambiguous: bool,
    baseline_add_unambiguous: bool,
    optimize: bool,
    baseline_optimize: bool,
    static_rows: Vec<ImportRow>,
    exclude_rows: Vec<ImportRow>,
    static_selected: Option<usize>,
    exclude_selected: Option<usize>,
    baseline_static_ide: Vec<String>,
    baseline_static_project: Vec<String>,
    baseline_exclude_ide: Vec<String>,
    baseline_exclude_project: Vec<String>,
    open_menu: Option<&'static str>,
    dynamic_subscriptions: Vec<Subscription>,
}

impl EditorImportUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let show_xml_tooltip = load_bool(
            settings,
            KEY_SHOW_XML_TOOLTIP,
            SettingScope::Application,
            true,
        );
        let show_java_classes = load_bool(
            settings,
            KEY_SHOW_JAVA_CLASSES,
            SettingScope::Application,
            true,
        );
        let show_java_static = load_bool(
            settings,
            KEY_SHOW_JAVA_STATIC,
            SettingScope::Application,
            true,
        );
        let insert_on_paste = load_paste(settings);
        let add_unambiguous = load_bool(
            settings,
            KEY_ADD_UNAMBIGUOUS,
            SettingScope::Application,
            false,
        );
        let optimize = load_bool(settings, KEY_OPTIMIZE, SettingScope::Project, false);
        let baseline_static_ide =
            load_array(settings, KEY_INCLUDED_STATIC_IDE, SettingScope::Application);
        let baseline_static_project =
            load_array(settings, KEY_INCLUDED_STATIC_PROJECT, SettingScope::Project);
        let baseline_exclude_ide =
            load_array(settings, KEY_EXCLUDED_IDE, SettingScope::Application);
        let baseline_exclude_project =
            load_array(settings, KEY_EXCLUDED_PROJECT, SettingScope::Project);
        let static_rows = build_rows(window, cx, &baseline_static_ide, &baseline_static_project);
        let exclude_rows = build_rows(window, cx, &baseline_exclude_ide, &baseline_exclude_project);
        Self {
            show_xml_tooltip,
            baseline_show_xml_tooltip: show_xml_tooltip,
            show_java_classes,
            baseline_show_java_classes: show_java_classes,
            show_java_static,
            baseline_show_java_static: show_java_static,
            insert_on_paste,
            baseline_insert_on_paste: insert_on_paste,
            add_unambiguous,
            baseline_add_unambiguous: add_unambiguous,
            optimize,
            baseline_optimize: optimize,
            static_rows,
            exclude_rows,
            static_selected: None,
            exclude_selected: None,
            baseline_static_ide,
            baseline_static_project,
            baseline_exclude_ide,
            baseline_exclude_project,
            open_menu: None,
            dynamic_subscriptions: Vec::new(),
        }
    }

    fn rows(&self, table: TableKind) -> &[ImportRow] {
        match table {
            TableKind::Static => &self.static_rows,
            TableKind::Exclude => &self.exclude_rows,
        }
    }

    fn rows_mut(&mut self, table: TableKind) -> &mut Vec<ImportRow> {
        match table {
            TableKind::Static => &mut self.static_rows,
            TableKind::Exclude => &mut self.exclude_rows,
        }
    }

    fn selected(&self, table: TableKind) -> Option<usize> {
        match table {
            TableKind::Static => self.static_selected,
            TableKind::Exclude => self.exclude_selected,
        }
    }

    fn set_selected(&mut self, table: TableKind, selected: Option<usize>) {
        match table {
            TableKind::Static => self.static_selected = selected,
            TableKind::Exclude => self.exclude_selected = selected,
        }
    }

    fn baseline(&self, table: TableKind, scope: RowScope) -> &Vec<String> {
        match (table, scope) {
            (TableKind::Static, RowScope::Ide) => &self.baseline_static_ide,
            (TableKind::Static, RowScope::Project) => &self.baseline_static_project,
            (TableKind::Exclude, RowScope::Ide) => &self.baseline_exclude_ide,
            (TableKind::Exclude, RowScope::Project) => &self.baseline_exclude_project,
        }
    }

    fn baseline_mut(&mut self, table: TableKind, scope: RowScope) -> &mut Vec<String> {
        match (table, scope) {
            (TableKind::Static, RowScope::Ide) => &mut self.baseline_static_ide,
            (TableKind::Static, RowScope::Project) => &mut self.baseline_static_project,
            (TableKind::Exclude, RowScope::Ide) => &mut self.baseline_exclude_ide,
            (TableKind::Exclude, RowScope::Project) => &mut self.baseline_exclude_project,
        }
    }

    fn sync_texts(&self, cx: &App) {
        for table in [TableKind::Static, TableKind::Exclude] {
            for row in self.rows(table) {
                let live = row.input.read(cx).value().to_string();
                *row.text.borrow_mut() = live;
            }
        }
    }

    fn live_scope_rows(&self, table: TableKind, scope: RowScope) -> Vec<String> {
        let mut entries: Vec<String> = self
            .rows(table)
            .iter()
            .filter(|row| row.scope == scope)
            .map(|row| row.text.borrow().clone())
            .collect();
        entries.sort();
        entries
    }

    fn subscribe_rows(&mut self, cx: &mut Context<IdeaSettingsPages>) {
        self.dynamic_subscriptions.clear();
        let entries: Vec<(TableKind, Entity<InputState>)> = self
            .static_rows
            .iter()
            .map(|row| (TableKind::Static, row.input.clone()))
            .chain(
                self.exclude_rows
                    .iter()
                    .map(|row| (TableKind::Exclude, row.input.clone())),
            )
            .collect();
        for (table, input) in entries {
            let entity = input.clone();
            let subscription = cx.subscribe(
                &input,
                move |this: &mut IdeaSettingsPages, _, event: &InputEvent, cx| match event {
                    InputEvent::Change => {
                        this.editor_import_sync_input(table, &entity, cx);
                        cx.notify();
                    }
                    InputEvent::Focus => {
                        this.editor_import_focus_input(table, &entity, cx);
                    }
                    _ => {}
                },
            );
            self.dynamic_subscriptions.push(subscription);
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.static_rows
            .iter()
            .chain(self.exclude_rows.iter())
            .map(|row| row.input.clone())
            .collect()
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.sync_texts(cx);
        self.show_xml_tooltip != self.baseline_show_xml_tooltip
            || self.show_java_classes != self.baseline_show_java_classes
            || self.show_java_static != self.baseline_show_java_static
            || self.insert_on_paste != self.baseline_insert_on_paste
            || self.add_unambiguous != self.baseline_add_unambiguous
            || self.optimize != self.baseline_optimize
            || self
                .live_scope_rows(TableKind::Static, RowScope::Ide)
                .as_slice()
                != self.baseline(TableKind::Static, RowScope::Ide).as_slice()
            || self
                .live_scope_rows(TableKind::Static, RowScope::Project)
                .as_slice()
                != self
                    .baseline(TableKind::Static, RowScope::Project)
                    .as_slice()
            || self
                .live_scope_rows(TableKind::Exclude, RowScope::Ide)
                .as_slice()
                != self.baseline(TableKind::Exclude, RowScope::Ide).as_slice()
            || self
                .live_scope_rows(TableKind::Exclude, RowScope::Project)
                .as_slice()
                != self
                    .baseline(TableKind::Exclude, RowScope::Project)
                    .as_slice()
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        self.sync_texts(cx);
        // 源码 ImportTable.apply() 不重新校验、不因单元格错误阻断写入；错误仅由行内校验呈现。
        Ok(())
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.sync_texts(cx);
        let mut updates = Vec::new();
        if self.show_xml_tooltip != self.baseline_show_xml_tooltip {
            updates.push((
                storage_key(KEY_SHOW_XML_TOOLTIP),
                SettingScope::Application,
                Value::Bool(self.show_xml_tooltip),
            ));
        }
        if self.show_java_classes != self.baseline_show_java_classes {
            updates.push((
                storage_key(KEY_SHOW_JAVA_CLASSES),
                SettingScope::Application,
                Value::Bool(self.show_java_classes),
            ));
        }
        if self.show_java_static != self.baseline_show_java_static {
            updates.push((
                storage_key(KEY_SHOW_JAVA_STATIC),
                SettingScope::Application,
                Value::Bool(self.show_java_static),
            ));
        }
        if self.insert_on_paste != self.baseline_insert_on_paste {
            updates.push((
                storage_key(KEY_INSERT_ON_PASTE),
                SettingScope::Application,
                Value::String(self.insert_on_paste.to_string()),
            ));
        }
        if self.add_unambiguous != self.baseline_add_unambiguous {
            updates.push((
                storage_key(KEY_ADD_UNAMBIGUOUS),
                SettingScope::Application,
                Value::Bool(self.add_unambiguous),
            ));
        }
        if self.optimize != self.baseline_optimize {
            updates.push((
                storage_key(KEY_OPTIMIZE),
                SettingScope::Project,
                Value::Bool(self.optimize),
            ));
        }
        for (table, scope) in [
            (TableKind::Static, RowScope::Ide),
            (TableKind::Static, RowScope::Project),
            (TableKind::Exclude, RowScope::Ide),
            (TableKind::Exclude, RowScope::Project),
        ] {
            let live = self.live_scope_rows(table, scope);
            if live.as_slice() == self.baseline(table, scope).as_slice() {
                continue;
            }
            let (key, setting_scope) = scope_setting_key(table, scope);
            updates.push((
                storage_key(key),
                setting_scope,
                Value::Array(live.into_iter().map(Value::String).collect()),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.sync_texts(cx);
        self.baseline_show_xml_tooltip = self.show_xml_tooltip;
        self.baseline_show_java_classes = self.show_java_classes;
        self.baseline_show_java_static = self.show_java_static;
        self.baseline_insert_on_paste = self.insert_on_paste;
        self.baseline_add_unambiguous = self.add_unambiguous;
        self.baseline_optimize = self.optimize;
        for (table, scope) in [
            (TableKind::Static, RowScope::Ide),
            (TableKind::Static, RowScope::Project),
            (TableKind::Exclude, RowScope::Ide),
            (TableKind::Exclude, RowScope::Project),
        ] {
            let live = self.live_scope_rows(table, scope);
            *self.baseline_mut(table, scope) = live;
        }
        // 源码 Apply 不重建表模型：保留当前行顺序、选择与行内输入；仅关闭菜单。
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        register_schema(settings);
        self.show_xml_tooltip = load_bool(
            settings,
            KEY_SHOW_XML_TOOLTIP,
            SettingScope::Application,
            true,
        );
        self.baseline_show_xml_tooltip = self.show_xml_tooltip;
        self.show_java_classes = load_bool(
            settings,
            KEY_SHOW_JAVA_CLASSES,
            SettingScope::Application,
            true,
        );
        self.baseline_show_java_classes = self.show_java_classes;
        self.show_java_static = load_bool(
            settings,
            KEY_SHOW_JAVA_STATIC,
            SettingScope::Application,
            true,
        );
        self.baseline_show_java_static = self.show_java_static;
        self.insert_on_paste = load_paste(settings);
        self.baseline_insert_on_paste = self.insert_on_paste;
        self.add_unambiguous = load_bool(
            settings,
            KEY_ADD_UNAMBIGUOUS,
            SettingScope::Application,
            false,
        );
        self.baseline_add_unambiguous = self.add_unambiguous;
        self.optimize = load_bool(settings, KEY_OPTIMIZE, SettingScope::Project, false);
        self.baseline_optimize = self.optimize;
        self.baseline_static_ide =
            load_array(settings, KEY_INCLUDED_STATIC_IDE, SettingScope::Application);
        self.baseline_static_project =
            load_array(settings, KEY_INCLUDED_STATIC_PROJECT, SettingScope::Project);
        self.baseline_exclude_ide =
            load_array(settings, KEY_EXCLUDED_IDE, SettingScope::Application);
        self.baseline_exclude_project =
            load_array(settings, KEY_EXCLUDED_PROJECT, SettingScope::Project);
        let static_rows = build_rows(
            window,
            cx,
            &self.baseline_static_ide,
            &self.baseline_static_project,
        );
        let exclude_rows = build_rows(
            window,
            cx,
            &self.baseline_exclude_ide,
            &self.baseline_exclude_project,
        );
        self.static_rows = static_rows;
        self.exclude_rows = exclude_rows;
        self.static_selected = None;
        self.exclude_selected = None;
        self.open_menu = None;
        self.dynamic_subscriptions.clear();
        self.subscribe_rows(cx);
    }
}

pub(super) fn watch_inputs(
    state: &EditorImportUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let entries: Vec<(TableKind, Entity<InputState>)> = state
        .static_rows
        .iter()
        .map(|row| (TableKind::Static, row.input.clone()))
        .chain(
            state
                .exclude_rows
                .iter()
                .map(|row| (TableKind::Exclude, row.input.clone())),
        )
        .collect();
    entries
        .into_iter()
        .map(|(table, input)| {
            let entity = input.clone();
            cx.subscribe(
                &input,
                move |this: &mut IdeaSettingsPages, _, event: &InputEvent, cx| match event {
                    InputEvent::Change => {
                        this.editor_import_sync_input(table, &entity, cx);
                        cx.notify();
                    }
                    InputEvent::Focus => {
                        this.editor_import_focus_input(table, &entity, cx);
                    }
                    _ => {}
                },
            )
        })
        .collect()
}

fn label_box(
    id: &'static str,
    text: impl Into<SharedString>,
    left: f32,
    top: f32,
    height: f32,
    color: Hsla,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
        .into_any_element()
}

fn section_header(
    id: &'static str,
    title: &'static str,
    top: f32,
    rule_left: f32,
    rule_width: f32,
    s: &Settings,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(top))
        .w(px(PAGE_WIDTH))
        .h(px(16.))
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .h(px(16.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .whitespace_nowrap()
                .child(title),
        )
        .child(
            div()
                .absolute()
                .left(px(rule_left))
                .top(px(8.))
                .w(px(rule_width))
                .h(px(1.))
                .bg(s.menu_border),
        )
        .into_any_element()
}

fn help_icon(
    id: &'static str,
    help: &'static str,
    left: f32,
    top: f32,
    s: &Settings,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(help)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(14.))
        .child(
            keyide_ui::api::kit::component::Icon::default()
                .data(HELP_SVG)
                .size(px(14.))
                .text_color(s.text_secondary),
        )
        .into_any_element()
}

fn project_icon(left: f32, top: f32, s: &Settings) -> AnyElement {
    div()
        .id("settings-editor-general-import-project-icon")
        .aria_label(PROJECT_TOOLTIP)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(9.))
        .child(controls::scope_icon(s))
        .into_any_element()
}

fn import_combo_box(
    id: &'static str,
    text: impl Into<SharedString>,
    width: f32,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(s.input_border)
        .bg(s.menu_bg)
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .pl(px(9.))
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .child(text),
        )
        .child(div().flex_1())
        .child(
            div().pr(px(10.)).flex_none().child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(CHEVRON_DOWN_SVG)
                    .size(px(8.))
                    .text_color(hsla(ARROW_ENABLED)),
            ),
        )
        .into_any_element()
}

fn menu_item(
    id: String,
    label: &'static str,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .aria_label(label)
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

fn toolbar_icon_button(
    id: SharedString,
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

fn plus_icon(color: Hsla) -> AnyElement {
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

fn import_table(
    table: TableKind,
    rows: &[ImportRow],
    selected: Option<usize>,
    s: &Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let prefix = table.prefix();
    let has_selection = selected.is_some_and(|index| index < rows.len());

    let add_button = {
        let weak = cx.weak_entity();
        toolbar_icon_button(
            SharedString::from(format!("settings-editor-general-import-{prefix}-add")),
            "添加",
            1.,
            true,
            s,
            move |_: &ClickEvent, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.editor_import_add_row(table, window, cx);
                });
            },
            plus_icon(s.icon),
        )
    };
    let remove_button = {
        let weak = cx.weak_entity();
        toolbar_icon_button(
            SharedString::from(format!("settings-editor-general-import-{prefix}-remove")),
            "移除",
            27.,
            has_selection,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.editor_import_remove_selected(table, cx);
                });
            },
            minus_icon(if has_selection {
                s.icon
            } else {
                hsla(TOOLBAR_DISABLED)
            }),
        )
    };
    let toolbar = div()
        .id(SharedString::from(format!(
            "settings-editor-general-import-{prefix}-toolbar"
        )))
        .test_support()
        .relative()
        .w_full()
        .h(px(TOOLBAR_HEIGHT))
        .flex_none()
        .border_b_1()
        .border_color(s.border)
        .child(add_button)
        .child(remove_button);

    let body_children: AnyElement = if rows.is_empty() {
        div()
            .absolute()
            .left(px(0.))
            .right(px(0.))
            .top(px(EMPTY_TEXT_TOP))
            .flex()
            .justify_center()
            .child(
                div()
                    .id(SharedString::from(format!(
                        "settings-editor-general-import-{prefix}-empty"
                    )))
                    .test_support()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text_secondary)
                    .whitespace_nowrap()
                    .child(table.empty_text()),
            )
            .into_any_element()
    } else {
        let mut row_elements: Vec<AnyElement> = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let text = row.input.read(cx).value().to_string();
            let scope = row.scope;
            let is_selected = selected == Some(index);
            let error = validate_import_name(&text, table == TableKind::Static).err();
            let weak_select = cx.weak_entity();
            let weak_scope = cx.weak_entity();
            let input_element = Input::new(&row.input)
                .aria_label(SharedString::from(format!(
                    "{} 第 {} 行",
                    table.name_column(),
                    index + 1
                )))
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(Hsla::transparent_black())
                .border_color(Hsla::transparent_black())
                .text_color(s.text)
                .text_size(px(13.));
            let mut row_element = div()
                .id(SharedString::from(format!(
                    "settings-editor-general-import-{prefix}-row-{index}"
                )))
                .test_support()
                .relative()
                .h(px(ROW_HEIGHT))
                .w_full()
                .flex_none()
                .when(is_selected, |this| this.bg(s.row_selected_bg))
                .when(!is_selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak_select.update(cx, |this, cx| {
                        this.editor_import_select_row(table, index, cx);
                    });
                })
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .w(px(NAME_COLUMN_WIDTH))
                        .h(px(ROW_HEIGHT))
                        .child(keyide_ui::api::kit::Styled::h(
                            input_element,
                            px(ROW_HEIGHT),
                        )),
                )
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-editor-general-import-{prefix}-scope-{index}"
                        )))
                        .aria_label(scope.label())
                        .test_support()
                        .absolute()
                        .left(px(NAME_COLUMN_WIDTH))
                        .top(px(0.))
                        .w(px(SCOPE_COLUMN_WIDTH))
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .px(px(8.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = weak_scope.update(cx, |this, cx| {
                                this.editor_import_toggle_scope(table, index, cx);
                            });
                        })
                        .child(scope.label()),
                );
            if let Some(error) = error {
                row_element = row_element.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-editor-general-import-{prefix}-error-{index}"
                        )))
                        .aria_label(error)
                        .test_support()
                        .absolute()
                        .left(px(NAME_COLUMN_WIDTH - 28.))
                        .top(px(4.))
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(s.error)
                        .child("!"),
                );
            }
            row_elements.push(row_element.into_any_element());
        }
        let mut rows_container = div()
            .id(SharedString::from(format!(
                "settings-editor-general-import-{prefix}-rows"
            )))
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        for row_element in row_elements {
            rows_container = rows_container.child(row_element);
        }
        rows_container.into_any_element()
    };

    let body = div()
        .id(SharedString::from(format!(
            "settings-editor-general-import-{prefix}-body"
        )))
        .test_support()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(body_children);

    div()
        .id(SharedString::from(format!(
            "settings-editor-general-import-{prefix}-box"
        )))
        .test_support()
        .absolute()
        .left(px(24.))
        .top(px(table.box_top()))
        .w(px(TABLE_BOX_WIDTH))
        .h(px(TABLE_BOX_HEIGHT))
        .border_1()
        .border_color(s.border)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(toolbar)
        .child(body)
        .into_any_element()
}

impl IdeaSettingsPages {
    pub(super) fn editor_import_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> EditorImportUiState {
        EditorImportUiState::new(settings, window, cx)
    }

    fn editor_import_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn editor_import_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.editor_import_settings();
        self.editor_import_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn editor_import_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.editor_import_ui.build_updates(cx)
    }

    pub(super) fn editor_import_mark_saved(&mut self, cx: &App) {
        self.editor_import_ui.mark_saved(cx);
    }

    pub(super) fn editor_import_dirty(&self, cx: &App) -> bool {
        self.editor_import_ui.is_dirty(cx)
    }

    pub(super) fn editor_import_validate(&self, cx: &App) -> Result<(), String> {
        self.editor_import_ui.validate(cx)
    }

    pub fn editor_import_is_dirty(&self, cx: &App) -> bool {
        self.editor_import_ui.is_dirty(cx)
    }

    pub fn editor_import_input(&self, field: &str) -> Option<Entity<InputState>> {
        let (table, index) = parse_row_field(field)?;
        self.editor_import_ui
            .rows(table)
            .get(index)
            .map(|row| row.input.clone())
    }

    pub fn editor_import_rows(&self, which: &str) -> Vec<String> {
        let (base, scope_filter) = match which.rsplit_once(':') {
            Some((base, "ide")) => (base, Some(RowScope::Ide)),
            Some((base, "project")) => (base, Some(RowScope::Project)),
            _ => (which, None),
        };
        let Some(table) = table_from_name(base) else {
            return Vec::new();
        };
        self.editor_import_ui
            .rows(table)
            .iter()
            .filter(|row| scope_filter.is_none_or(|scope| row.scope == scope))
            .map(|row| row.text.borrow().clone())
            .collect()
    }

    pub fn editor_import_row_scope(&self, which: &str, index: usize) -> Option<&'static str> {
        let table = table_from_name(which)?;
        self.editor_import_ui
            .rows(table)
            .get(index)
            .map(|row| row.scope.label())
    }

    pub fn editor_import_selected(&self, which: &str) -> Option<usize> {
        let table = table_from_name(which)?;
        self.editor_import_ui.selected(table)
    }

    pub fn editor_import_row_error(&self, which: &str, index: usize, cx: &App) -> Option<String> {
        let table = table_from_name(which)?;
        let row = self.editor_import_ui.rows(table).get(index)?;
        let text = row.input.read(cx).value().to_string();
        validate_import_name(&text, table == TableKind::Static).err()
    }

    pub fn editor_import_value(&self, field: &str) -> Option<String> {
        let state = &self.editor_import_ui;
        let value = match field {
            "show_xml_tooltip" | "show_xml_auto_import_tooltip" => {
                state.show_xml_tooltip.to_string()
            }
            "classes"
            | "show_java_classes_tooltip"
            | "show_java_auto_import_tooltip_for_classes" => state.show_java_classes.to_string(),
            "static_methods"
            | "show_java_static_tooltip"
            | "show_java_auto_import_tooltip_for_static_members" => {
                state.show_java_static.to_string()
            }
            "insert_imports_on_paste" | "insert_on_paste" => state.insert_on_paste.to_string(),
            "add_unambiguous" | "add_unambiguous_imports_on_the_fly" => {
                state.add_unambiguous.to_string()
            }
            "optimize" | "optimize_imports_on_the_fly" => state.optimize.to_string(),
            "open_menu" => state.open_menu.map(str::to_string)?,
            _ => return None,
        };
        Some(value)
    }

    fn editor_import_sync_input(&mut self, table: TableKind, input: &Entity<InputState>, cx: &App) {
        let id = input.entity_id();
        let text = input.read(cx).value().to_string();
        for row in self.editor_import_ui.rows_mut(table) {
            if row.input.entity_id() == id {
                *row.text.borrow_mut() = text;
                break;
            }
        }
    }

    fn editor_import_focus_input(
        &mut self,
        table: TableKind,
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
    ) {
        let id = input.entity_id();
        let index = self
            .editor_import_ui
            .rows(table)
            .iter()
            .position(|row| row.input.entity_id() == id);
        if let Some(index) = index {
            self.editor_import_ui.set_selected(table, Some(index));
            cx.notify();
        }
    }

    fn editor_import_toggle_bool(&mut self, field: BoolField, cx: &mut Context<Self>) {
        let state = &mut self.editor_import_ui;
        match field {
            BoolField::ShowXml => state.show_xml_tooltip = !state.show_xml_tooltip,
            BoolField::Classes => state.show_java_classes = !state.show_java_classes,
            BoolField::StaticMembers => state.show_java_static = !state.show_java_static,
            BoolField::AddUnambiguous => {
                state.add_unambiguous = !state.add_unambiguous;
            }
            BoolField::Optimize => state.optimize = !state.optimize,
        }
        cx.notify();
    }

    fn editor_import_toggle_paste_menu(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.editor_import_ui;
        state.open_menu = if state.open_menu == Some(MENU_INSERT_ON_PASTE) {
            None
        } else {
            Some(MENU_INSERT_ON_PASTE)
        };
        cx.notify();
    }

    fn editor_import_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.editor_import_ui.open_menu.is_some() {
            self.editor_import_ui.open_menu = None;
            cx.notify();
        }
    }

    fn editor_import_pick_paste(&mut self, value: &'static str, cx: &mut Context<Self>) {
        if PASTE_OPTIONS.iter().any(|(id, _, _)| *id == value) {
            self.editor_import_ui.insert_on_paste = value;
        }
        self.editor_import_ui.open_menu = None;
        cx.notify();
    }

    fn editor_import_add_row(
        &mut self,
        table: TableKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 源码：仅当表为空或最后一行非空时追加空行；最后一行已为空时 `+` 不重复追加。
        if let Some(last) = self.editor_import_ui.rows(table).last()
            && last.input.read(cx).value().is_empty()
        {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let index = self.editor_import_ui.rows(table).len();
        {
            let state = &mut self.editor_import_ui;
            state.rows_mut(table).push(ImportRow {
                input: input.clone(),
                scope: RowScope::Ide,
                text: RefCell::new(String::new()),
            });
            state.set_selected(table, Some(index));
            state.open_menu = None;
        }
        self.editor_import_ui.subscribe_rows(cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn editor_import_remove_selected(&mut self, table: TableKind, cx: &mut Context<Self>) {
        let Some(index) = self.editor_import_ui.selected(table) else {
            return;
        };
        if index >= self.editor_import_ui.rows(table).len() {
            return;
        }
        {
            let state = &mut self.editor_import_ui;
            state.rows_mut(table).remove(index);
            let remaining = state.rows(table).len();
            let next = if index < remaining {
                Some(index)
            } else if remaining > 0 {
                Some(remaining - 1)
            } else {
                None
            };
            state.set_selected(table, next);
        }
        self.editor_import_ui.subscribe_rows(cx);
        cx.notify();
    }

    fn editor_import_toggle_scope(
        &mut self,
        table: TableKind,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.editor_import_ui;
        if let Some(row) = state.rows_mut(table).get_mut(index) {
            row.scope = row.scope.toggled();
        } else {
            return;
        }
        state.set_selected(table, Some(index));
        cx.notify();
    }

    fn editor_import_select_row(&mut self, table: TableKind, index: usize, cx: &mut Context<Self>) {
        if index < self.editor_import_ui.rows(table).len() {
            self.editor_import_ui.set_selected(table, Some(index));
            cx.notify();
        }
    }

    pub(super) fn editor_import_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.editor_import_ui;
        state.sync_texts(cx);
        let show_xml_tooltip = state.show_xml_tooltip;
        let show_java_classes = state.show_java_classes;
        let show_java_static = state.show_java_static;
        let insert_on_paste = state.insert_on_paste;
        let add_unambiguous = state.add_unambiguous;
        let optimize = state.optimize;
        let static_selected = state.static_selected;
        let exclude_selected = state.exclude_selected;
        let open_menu = state.open_menu;

        let xml_header = section_header(
            "settings-editor-general-import-xml-header",
            XML_GROUP_TITLE,
            1.,
            32.,
            550.,
            s,
        );
        let xml_checkbox_row = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(24.))
                .top(px(29.))
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls::checkbox_box(
                    "settings-editor-general-import-show-xml-tooltip",
                    show_xml_tooltip,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.editor_import_toggle_bool(BoolField::ShowXml, cx)
                        });
                    },
                ))
                .child(
                    div()
                        .id("settings-editor-general-import-show-xml-tooltip-label")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(XML_CHECKBOX_LABEL),
                )
        };

        let java_header = section_header(
            "settings-editor-general-import-java-header",
            JAVA_GROUP_TITLE,
            79.,
            31.,
            551.,
            s,
        );

        let tooltip_row = {
            let weak_classes = cx.weak_entity();
            let weak_static = cx.weak_entity();
            div()
                .absolute()
                .left(px(24.))
                .top(px(107.))
                .w(px(558.))
                .h(px(16.))
                .child(
                    div()
                        .id("settings-editor-general-import-tooltip-for-label")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(TOOLTIP_FOR_LABEL),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(187.))
                        .top(px(0.))
                        .w(px(16.))
                        .h(px(16.))
                        .child(controls::checkbox_box(
                            "settings-editor-general-import-classes",
                            show_java_classes,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_classes.update(cx, |this, cx| {
                                    this.editor_import_toggle_bool(BoolField::Classes, cx)
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .id("settings-editor-general-import-classes-label")
                        .test_support()
                        .absolute()
                        .left(px(211.))
                        .top(px(0.))
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(CLASSES_LABEL),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(270.))
                        .top(px(0.))
                        .w(px(16.))
                        .h(px(16.))
                        .child(controls::checkbox_box(
                            "settings-editor-general-import-static-fields",
                            show_java_static,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_static.update(cx, |this, cx| {
                                    this.editor_import_toggle_bool(BoolField::StaticMembers, cx)
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .id("settings-editor-general-import-static-fields-label")
                        .test_support()
                        .absolute()
                        .left(px(294.))
                        .top(px(0.))
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(STATIC_METHODS_LABEL),
                )
        };

        let insert_label = label_box(
            "settings-editor-general-import-insert-on-paste-label",
            INSERT_ON_PASTE_LABEL,
            24.,
            136.,
            28.,
            s.text,
        );
        let insert_combo = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(170.))
                .top(px(136.))
                .child(import_combo_box(
                    "settings-editor-general-import-insert-on-paste",
                    paste_label(insert_on_paste),
                    86.,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ =
                            weak.update(cx, |this, cx| this.editor_import_toggle_paste_menu(cx));
                    },
                ))
        };

        let add_unambiguous_checkbox = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(24.))
                .top(px(176.))
                .w(px(16.))
                .h(px(16.))
                .child(controls::checkbox_box(
                    "settings-editor-general-import-add-unambiguous",
                    add_unambiguous,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.editor_import_toggle_bool(BoolField::AddUnambiguous, cx)
                        });
                    },
                ))
        };
        let add_unambiguous_label = label_box(
            "settings-editor-general-import-add-unambiguous-label",
            ADD_UNAMBIGUOUS_LABEL,
            48.,
            176.,
            16.,
            s.text,
        );
        let help_add_unambiguous = help_icon(
            "settings-editor-general-import-help-add-unambiguous",
            HELP_ADD_UNAMBIGUOUS,
            269.,
            177.,
            s,
        );

        let optimize_checkbox = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(24.))
                .top(px(205.))
                .w(px(16.))
                .h(px(16.))
                .child(controls::checkbox_box(
                    "settings-editor-general-import-optimize",
                    optimize,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.editor_import_toggle_bool(BoolField::Optimize, cx)
                        });
                    },
                ))
        };
        let optimize_label = label_box(
            "settings-editor-general-import-optimize-label",
            OPTIMIZE_LABEL,
            48.,
            205.,
            16.,
            s.text,
        );
        let help_optimize = help_icon(
            "settings-editor-general-import-help-optimize",
            HELP_OPTIMIZE,
            214.,
            206.,
            s,
        );
        let project_scope_icon = project_icon(235., 209., s);

        let static_table_label = div()
            .id("settings-editor-general-import-static-label")
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(234.))
            .w(px(558.))
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(STATIC_TABLE_LABEL);
        let static_table = import_table(
            TableKind::Static,
            &state.static_rows,
            static_selected,
            s,
            cx,
        );
        let static_comment = div()
            .id("settings-editor-general-import-static-comment")
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(380.))
            .w(px(558.))
            .h(px(30.))
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(s.text_secondary)
            .child(STATIC_COMMENT);

        let exclude_table_label = div()
            .id("settings-editor-general-import-exclude-label")
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(424.))
            .w(px(558.))
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(EXCLUDE_TABLE_LABEL);
        let exclude_table = import_table(
            TableKind::Exclude,
            &state.exclude_rows,
            exclude_selected,
            s,
            cx,
        );
        let exclude_comment = div()
            .id("settings-editor-general-import-exclude-comment")
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(570.))
            .w(px(558.))
            .h(px(15.))
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(s.text_secondary)
            .child(EXCLUDE_COMMENT);

        let mut overlays: Vec<AnyElement> = Vec::new();
        if open_menu.is_some() {
            let weak = cx.weak_entity();
            overlays.push(
                div()
                    .id("settings-editor-general-import-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.editor_import_close_menu(cx));
                    })
                    .into_any_element(),
            );
        }
        if open_menu == Some(MENU_INSERT_ON_PASTE) {
            let mut menu = div()
                .id("settings-editor-general-import-insert-on-paste-menu")
                .test_support()
                .absolute()
                .left(px(170.))
                .top(px(167.))
                .w(px(86.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (value, label, slug) in PASTE_OPTIONS {
                let selected = value == insert_on_paste;
                let weak = cx.weak_entity();
                menu = menu.child(menu_item(
                    format!("settings-editor-general-import-insert-on-paste-{slug}"),
                    label,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ =
                            weak.update(cx, |this, cx| this.editor_import_pick_paste(value, cx));
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        }

        let mut page = div()
            .id("settings-editor-general-import-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(xml_header)
            .child(xml_checkbox_row)
            .child(java_header)
            .child(tooltip_row)
            .child(insert_label)
            .child(insert_combo)
            .child(add_unambiguous_checkbox)
            .child(add_unambiguous_label)
            .child(help_add_unambiguous)
            .child(optimize_checkbox)
            .child(optimize_label)
            .child(help_optimize)
            .child(project_scope_icon)
            .child(static_table_label)
            .child(static_table)
            .child(static_comment)
            .child(exclude_table_label)
            .child(exclude_table)
            .child(exclude_comment);
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
