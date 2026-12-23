//! Smart Keys 语言子页（HTML/CSS、JSON、Markdown、YAML）共享页面模块。
//!
//! 依据本机 IDEA Community OSS 的 `editorSmartKeysConfigurable` 注册与
//! `.scratch/idea-ref/settings/editor.code.smart-keys.*.png` 实时参考；Application 作用域
//! 真实持久化各语言选项，无智能键运行时消费，不伪造其他控件。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

#[derive(Clone, Copy)]
enum Row {
    Check {
        field: &'static str,
        label: &'static str,
        default: bool,
        x: f32,
        y: f32,
    },
    Group {
        title: &'static str,
        y: f32,
    },
    Choice {
        field: &'static str,
        label: &'static str,
        default: &'static str,
        choices: &'static [(&'static str, &'static str)],
        y: f32,
    },
    Radio {
        field: &'static str,
        label: &'static str,
        default: &'static str,
        choices: &'static [(&'static str, &'static str)],
        y: f32,
    },
}

struct SmartSpec {
    page_id: &'static str,
    prefix: &'static str,
    rows: &'static [Row],
}

const YAML_ROWS: &[Row] = &[Row::Check {
    field: "auto_expand_key_sequences_on_paste",
    label: "粘贴时自动展开键序列",
    default: true,
    x: 0.,
    y: 0.,
}];

const JSON_ROWS: &[Row] = &[
    Row::Check {
        field: "insert_missing_comma_on_enter",
        label: "按 Enter 时插入缺失的逗号",
        default: true,
        x: 0.,
        y: 0.,
    },
    Row::Check {
        field: "insert_missing_comma_after_matching_braces_and_quotes",
        label: "在匹配的大括号和引号后面插入缺失的逗号",
        default: true,
        x: 0.,
        y: 29.,
    },
    Row::Check {
        field: "automatically_manage_commas_when_pasting_json_fragments",
        label: "粘贴 JSON 片段时自动管理逗号",
        default: true,
        x: 0.,
        y: 58.,
    },
    Row::Check {
        field: "escape_text_on_paste_in_string_literals",
        label: "在粘贴字符串字面量时转义文本",
        default: true,
        x: 0.,
        y: 87.,
    },
    Row::Check {
        field: "automatically_add_quotes_to_property_names_when_typing_colon",
        label: "键入 ':' 时自动向属性名称中添加引号",
        default: true,
        x: 0.,
        y: 116.,
    },
    Row::Check {
        field: "automatically_add_whitespace_when_typing_colon_after_property_names",
        label: "在属性名称后面键入 ':' 时自动添加空格",
        default: true,
        x: 0.,
        y: 145.,
    },
    Row::Check {
        field: "automatically_move_colon_after_property_name_if_typed_inside_quotes",
        label: "如果在引号内键入，则自动将 ':' 移至属性名称后面",
        default: false,
        x: 0.,
        y: 174.,
    },
    Row::Check {
        field: "automatically_move_comma_after_property_value_or_array_element_if_inside_quotes",
        label: "如果是在引号中，则自动将逗号移至属性值或数组元素后面",
        default: false,
        x: 0.,
        y: 203.,
    },
];

const HTML_ROWS: &[Row] = &[
    Row::Group {
        title: "XML/HTML",
        y: 0.,
    },
    Row::Check {
        field: "insert_closing_tag_on_tag_completion",
        label: "在标记完成时插入结束标记",
        default: true,
        x: 24.,
        y: 29.,
    },
    Row::Check {
        field: "insert_required_attributes_on_tag_completion",
        label: "在标记补全时插入必需特性",
        default: true,
        x: 24.,
        y: 58.,
    },
    Row::Check {
        field: "insert_required_subtags_on_tag_completion",
        label: "在标记完成时插入必需子标记",
        default: true,
        x: 24.,
        y: 87.,
    },
    Row::Check {
        field: "start_attribute_on_tag_completion",
        label: "标记补全时起始特性",
        default: true,
        x: 24.,
        y: 116.,
    },
    Row::Check {
        field: "add_quotes_for_attribute_value_on_typing_equal_and_attribute_completion",
        label: "在输入 '=' 和特性补全时为特性值添加引号",
        default: true,
        x: 24.,
        y: 145.,
    },
    Row::Check {
        field: "auto_close_tag_on_typing_less",
        label: "输入 '</' 时自动关闭标记",
        default: true,
        x: 24.,
        y: 174.,
    },
    Row::Check {
        field: "simultaneous_tags_editing",
        label: "同时 '<tag></tag>' 编辑",
        default: true,
        x: 24.,
        y: 203.,
    },
    Row::Group {
        title: "CSS",
        y: 246.,
    },
    Row::Check {
        field: "select_whole_css_identifiers_on_double_click",
        label: "双击时选择整个 CSS 标识符",
        default: true,
        x: 24.,
        y: 275.,
    },
];

