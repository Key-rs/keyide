//! 设置窗口「代码折叠」页（`editor.code.folding`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格依据（只读参考 `_ref/intellij-community` 与本机 IDEA Community jar / localization-zh）：
//! - `CodeFoldingConfigurable.kt`（`BoundCompositeConfigurable<CodeFoldingOptionsProvider>` +
//!   Kotlin UI DSL）：顶部「显示代码折叠箭头」复选框 + `Always`/`On mouse hover` 下拉
//!   （映射 `EditorSettingsExternalizable.myOptions.IS_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER`），
//!   缩进行「显示底部箭头」（`IS_FOLDING_ENDINGS_SHOWN`，`enabledIf` 顶部箭头），
//!   `Fold by default:` 标签，随后按 `com.intellij.codeFoldingOptionsProvider` 顺序渲染
//!   General → Java → JSON → Markdown → XML → YAML 六组；
//! - 本机安装共 6 个 provider，34 个真实持久化设置项：32 个复选 + 1 个下拉（布尔
//!   `folding_outline_shown_only_on_hover`）+ 1 个 YAML 整数输入（`abbreviationLengthLimit`，
//!   默认 20，范围 1..=2147483647）；默认值逐项取自各 `@State` 组件构造器/字段声明（§2.3）；
//! - 中文文案逐项取自本机 `localization-zh`：`title.general` 用 `ApplicationBundle` 的
//!   「常规」（不是 `IdeBundle` 的「系统设置」）、`checkbox.collapse.title.imports` 为
//!   「Import」；Markdown `collapse.details` 中文包缺失该 key，按回退使用英文原文
//!   `Collapse <details> blocks`；YAML 单位 `{0,choice,1#字符|2#字符}` 单复数均为「字符」；
//! - 布局对照 `.scratch/idea-ref/settings/editor.code.folding.png`（884×692，页面原点
//!   (272,85)，页面内容宽 582 = x272..853，自然高度滚动）：顶部行槽高 28（复选框 y6、
//!   下拉 (183,0) 143×28）、第二行 y34（缩进 24）、`默认折叠:` 文本盒 y90、组标题行高 16
//!   （标题 x24，分隔线 y=标题行+8 且右缘 x582）、组内行槽高 28 / 行距 29（行间 1px），
//!   General 首行槽顶 y141（复选框 y147），Java 首行槽顶 y335（复选框 y341），
//!   组间间隔 28px；行 8（Java `Replace 'var'…`）复选框 rel y544（绝对 y629）。
//!
//! 持久化（全部 `SettingScope::Application`，owner = `generic::STORAGE_PREFIX`，raw key +
//! schema 校验，共 34 键，前缀 `idea.settings.editor.code.folding.`）：
//! `show_folding_arrows`、`folding_outline_shown_only_on_hover`、`show_bottom_arrows`、
//! `collapse_file_header`、`collapse_imports`、`collapse_doc_comments`、`collapse_methods`、
//! `collapse_custom_folding_regions`、`collapse_one_line_methods`、`collapse_accessors`、
//! `collapse_inner_classes`、`collapse_anonymous_classes`、`collapse_annotations`、
//! `collapse_closures`、`collapse_constructor_generic_parameters`、
//! `replace_var_with_inferred_type`、`collapse_i18n_messages`、`collapse_suppress_warnings`、
//! `collapse_end_of_line_comments`、`collapse_multiline_comments`、`json_show_key_count`、
//! `json_show_first_key`、`markdown_collapse_front_matter`、`markdown_collapse_links`、
//! `markdown_collapse_tables`、`markdown_collapse_code_fences`、
//! `markdown_collapse_table_of_contents`、`markdown_collapse_details`、`xml_collapse_tags`、
//! `xml_collapse_html_style_attribute`、`xml_collapse_entities`、`xml_collapse_data_uri`、
//! `yaml_use_abbreviation`、`yaml_abbreviation_length_limit`。
//!
//! 交互：顶部箭头取消勾选时「显示底部箭头」保持可见、占位不变但禁用且不响应点击（保留原值，
//! 重新勾选后恢复可用）；下拉始终可用（不受顶部箭头影响），展开菜单由页面根部覆盖层绘制，
//! 点击遮罩或再次点击控件关闭，选择后写草稿并关闭；YAML 复选取消时整数框禁用但草稿值保留，
//! Apply 仍写回其值；Apply 只返回变化键；YAML 整数框文本非整数/越界时校验失败，由壳显示
//! 错误并保留草稿；`discard`/`reload` 重读设置、重置输入框并关闭菜单。
//!
//! 未接线与已知差异登记（不伪造运行时/占位）：
//! - keyide 当前没有 `CodeFoldingManager` / 各语言 `FoldingBuilder` / `EditorFactory.refreshAllEditors`
//!   钩子 / `EditorOptionsListener.FOLDING_CONFIGURABLE_TOPIC` 消费者，也没有选项级 TopHit 搜索；
//!   本页只承担真实控件、草稿、校验与持久化，Apply 不会驱动编辑器重新折叠或刷新编辑器。
//! - IDEA 中 Java/JSON/Markdown/XML/YAML 组由插件经 `com.intellij.codeFoldingOptionsProvider`
//!   动态贡献，插件禁用时分组消失；keyide 没有该扩展点与对应语言插件生命周期，这里按主会话
//!   决策静态实现全部 6 组 34 项真实设置（值真实持久化，但不会随插件状态动态撤回）。
//! - 共享设置壳 `render.rs` 滚动容器固定 `.bottom(px(9.))`，884×692 下会在 y632 附近提前裁切，
//!   而参考页内容可见到 y640（第 8 行 Java 复选框/文字底部 12px 可见）、页脚分隔线 y641；
//!   页面无法局部修复该壳层差异，几何测试只断言 DOM/布局 bounds（第 8 行 rel y544 不受裁剪影响）。
//! - 参考截图只覆盖首屏（顶部 3 项 + General 5 项 + Java 前 8 项）；Java 9–12 与 JSON/Markdown/
//!   XML/YAML 在折叠线下方，组间距/标题线/行距按已实测的 General→Java 规律外推，未实拍复核。
//! - 下拉展开菜单、禁用态颜色、YAML 行内输入框宽度与间距、JSON `showFirstKey` 的 tooltip
//!   描述均无参考截图，沿用既有 `controls`/主题令牌；中文标题更窄导致分组标题线起点自然左移
//!   （右缘固定 582），顶部下拉按实测固定 rel x183 以消除中英文字宽差异。
//! - 持久化使用 keyide 自身 `SettingsService` raw key JSON，不与 IDEA `editor.xml` 互通。

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, WeakEntity, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.code.folding");

const KEY_SHOW_FOLDING_ARROWS: &str = "show_folding_arrows";
const KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER: &str = "folding_outline_shown_only_on_hover";
const KEY_SHOW_BOTTOM_ARROWS: &str = "show_bottom_arrows";
const KEY_YAML_USE_ABBREVIATION: &str = "yaml_use_abbreviation";
const KEY_YAML_ABBREVIATION_LENGTH_LIMIT: &str = "yaml_abbreviation_length_limit";

const DEFAULT_YAML_LENGTH_LIMIT: i64 = 20;
const MIN_YAML_LENGTH_LIMIT: i64 = 1;
const MAX_YAML_LENGTH_LIMIT: i64 = 2_147_483_647;
const YAML_LENGTH_ERROR: &str = "折叠长度限制必须为 1 到 2147483647 之间的整数";

const MENU_ARROWS_MODE: &str = "arrows_mode";

/// 页面内容宽 582（参考 x272..853，`accessibility` 同宽）。
const PAGE_WIDTH: f32 = 582.;
/// 页面自然高度：顶部 62 + 折叠标签 44 + General(13+16+6+144) + Java(28+16+6+347)
/// + JSON(28+16+6+57) + Markdown(28+16+6+173) + XML(28+16+6+115) + YAML(28+16+6+28) + 底部 16。
const PAGE_CONTENT_HEIGHT: f32 = 1271.;

const ARROW_ENABLED: u32 = 0x9F_A3_AA;

/// 8×6 下拉箭头（参考实测墨迹 8×6，抗锯齿中间色 `#676A6F`～`#9FA2A8`）。
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0.75 1.25L4 4.5L7.25 1.25" stroke="#000000" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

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

fn arrows_mode_label(on_hover: bool) -> &'static str {
    if on_hover {
        "鼠标悬停时"
    } else {
        "始终"
    }
}

/// 中文语言包 `YAMLFoldingSettings.abbreviation.units.of.measurement` 为
/// `{0,choice,1#字符|2#字符}`：单复数均渲染「字符」。
fn yaml_units_label(_limit: i64) -> &'static str {
    "字符"
}

fn parse_yaml_length(text: &str) -> Option<i64> {
    let value = text.trim().parse::<i64>().ok()?;
    (MIN_YAML_LENGTH_LIMIT..=MAX_YAML_LENGTH_LIMIT)
        .contains(&value)
        .then_some(value)
}

#[derive(Clone, Copy)]
struct BoolOption {
    /// 持久化 raw key 后缀（`idea.settings.editor.code.folding.<key>`）。
    key: &'static str,
    /// 页面控件元素 id（下拉项对应闭合框 id）。
    id: &'static str,
    /// 中文文案（localization-zh 精确值 / 缺失回退）。
    label: &'static str,
    /// 可选 i18n key（承载产品/生态文案；优先于 label）。
    label_key: Option<&'static str>,
    /// IDEA 源码默认值。
    default: bool,
}