const MARKDOWN_ROWS: &[Row] = &[
    Row::Group {
        title: "表", y: 0.
    },
    Row::Check {
        field: "reformat_table_when_typing",
        label: "输入时重新设置表格式",
        default: false,
        x: 24.,
        y: 29.,
    },
    Row::Check {
        field: "insert_html_line_break_inside_tables",
        label: "在表单元中插入 HTML 换行符('<br/>')而不是新行",
        default: true,
        x: 24.,
        y: 58.,
    },
    Row::Check {
        field: "insert_new_table_row_on_shift_enter",
        label: "使用 Shift+Enter 插入新表行",
        default: true,
        x: 24.,
        y: 87.,
    },
    Row::Check {
        field: "use_table_cell_navigation",
        label: "使用 Tab/Shift+Tab 导航表单元",
        default: true,
        x: 24.,
        y: 116.,
    },
    Row::Group {
        title: "列表",
        y: 159.,
    },
    Row::Check {
        field: "adjust_list_indentation",
        label: "输入时调整缩进",
        default: true,
        x: 24.,
        y: 188.,
    },
    Row::Check {
        field: "smart_enter_and_backspace",
        label: "使用智能输入和退格",
        default: true,
        x: 24.,
        y: 217.,
    },
    Row::Check {
        field: "renumber_list_when_typing",
        label: "输入时对列表重新编号",
        default: false,
        x: 24.,
        y: 246.,
    },
    Row::Choice {
        field: "list_numbering",
        label: "列表编号:",
        default: "sequential",
        choices: &[
            ("sequential", "按顺序"),
            ("all_ones", "使用 '1.'"),
            ("previous", "使用之前的数字"),
        ],
        y: 275.,
    },
    Row::Group {
        title: "其他",
        y: 323.,
    },
    Row::Check {
        field: "insert_links_on_drag_and_drop",
        label: "拖放时插入指向图像或文件的链接",
        default: true,
        x: 24.,
        y: 352.,
    },
    Row::Radio {
        field: "emphasis_style",
        label: "强调样式",
        default: "asterisks",
        choices: &[
            ("asterisks", "星号: *斜体*，**粗体**"),
            ("underscores", "下划线: _斜体_，__粗体__"),
        ],
        y: 381.,
    },
];

const SPECS: [SmartSpec; 4] = [
    SmartSpec {
        page_id: "editor.code.smart-keys.yaml",
        prefix: keyide_platform::product_settings_key_prefix!("editor.code.smart-keys.yaml"),
        rows: YAML_ROWS,
    },
    SmartSpec {
        page_id: "editor.code.smart-keys.json",
        prefix: keyide_platform::product_settings_key_prefix!("editor.code.smart-keys.json"),
        rows: JSON_ROWS,
    },
    SmartSpec {
        page_id: "editor.code.smart-keys.markdown",
        prefix: keyide_platform::product_settings_key_prefix!("editor.code.smart-keys.markdown"),
        rows: MARKDOWN_ROWS,
    },
    SmartSpec {
        page_id: "editor.code.smart-keys.html-css",
        prefix: keyide_platform::product_settings_key_prefix!("editor.code.smart-keys.html-css"),
        rows: HTML_ROWS,
    },
];

fn spec_for(page_id: &str) -> &'static SmartSpec {
    SPECS
        .iter()
        .find(|spec| spec.page_id == page_id)
        .unwrap_or(&SPECS[0])
}

fn keys_for(spec: &SmartSpec) -> RawKeySet {
    let mut keys = RawKeySet::new(spec.prefix);
    for row in spec.rows {
        match row {
            Row::Check { field, default, .. } => {
                keys = keys.bool(field, SettingScope::Application, *default);
            }
            Row::Choice {
                field,
                default,
                choices,
                ..
            }
            | Row::Radio {
                field,
                default,
                choices,
                ..
            } => {
                let choices = *choices;
                keys = keys.value(
                    field,
                    SettingScope::Application,
                    Value::String((*default).to_string()),
                    move |value| match value.as_str() {
                        Some(text) if choices.iter().any(|(allowed, _)| *allowed == text) => Ok(()),
                        Some(text) => Err(format!("无效的取值: {text}")),
                        None => Err("需要字符串".to_string()),
                    },
                );
            }
            Row::Group { .. } => {}
        }
    }
    keys
}