static SHOW_FOLDING_ARROWS_OPTION: BoolOption = BoolOption {
    key: KEY_SHOW_FOLDING_ARROWS,
    id: "settings-editor-code-folding-show-arrows",
    label: "显示代码折叠箭头",
    default: true,
    label_key: None,
};

static FOLDING_OUTLINE_HOVER_OPTION: BoolOption = BoolOption {
    key: KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER,
    id: "settings-editor-code-folding-arrows-mode",
    label: "鼠标悬停时",
    default: true,
    label_key: None,
};

static SHOW_BOTTOM_ARROWS_OPTION: BoolOption = BoolOption {
    key: KEY_SHOW_BOTTOM_ARROWS,
    id: "settings-editor-code-folding-show-bottom-arrows",
    label: "显示底部箭头",
    default: false,
    label_key: None,
};

/// General provider（`BaseCodeFoldingOptionsProvider` / `CodeFoldingSettings`）。
static GENERAL_OPTIONS: [BoolOption; 5] = [
    BoolOption {
        key: "collapse_file_header",
        id: "settings-editor-code-folding-collapse-file-header",
        label: "文件头",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "collapse_imports",
        id: "settings-editor-code-folding-collapse-imports",
        label: "Import",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "collapse_doc_comments",
        id: "settings-editor-code-folding-collapse-doc-comments",
        label: "文档注释",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_methods",
        id: "settings-editor-code-folding-collapse-methods",
        label: "方法体",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_custom_folding_regions",
        id: "settings-editor-code-folding-collapse-custom-regions",
        label: "自定义折叠区域",
        default: false,
        label_key: None,
    },
];

/// Java provider（`JavaCodeFoldingOptionsProvider` / `JavaCodeFoldingSettingsBase`）。
static JAVA_OPTIONS: [BoolOption; 12] = [
    BoolOption {
        key: "collapse_one_line_methods",
        id: "settings-editor-code-folding-collapse-one-line-methods",
        label: "一行方法",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "collapse_accessors",
        id: "settings-editor-code-folding-collapse-accessors",
        label: "简单属性访问器",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_inner_classes",
        id: "settings-editor-code-folding-collapse-inner-classes",
        label: "内部类",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_anonymous_classes",
        id: "settings-editor-code-folding-collapse-anonymous-classes",
        label: "匿名类",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_annotations",
        id: "settings-editor-code-folding-collapse-annotations",
        label: "注解",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_closures",
        id: "settings-editor-code-folding-collapse-closures",
        label: "",
        label_key: Some("settings.editor_folding.collapse_closures_label"),
        default: true,
    },
    BoolOption {
        key: "collapse_constructor_generic_parameters",
        id: "settings-editor-code-folding-collapse-generic-constructor-parameters",
        label: "通用构造函数和方法形参",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "replace_var_with_inferred_type",
        id: "settings-editor-code-folding-replace-var-inferred-type",
        label: "使用推断类型替换 'var'",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_i18n_messages",
        id: "settings-editor-code-folding-collapse-i18n-messages",
        label: "I18n 字符串",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "collapse_suppress_warnings",
        id: "settings-editor-code-folding-collapse-suppress-warnings",
        label: "@SuppressWarnings",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "collapse_end_of_line_comments",
        id: "settings-editor-code-folding-collapse-eol-comments",
        label: "行尾注释序列",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "collapse_multiline_comments",
        id: "settings-editor-code-folding-collapse-multiline-comments",
        label: "多行注释",
        default: false,
        label_key: None,
    },
];

/// JSON provider（`JsonFoldingOptionsProvider` / `JsonFoldingSettings`）。
static JSON_OPTIONS: [BoolOption; 2] = [
    BoolOption {
        key: "json_show_key_count",
        id: "settings-editor-code-folding-json-show-key-count",
        label: "显示折叠 JSON 中的键数",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "json_show_first_key",
        id: "settings-editor-code-folding-json-show-first-key",
        label: "显示折叠 JSON 中的第一个键",
        default: false,
        label_key: None,
    },
];

/// Markdown provider（`MarkdownCodeFoldingOptionsProvider` / `State`）。
static MARKDOWN_OPTIONS: [BoolOption; 6] = [
    BoolOption {
        key: "markdown_collapse_front_matter",
        id: "settings-editor-code-folding-markdown-collapse-front-matter",
        label: "收起 front matter",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "markdown_collapse_links",
        id: "settings-editor-code-folding-markdown-collapse-links",
        label: "收起链接",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "markdown_collapse_tables",
        id: "settings-editor-code-folding-markdown-collapse-tables",
        label: "收起表",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "markdown_collapse_code_fences",
        id: "settings-editor-code-folding-markdown-collapse-code-fences",
        label: "收起代码隔离",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "markdown_collapse_table_of_contents",
        id: "settings-editor-code-folding-markdown-collapse-table-of-contents",
        label: "收起目录",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "markdown_collapse_details",
        id: "settings-editor-code-folding-markdown-collapse-details",
        // 中文语言包缺失该 key（全 jar 无匹配），按回退使用英文原文。
        label: "Collapse <details> blocks",
        default: true,
        label_key: None,
    },
];

/// XML provider（`XmlCodeFoldingOptionsProvider` / `XmlFoldingSettings.State`）。
static XML_OPTIONS: [BoolOption; 4] = [
    BoolOption {
        key: "xml_collapse_tags",
        id: "settings-editor-code-folding-xml-collapse-tags",
        label: "XML标签",
        default: false,
        label_key: None,
    },
    BoolOption {
        key: "xml_collapse_html_style_attribute",
        id: "settings-editor-code-folding-xml-collapse-html-style-attribute",
        label: "HTML 'style' 特性",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "xml_collapse_entities",
        id: "settings-editor-code-folding-xml-collapse-entities",
        label: "XML 实体",
        default: true,
        label_key: None,
    },
    BoolOption {
        key: "xml_collapse_data_uri",
        id: "settings-editor-code-folding-xml-collapse-data-uri",
        label: "数据 URI",
        default: true,
        label_key: None,
    },
];

/// YAML provider（`YAMLFoldingOptionsProvider` / `YAMLFoldingSettings.useAbbreviation`）。
static YAML_USE_ABBREVIATION_OPTION: BoolOption = BoolOption {
    key: KEY_YAML_USE_ABBREVIATION,
    id: "settings-editor-code-folding-yaml-use-abbreviation",
    label: "将折叠的键和值限制为",
    default: true,
    label_key: None,
};

/// 全部 33 个布尔设置（32 个复选框 + 1 个下拉映射的 `hover` 布尔），按 UI 顺序。
fn all_bool_options() -> Vec<&'static BoolOption> {
    let mut options = vec![
        &SHOW_FOLDING_ARROWS_OPTION,
        &FOLDING_OUTLINE_HOVER_OPTION,
        &SHOW_BOTTOM_ARROWS_OPTION,
    ];
    options.extend(GENERAL_OPTIONS.iter());
    options.extend(JAVA_OPTIONS.iter());
    options.extend(JSON_OPTIONS.iter());
    options.extend(MARKDOWN_OPTIONS.iter());
    options.extend(XML_OPTIONS.iter());
    options.push(&YAML_USE_ABBREVIATION_OPTION);
    options
}

fn bool_option(key: &str) -> Option<&'static BoolOption> {
    all_bool_options()
        .into_iter()
        .find(|option| option.key == key)
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_all_bools(settings: Option<&SettingsService>) -> BTreeMap<&'static str, bool> {
    all_bool_options()
        .into_iter()
        .map(|option| (option.key, load_bool(settings, option.key, option.default)))
        .collect()
}

fn load_yaml_length_limit(settings: Option<&SettingsService>) -> i64 {
    settings
        .and_then(|service| {
            service
                .get_raw(&storage_key(KEY_YAML_ABBREVIATION_LENGTH_LIMIT))
                .ok()
        })
        .and_then(|value| value.as_i64())
        .filter(|value| (MIN_YAML_LENGTH_LIMIT..=MAX_YAML_LENGTH_LIMIT).contains(value))
        .unwrap_or(DEFAULT_YAML_LENGTH_LIMIT)
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for option in all_bool_options() {
        let _ = settings.register_raw(
            storage_key(option.key),
            owner,
            SettingScope::Application,
            Value::Bool(option.default),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_YAML_ABBREVIATION_LENGTH_LIMIT),
        owner,
        SettingScope::Application,
        Value::from(DEFAULT_YAML_LENGTH_LIMIT),
        |value| match value.as_i64() {
            Some(number) if (MIN_YAML_LENGTH_LIMIT..=MAX_YAML_LENGTH_LIMIT).contains(&number) => {
                Ok(())
            }
            Some(number) => Err(format!(
                "折叠长度限制必须为 {MIN_YAML_LENGTH_LIMIT} 到 {MAX_YAML_LENGTH_LIMIT} 之间的整数（当前 {number}）"
            )),
            None => Err("折叠长度限制必须为整数".to_string()),
        },
    );
}