struct InnerState {
    settings: Option<SettingsService>,
    values: BTreeMap<&'static str, Value>,
    baseline: BTreeMap<&'static str, Value>,
    open_choice: Option<&'static str>,
}

impl InnerState {
    fn load(&mut self, spec: &SmartSpec) {
        let loaded = keys_for(spec).load_all(self.settings.as_ref());
        let mut values = BTreeMap::new();
        for row in spec.rows {
            match row {
                Row::Check { field, default, .. } => {
                    let value = loaded
                        .get(*field)
                        .and_then(Value::as_bool)
                        .map(Value::Bool)
                        .unwrap_or_else(|| Value::Bool(*default));
                    values.insert(*field, value);
                }
                Row::Choice { field, default, .. } | Row::Radio { field, default, .. } => {
                    let value = loaded
                        .get(*field)
                        .and_then(Value::as_str)
                        .map(|text| Value::String(text.to_string()))
                        .unwrap_or_else(|| Value::String((*default).to_string()));
                    values.insert(*field, value);
                }
                Row::Group { .. } => {}
            }
        }
        self.values = values.clone();
        self.baseline = values;
        self.open_choice = None;
    }

    fn is_dirty(&self) -> bool {
        self.values != self.baseline
    }

    fn updates(&self, spec: &SmartSpec) -> Vec<(String, SettingScope, Value)> {
        let keys = keys_for(spec);
        let mut updates = Vec::new();
        for definition in keys.specs() {
            let field = definition.field.as_str();
            let Some(current) = self.values.get(field) else {
                continue;
            };
            if self.baseline.get(field) != Some(current) {
                updates.push((definition.key.clone(), definition.scope, current.clone()));
            }
        }
        updates
    }
}

pub(super) struct SmartKeysPageModule {
    spec: &'static SmartSpec,
    state: Rc<RefCell<InnerState>>,
}

pub(super) fn init_page(
    _window: &mut Window,
    _cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
    page_id: &'static str,
) -> SmartKeysPageModule {
    let spec = spec_for(page_id);
    let _ = keys_for(spec).register(init.settings.as_ref());
    let state = Rc::new(RefCell::new(InnerState {
        settings: init.settings,
        values: BTreeMap::new(),
        baseline: BTreeMap::new(),
        open_choice: None,
    }));
    state.borrow_mut().load(spec);
    SmartKeysPageModule { spec, state }
}