/// 代码折叠页草稿状态：33 个布尔草稿/基线与 YAML 整数输入框（输入框实体持文本草稿）。
pub(super) struct EditorFoldingUiState {
    values: BTreeMap<&'static str, bool>,
    baseline: BTreeMap<&'static str, bool>,
    yaml_length_input: Entity<InputState>,
    baseline_yaml_length_text: String,
    open_menu: Option<&'static str>,
}

impl EditorFoldingUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        register_schema(settings);
        let values = load_all_bools(settings);
        let yaml_length_text = load_yaml_length_limit(settings).to_string();
        let yaml_length_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(SharedString::from(yaml_length_text.clone()))
        });
        Self {
            baseline: values.clone(),
            values,
            yaml_length_input,
            baseline_yaml_length_text: yaml_length_text,
            open_menu: None,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.yaml_length_input.clone()]
    }

    fn bool_value(&self, key: &str) -> bool {
        self.values.get(key).copied().unwrap_or_else(|| {
            bool_option(key)
                .map(|option| option.default)
                .unwrap_or(false)
        })
    }

    fn toggle_bool(&mut self, key: &'static str) {
        if let Some(option) = bool_option(key) {
            let entry = self.values.entry(option.key).or_insert(option.default);
            *entry = !*entry;
        }
    }

    fn set_bool(&mut self, key: &'static str, value: bool) {
        if let Some(option) = bool_option(key) {
            self.values.insert(option.key, value);
        }
    }

    fn yaml_length_text(&self, cx: &App) -> String {
        self.yaml_length_input.read(cx).value().to_string()
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.values != self.baseline {
            return true;
        }
        self.yaml_length_text(cx) != self.baseline_yaml_length_text
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let text = self.yaml_length_text(cx);
        match parse_yaml_length(&text) {
            Some(_) => Ok(()),
            None => Err(YAML_LENGTH_ERROR.to_string()),
        }
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        for option in all_bool_options() {
            let current = self.bool_value(option.key);
            let baseline = self
                .baseline
                .get(option.key)
                .copied()
                .unwrap_or(option.default);
            if current != baseline {
                updates.push((
                    storage_key(option.key),
                    SettingScope::Application,
                    Value::Bool(current),
                ));
            }
        }
        let yaml_text = self.yaml_length_text(cx);
        if yaml_text != self.baseline_yaml_length_text
            && let Some(limit) = parse_yaml_length(&yaml_text)
        {
            let baseline_limit = parse_yaml_length(&self.baseline_yaml_length_text)
                .unwrap_or(DEFAULT_YAML_LENGTH_LIMIT);
            if limit != baseline_limit {
                updates.push((
                    storage_key(KEY_YAML_ABBREVIATION_LENGTH_LIMIT),
                    SettingScope::Application,
                    Value::from(limit),
                ));
            }
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline = self.values.clone();
        self.baseline_yaml_length_text = self.yaml_length_text(cx);
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.values = load_all_bools(settings);
        self.baseline = self.values.clone();
        let yaml_length_text = load_yaml_length_limit(settings).to_string();
        self.baseline_yaml_length_text = yaml_length_text.clone();
        self.yaml_length_input.update(cx, |input, cx| {
            input.set_value(yaml_length_text, window, cx);
        });
        self.open_menu = None;
    }
}

pub(super) fn watch_inputs(
    state: &EditorFoldingUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    state
        .input_entities()
        .into_iter()
        .map(|input| {
            cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        })
        .collect()
}

fn mode_combo_box(
    id: &'static str,
    text: &'static str,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = SharedString::from(text);
    let arrow = if enabled {
        hsla(ARROW_ENABLED)
    } else {
        s.text_disabled
    };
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
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .when(enabled, |this| {
            this.bg(s.menu_bg).cursor_pointer().on_click(on_click)
        })
        .when(!enabled, |this| this.bg(Hsla::transparent_black()))
        .child(
            div()
                .pl(px(8.))
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .child(text),
        )
        .child(div().flex_1())
        .child(
            div().pr(px(10.)).flex_none().child(
                crate::api::kit::component::Icon::default()
                    .data(CHEVRON_DOWN_SVG)
                    .size(px(8.))
                    .text_color(arrow),
            ),
        )
        .into_any_element()
}

fn menu_item(
    id: &'static str,
    label: &'static str,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = SharedString::from(label);
    div()
        .id(id)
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

/// 分组标题行：高 16，缩进 24；标题 13px + 6px 间隔 + 1px 分隔线（y=行顶+8，右缘 582）。
fn group_header(group_id: &str, title: &str, s: &Settings) -> AnyElement {
    let header_id = SharedString::from(format!("settings-editor-code-folding-group-{group_id}"));
    let title_id = SharedString::from(format!(
        "settings-editor-code-folding-group-{group_id}-title"
    ));
    let line_id = SharedString::from(format!(
        "settings-editor-code-folding-group-{group_id}-line"
    ));
    div()
        .id(header_id)
        .test_support()
        .relative()
        .w_full()
        .h(px(16.))
        .pl(px(24.))
        .flex()
        .items_start()
        .gap(px(6.))
        .child(
            div()
                .id(title_id)
                .test_support()
                .flex_none()
                .h(px(16.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .whitespace_nowrap()
                .child(title.to_string()),
        )
        .child(
            div()
                .id(line_id)
                .test_support()
                .flex_1()
                .h(px(1.))
                .mt(px(8.))
                .bg(s.menu_border),
        )
        .into_any_element()
}

/// 组内复选行：行槽高 28，复选框 (48, +6) 16×16，文本 x72，行间距 1（pitch 29）。
fn checkbox_option_row(
    option: &BoolOption,
    checked: bool,
    enabled: bool,
    s: &Settings,
    cx: &App,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = match option.label_key {
        Some(key) => super::tr(cx, key),
        None => SharedString::from(option.label),
    };
    let suffix = option
        .id
        .strip_prefix("settings-editor-code-folding-")
        .unwrap_or(option.key);
    let row_id = SharedString::from(format!("settings-editor-code-folding-row-{suffix}"));
    let label_color = if enabled { s.text } else { s.text_disabled };
    div()
        .id(row_id)
        .test_support()
        .relative()
        .w_full()
        .h(px(28.))
        .child(
            div()
                .absolute()
                .left(px(48.))
                .top(px(6.))
                .child(controls::checkbox_box(
                    option.id, checked, enabled, s, on_toggle,
                )),
        )
        .child(
            div()
                .absolute()
                .left(px(72.))
                .top(px(6.))
                .h(px(16.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(label_color)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

fn checkbox_rows(
    options: &[BoolOption],
    state: &EditorFoldingUiState,
    weak: &WeakEntity<SettingsPagesHost>,
    s: &Settings,
    cx: &App,
) -> Vec<AnyElement> {
    options
        .iter()
        .map(|option| {
            let weak = weak.clone();
            let key = option.key;
            let checked = state.bool_value(key);
            checkbox_option_row(
                option,
                checked,
                true,
                s,
                cx,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.editor_folding_toggle_bool(key, cx));
                },
            )
        })
        .collect()
}

fn disabled_field(text: String, s: &Settings) -> AnyElement {
    div()
        .w_full()
        .h(px(28.))
        .rounded(px(4.))
        .border_1()
        .border_color(s.menu_border)
        .bg(s.input_bg)
        .px(px(8.))
        .pb(px(2.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text_disabled)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

impl SettingsPagesHost {
    pub(super) fn editor_folding_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> EditorFoldingUiState {
        EditorFoldingUiState::new(settings, window, cx)
    }

    fn editor_folding_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn editor_folding_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.editor_folding_settings();
        self.editor_folding_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn editor_folding_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.editor_folding_ui.build_updates(cx)
    }

    pub(super) fn editor_folding_mark_saved(&mut self, cx: &App) {
        self.editor_folding_ui.mark_saved(cx);
    }

    pub(super) fn editor_folding_dirty(&self, cx: &App) -> bool {
        self.editor_folding_ui.is_dirty(cx)
    }

    pub(super) fn editor_folding_validate(&self, cx: &App) -> Result<(), String> {
        self.editor_folding_ui.validate(cx)
    }

    pub fn editor_folding_is_dirty(&self, cx: &App) -> bool {
        self.editor_folding_ui.is_dirty(cx)
    }

    pub fn editor_folding_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "yaml_length_limit" | "yaml_abbreviation_length_limit" | "length_limit" => {
                Some(self.editor_folding_ui.yaml_length_input.clone())
            }
            _ => None,
        }
    }

    /// 页面状态观察（测试/宿主）：接受持久化 key 后缀、复选框元素 id 或别名。
    /// YAML 整数框文本请经 `editor_folding_input("yaml_length_limit")` 读取。
    pub fn editor_folding_value(&self, id: &str) -> Option<String> {
        let state = &self.editor_folding_ui;
        if let Some(option) = bool_option(id) {
            return Some(state.bool_value(option.key).to_string());
        }
        let stripped = id
            .strip_prefix("settings-editor-code-folding-")
            .unwrap_or(id)
            .replace('-', "_");
        if let Some(option) = bool_option(&stripped) {
            return Some(state.bool_value(option.key).to_string());
        }
        let normalized = id.replace('-', "_");
        if let Some(option) = bool_option(&normalized) {
            return Some(state.bool_value(option.key).to_string());
        }
        match id {
            "arrows_mode" => {
                let value = if state.bool_value(KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER) {
                    "on_hover"
                } else {
                    "always"
                };
                Some(value.to_string())
            }
            "arrows_mode_label" => Some(
                arrows_mode_label(state.bool_value(KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER))
                    .to_string(),
            ),
            "yaml_units" | "yaml_length_units" => {
                Some(yaml_units_label(DEFAULT_YAML_LENGTH_LIMIT).to_string())
            }
            "open_menu" => state.open_menu.map(str::to_string),
            _ => None,
        }
    }

    pub fn editor_folding_menu_open(&self) -> Option<String> {
        self.editor_folding_ui.open_menu.map(str::to_string)
    }

    fn editor_folding_toggle_bool(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.editor_folding_ui.toggle_bool(key);
        cx.notify();
    }

    fn editor_folding_toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.editor_folding_ui.open_menu =
            if self.editor_folding_ui.open_menu == Some(MENU_ARROWS_MODE) {
                None
            } else {
                Some(MENU_ARROWS_MODE)
            };
        cx.notify();
    }

    fn editor_folding_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.editor_folding_ui.open_menu.is_some() {
            self.editor_folding_ui.open_menu = None;
            cx.notify();
        }
    }

    fn editor_folding_pick_arrows_mode(&mut self, on_hover: bool, cx: &mut Context<Self>) {
        self.editor_folding_ui
            .set_bool(KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER, on_hover);
        self.editor_folding_ui.open_menu = None;
        cx.notify();
    }

    pub(super) fn editor_folding_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.editor_folding_ui;
        let show_arrows = state.bool_value(KEY_SHOW_FOLDING_ARROWS);
        let show_bottom_arrows = state.bool_value(KEY_SHOW_BOTTOM_ARROWS);
        let hover_only = state.bool_value(KEY_FOLDING_OUTLINE_SHOWN_ONLY_ON_HOVER);
        let yaml_enabled = state.bool_value(KEY_YAML_USE_ABBREVIATION);
        let yaml_text = state.yaml_length_text(cx);
        let open_menu = state.open_menu;
        let weak = cx.weak_entity();

        // ---------- 顶部行 1：显示代码折叠箭头 + 下拉（始终/鼠标悬停时） ----------
        let show_arrows_box = {
            let weak = weak.clone();
            controls::checkbox_box(
                "settings-editor-code-folding-show-arrows",
                show_arrows,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.editor_folding_toggle_bool(KEY_SHOW_FOLDING_ARROWS, cx)
                    });
                },
            )
        };
        let arrows_mode_combo = {
            let weak = weak.clone();
            mode_combo_box(
                "settings-editor-code-folding-arrows-mode",
                arrows_mode_label(hover_only),
                143.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.editor_folding_toggle_menu(cx));
                },
            )
        };
        let top_row = div()
            .id("settings-editor-code-folding-top-row")
            .test_support()
            .relative()
            .w_full()
            .h(px(28.))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(6.))
                    .child(show_arrows_box),
            )
            .child(
                div()
                    .id("settings-editor-code-folding-show-arrows-label")
                    .test_support()
                    .absolute()
                    .left(px(24.))
                    .top(px(6.))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child("显示代码折叠箭头"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(183.))
                    .top(px(0.))
                    .child(arrows_mode_combo),
            );

        // ---------- 顶部行 2（缩进 24）：显示底部箭头，随顶部箭头联动禁用 ----------
        let bottom_arrows_box = {
            let weak = weak.clone();
            controls::checkbox_box(
                "settings-editor-code-folding-show-bottom-arrows",
                show_bottom_arrows,
                show_arrows,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        if this.editor_folding_ui.bool_value(KEY_SHOW_FOLDING_ARROWS) {
                            this.editor_folding_toggle_bool(KEY_SHOW_BOTTOM_ARROWS, cx);
                        }
                    });
                },
            )
        };
        let bottom_row = div()
            .id("settings-editor-code-folding-bottom-row")
            .test_support()
            .relative()
            .w_full()
            .h(px(28.))
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .top(px(6.))
                    .child(bottom_arrows_box),
            )
            .child(
                div()
                    .id("settings-editor-code-folding-show-bottom-arrows-label")
                    .test_support()
                    .absolute()
                    .left(px(48.))
                    .top(px(6.))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if show_arrows { s.text } else { s.text_disabled })
                    .whitespace_nowrap()
                    .child("显示底部箭头"),
            );

        // ---------- 各组复选行 ----------
        let general_rows = checkbox_rows(&GENERAL_OPTIONS, state, &weak, s, cx);
        let java_rows = checkbox_rows(&JAVA_OPTIONS, state, &weak, s, cx);
        let json_rows = checkbox_rows(&JSON_OPTIONS, state, &weak, s, cx);
        let markdown_rows = checkbox_rows(&MARKDOWN_OPTIONS, state, &weak, s, cx);
        let xml_rows = checkbox_rows(&XML_OPTIONS, state, &weak, s, cx);

        // ---------- YAML 行：复选 + 整数输入框 + 单位标签 ----------
        let yaml_row = {
            let weak_yaml = weak.clone();
            let yaml_checkbox = controls::checkbox_box(
                "settings-editor-code-folding-yaml-use-abbreviation",
                yaml_enabled,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_yaml.update(cx, |this, cx| {
                        this.editor_folding_toggle_bool(KEY_YAML_USE_ABBREVIATION, cx)
                    });
                },
            );
            let yaml_input_field: AnyElement = if yaml_enabled {
                let input = Input::new(&state.yaml_length_input)
                    .aria_label("折叠长度限制")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .pb(px(2.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                crate::api::kit::Styled::h(input, px(28.)).into_any_element()
            } else {
                disabled_field(yaml_text.clone(), s)
            };
            let units = yaml_units_label(
                parse_yaml_length(&yaml_text).unwrap_or(DEFAULT_YAML_LENGTH_LIMIT),
            );
            div()
                .id("settings-editor-code-folding-row-yaml-use-abbreviation")
                .test_support()
                .relative()
                .w_full()
                .h(px(28.))
                .child(
                    div()
                        .absolute()
                        .left(px(48.))
                        .right(px(0.))
                        .top(px(0.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(yaml_checkbox)
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(YAML_USE_ABBREVIATION_OPTION.label),
                        )
                        .child(
                            div()
                                .id("settings-editor-code-folding-yaml-length-limit")
                                .test_support()
                                .w(px(64.))
                                .h(px(28.))
                                .child(yaml_input_field),
                        )
                        .child(
                            div()
                                .id("settings-editor-code-folding-yaml-length-units")
                                .test_support()
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(if yaml_enabled {
                                    s.text
                                } else {
                                    s.text_disabled
                                })
                                .whitespace_nowrap()
                                .child(units),
                        ),
                )
                .into_any_element()
        };

        // ---------- 下拉菜单覆盖层（页面根部最后绘制；先遮罩后菜单） ----------
        let mut overlays = Vec::new();
        if open_menu == Some(MENU_ARROWS_MODE) {
            let weak_backdrop = weak.clone();
            overlays.push(
                div()
                    .id("settings-editor-code-folding-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_CONTENT_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ =
                            weak_backdrop.update(cx, |this, cx| this.editor_folding_close_menu(cx));
                    })
                    .into_any_element(),
            );
            let mut menu = div()
                .id("settings-editor-code-folding-arrows-mode-menu")
                .test_support()
                .absolute()
                .left(px(183.))
                .top(px(29.))
                .w(px(143.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (on_hover, item_id, label) in [
                (
                    false,
                    "settings-editor-code-folding-arrows-mode-item-always",
                    "始终",
                ),
                (
                    true,
                    "settings-editor-code-folding-arrows-mode-item-hover",
                    "鼠标悬停时",
                ),
            ] {
                let selected = hover_only == on_hover;
                let weak_pick = weak.clone();
                menu = menu.child(menu_item(
                    item_id,
                    label,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak_pick.update(cx, |this, cx| {
                            this.editor_folding_pick_arrows_mode(on_hover, cx)
                        });
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        }

        let mut page = div()
            .id("settings-editor-code-folding-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(PAGE_WIDTH))
            .pb(px(16.))
            .child(top_row)
            .child(div().w_full().pt(px(6.)).child(bottom_row))
            .child(
                div().w_full().pt(px(28.)).child(
                    div()
                        .id("settings-editor-code-folding-fold-label")
                        .test_support()
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child("默认折叠:"),
                ),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(13.))
                    .child(group_header("general", "常规", s)),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(general_rows),
            )
            .child(div().w_full().pt(px(28.)).child({
                let java_title =
                    super::tr(cx, "settings.editor_folding.java_group_title").to_string();
                let java_group_id = java_title.to_ascii_lowercase();
                group_header(&java_group_id, &java_title, s)
            }))
            .child(
                div()
                    .w_full()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(java_rows),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(28.))
                    .child(group_header("json", "JSON", s)),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(json_rows),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(28.))
                    .child(group_header("markdown", "Markdown", s)),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(markdown_rows),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(28.))
                    .child(group_header("xml", "XML", s)),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(xml_rows),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(28.))
                    .child(group_header("yaml", "YAML", s)),
            )
            .child(div().w_full().pt(px(6.)).flex().flex_col().child(yaml_row));
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