impl SettingsPageModule<SettingsPagesHost> for SmartKeysPageModule {
    fn page_id(&self) -> &'static str {
        self.spec.page_id
    }

    fn factory_key(&self) -> &'static str {
        self.spec.page_id
    }

    fn key_prefix(&self) -> &'static str {
        self.spec.prefix
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        self.state.borrow().updates(self.spec)
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {
        let mut s = self.state.borrow_mut();
        s.baseline = s.values.clone();
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        _window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.borrow_mut().load(self.spec);
        cx.notify();
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let (values, open_choice) = {
            let s = self.state.borrow();
            (s.values.clone(), s.open_choice)
        };
        let root_id = format!("settings-{}-page", self.spec.page_id.replace('.', "-"));
        let mut page = div()
            .id(root_id)
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.));
        for row in self.spec.rows {
            match row {
                Row::Group { title, y } => {
                    let line_x = 13. * title.chars().count() as f32 + 8.;
                    page = page.child(
                        div()
                            .id(format!("settings-smartkeys-group-{}", title))
                            .aria_label(*title)
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(*y))
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(style.text)
                            .child(*title),
                    );
                    page = page.child(
                        div()
                            .absolute()
                            .left(px(line_x))
                            .top(px(y + 9.))
                            .right(px(0.))
                            .h(px(1.))
                            .bg(style.menu_border),
                    );
                }
                Row::Check {
                    field, label, x, y, ..
                } => {
                    let checked = values.get(field).and_then(Value::as_bool).unwrap_or(false);
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let field = *field;
                    page = page.child(widgets::checkbox_row(
                        format!("settings-smartkeys-{field}"),
                        *label,
                        *x,
                        *y,
                        checked,
                        true,
                        style,
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let mut s = state.borrow_mut();
                            s.values.insert(field, Value::Bool(!checked));
                            drop(s);
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        },
                    ));
                }
                Row::Choice {
                    field,
                    label,
                    choices,
                    y,
                    ..
                } => {
                    let current = values.get(field).and_then(Value::as_str).unwrap_or("");
                    let current_label = choices
                        .iter()
                        .find(|(value, _)| *value == current)
                        .map(|(_, label)| *label)
                        .unwrap_or("");
                    let state = Rc::clone(&self.state);
                    let weak_combo = weak.clone();
                    let field = *field;
                    page = page
                        .child(
                            div()
                                .absolute()
                                .left(px(24.))
                                .top(px(*y))
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .text_size(px(13.))
                                .text_color(style.text)
                                .child(*label),
                        )
                        .child(
                            div()
                                .id(format!("settings-smartkeys-{field}"))
                                .aria_label(current_label)
                                .test_support()
                                .absolute()
                                .left(px(160.))
                                .top(px(*y))
                                .w(px(138.))
                                .h(px(28.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(style.input_border)
                                .bg(style.menu_bg)
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(px(8.))
                                .cursor_pointer()
                                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    let mut s = state.borrow_mut();
                                    s.open_choice = if s.open_choice == Some(field) {
                                        None
                                    } else {
                                        Some(field)
                                    };
                                    drop(s);
                                    let _ = weak_combo.update(cx, |_, cx| cx.notify());
                                })
                                .text_size(px(13.))
                                .text_color(style.text)
                                .child(current_label)
                                .child(div().text_size(px(11.)).child("▾")),
                        );
                    if open_choice == Some(field) {
                        for (i, (value, opt_label)) in choices.iter().enumerate() {
                            let state = Rc::clone(&self.state);
                            let weak = weak.clone();
                            let value = *value;
                            page = page.child(
                                div()
                                    .id(format!("settings-smartkeys-{field}-option-{value}"))
                                    .aria_label(*opt_label)
                                    .test_support()
                                    .absolute()
                                    .left(px(160.))
                                    .top(px(y + 28. + 24. * i as f32))
                                    .w(px(138.))
                                    .h(px(24.))
                                    .flex()
                                    .items_center()
                                    .pl(px(8.))
                                    .rounded(px(3.))
                                    .bg(style.menu_bg)
                                    .border_1()
                                    .border_color(style.menu_border)
                                    .cursor_pointer()
                                    .hover(|hover| hover.bg(style.row_hover_bg))
                                    .on_click(
                                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                            let mut s = state.borrow_mut();
                                            s.values
                                                .insert(field, Value::String(value.to_string()));
                                            s.open_choice = None;
                                            drop(s);
                                            let _ = weak.update(cx, |_, cx| cx.notify());
                                        },
                                    )
                                    .text_size(px(13.))
                                    .text_color(style.text)
                                    .child(*opt_label),
                            );
                        }
                    }
                }
                Row::Radio {
                    field,
                    label,
                    choices,
                    y,
                    ..
                } => {
                    let current = values.get(field).and_then(Value::as_str).unwrap_or("");
                    page = page.child(
                        div()
                            .absolute()
                            .left(px(24.))
                            .top(px(*y))
                            .text_size(px(13.))
                            .text_color(style.text)
                            .child(*label),
                    );
                    for (i, (value, opt_label)) in choices.iter().enumerate() {
                        let selected = current == *value;
                        let state = Rc::clone(&self.state);
                        let weak_row = weak.clone();
                        let weak_radio = weak.clone();
                        let field = *field;
                        let value = *value;
                        page = page.child(
                            div()
                                .id(format!("settings-smartkeys-{field}-{value}"))
                                .test_support()
                                .absolute()
                                .left(px(48.))
                                .top(px(y + 29. + 29. * i as f32))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    let mut s = state.borrow_mut();
                                    s.values.insert(field, Value::String(value.to_string()));
                                    drop(s);
                                    let _ = weak_row.update(cx, |_, cx| cx.notify());
                                })
                                .child(controls::radio_button(
                                    format!("settings-smartkeys-{field}-radio-{value}"),
                                    selected,
                                    true,
                                    style,
                                    {
                                        let state = Rc::clone(&self.state);
                                        let weak_radio = weak_radio.clone();
                                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                            let mut s = state.borrow_mut();
                                            s.values
                                                .insert(field, Value::String(value.to_string()));
                                            drop(s);
                                            let _ = weak_radio.update(cx, |_, cx| cx.notify());
                                        }
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(style.text)
                                        .child(*opt_label),
                                ),
                        );
                    }
                }
            }
        }
        page.into_any_element()
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let s = self.state.borrow();
        s.values.get(field).map(|value| match value {
            Value::Bool(flag) => flag.to_string(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    }
}
