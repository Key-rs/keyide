//! 设置窗口「可访问性」页（逐页像素对齐，IDEA Community 2026.3 `AccessibilityConfigurable`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/accessibility.png`（884×692，Islands Dark）：
//! 分组标题线起点 y94（Vision）/ y264（Screen Reader Mode）/ y434（Sound Signals）；控件列
//! x296（缩进 24），子项 x320（缩进 48），扬声器预览按钮列 x530；缩放组合框 (339,114) 86×28，
//! 公告模式组合框 (477,365) 230×28 禁用态；复选组三态；全部声音信号（Events/Code highlighting/
//! Diff view/Editor gutter/Editor code folding）默认关闭。选项语义/默认值来自
//! `AccessibilityConfigurable.kt`、`SoundSignalsSettingsGroup.kt`、`UISettingsState.kt`。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls::{self, CheckState};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use crate::settings::ui::page_module::SettingsPageModule;
use crate::settings::ui::tree::TreeNode;

use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPagesHost};

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("accessibility");

const IDE_BUNDLE: &str = "messages.IdeBundle";

fn idea_text(cx: &App, bundle: &str, key: &str, fallback: &str) -> SharedString {
    let text = super::tr_bundle(cx, bundle, key);
    if text.as_ref() == key {
        fallback.into()
    } else {
        text
    }
}

fn signal_text(cx: &App, key: &str, fallback: &str) -> SharedString {
    let (bundle, message_key) = match key {
        "sound_breakpoint_hit" => ("messages.XDebuggerBundle", "sound.signal.breakpoint.hit"),
        "sound_build_finished" => (IDE_BUNDLE, "sound.signal.build.finished"),
        "sound_test_results" => (IDE_BUNDLE, "sound.signal.test.results"),
        "sound_code_error_line" => (IDE_BUNDLE, "sound.signal.error.line"),
        "sound_code_error_caret" => (IDE_BUNDLE, "sound.signal.error.caret"),
        "sound_code_warning_line" => (IDE_BUNDLE, "sound.signal.warning.line"),
        "sound_code_warning_caret" => (IDE_BUNDLE, "sound.signal.warning.caret"),
        "sound_diff_line_added" => ("messages.DiffBundle", "sound.signal.diff.line.inserted"),
        "sound_diff_line_removed" => ("messages.DiffBundle", "sound.signal.diff.line.deleted"),
        "sound_diff_line_changed" => ("messages.DiffBundle", "sound.signal.diff.line.modified"),
        "sound_diff_conflict" => ("messages.DiffBundle", "sound.signal.diff.line.conflict"),
        "sound_gutter_breakpoint_line" => {
            ("messages.XDebuggerBundle", "sound.signal.breakpoint.line")
        }
        "sound_gutter_line_added" => ("messages.VcsBundle", "sound.signal.vcs.gutter.inserted"),
        "sound_gutter_line_removed" => ("messages.VcsBundle", "sound.signal.vcs.gutter.deleted"),
        "sound_gutter_line_changed" => ("messages.VcsBundle", "sound.signal.vcs.gutter.modified"),
        "sound_folding_line" => (IDE_BUNDLE, "sound.signal.folded.line"),
        "sound_folding_caret" => (IDE_BUNDLE, "sound.signal.folded.caret"),
        "sound_status_bar_progress" => (IDE_BUNDLE, "sound.signal.progress"),
        _ => return fallback.into(),
    };
    idea_text(cx, bundle, message_key, fallback)
}

fn group_text(cx: &App, key: &str, fallback: &str) -> SharedString {
    let message_key = match key {
        "sound_code_highlighting" => "sound.signal.group.code.highlighting",
        "sound_diff_view" => "sound.signal.group.diff",
        "sound_editor_gutter" => "sound.signal.group.editor.gutter",
        "sound_editor_code_folding" => "sound.signal.group.folding",
        _ => return fallback.into(),
    };
    let bundle = if key == "sound_diff_view" {
        "messages.DiffBundle"
    } else {
        IDE_BUNDLE
    };
    idea_text(cx, bundle, message_key, fallback)
}

const ZOOM_OPTIONS: [&str; 10] = [
    "50%", "75%", "100%", "125%", "150%", "175%", "200%", "250%", "300%", "400%",
];
const ANNOUNCE_MODES: [(&str, &str, &str); 2] = [
    (
        "AFTER_CURRENT_OUTPUT",
        "notifications.configurable.announcing.value.not.interrupting",
        "当前输出完成后",
    ),
    (
        "INTERRUPT_CURRENT_OUTPUT",
        "notifications.configurable.announcing.value.interrupting",
        "中断当前输出",
    ),
];

struct SoundSignal {
    key: &'static str,
    title: &'static str,
}

struct SoundGroup {
    key: &'static str,
    title: &'static str,
    children: &'static [SoundSignal],
}

const EVENTS_CHILDREN: &[SoundSignal] = &[
    SoundSignal {
        key: "sound_breakpoint_hit",
        title: "断点提示",
    },
    SoundSignal {
        key: "sound_build_finished",
        title: "构建已完成",
    },
    SoundSignal {
        key: "sound_test_results",
        title: "测试结果",
    },
];
const CODE_CHILDREN: &[SoundSignal] = &[
    SoundSignal {
        key: "sound_code_error_line",
        title: "当前行上的错误",
    },
    SoundSignal {
        key: "sound_code_error_caret",
        title: "文本光标下的错误",
    },
    SoundSignal {
        key: "sound_code_warning_line",
        title: "当前行上的警告",
    },
    SoundSignal {
        key: "sound_code_warning_caret",
        title: "文本光标下的警告",
    },
];
const DIFF_CHILDREN: &[SoundSignal] = &[
    SoundSignal {
        key: "sound_diff_line_added",
        title: "添加了行",
    },
    SoundSignal {
        key: "sound_diff_line_removed",
        title: "上方删除了行",
    },
    SoundSignal {
        key: "sound_diff_line_changed",
        title: "更改了行",
    },
    SoundSignal {
        key: "sound_diff_conflict",
        title: "冲突",
    },
];
const GUTTER_CHILDREN: &[SoundSignal] = &[
    SoundSignal {
        key: "sound_gutter_breakpoint_line",
        title: "当前行上的断点",
    },
    SoundSignal {
        key: "sound_gutter_line_added",
        title: "添加了行",
    },
    SoundSignal {
        key: "sound_gutter_line_removed",
        title: "上方删除了行",
    },
    SoundSignal {
        key: "sound_gutter_line_changed",
        title: "更改了行",
    },
];
const FOLDING_CHILDREN: &[SoundSignal] = &[
    SoundSignal {
        key: "sound_folding_line",
        title: "当前行上的折叠代码",
    },
    SoundSignal {
        key: "sound_folding_caret",
        title: "文本光标下的折叠代码",
    },
];

const SOUND_GROUPS: &[SoundGroup] = &[
    SoundGroup {
        key: "sound_code_highlighting",
        title: "代码高亮显示",
        children: CODE_CHILDREN,
    },
    SoundGroup {
        key: "sound_diff_view",
        title: "差异视图",
        children: DIFF_CHILDREN,
    },
    SoundGroup {
        key: "sound_editor_gutter",
        title: "编辑器装订区域",
        children: GUTTER_CHILDREN,
    },
    SoundGroup {
        key: "sound_editor_code_folding",
        title: "编辑器代码折叠",
        children: FOLDING_CHILDREN,
    },
];

fn raw_keys() -> RawKeySet {
    let scope = SettingScope::Application;
    let mut keys = RawKeySet::new(PREFIX)
        .string("zoom", scope, "100%")
        .bool("contrast_scrollbars", scope, false)
        .bool("color_blindness", scope, false)
        .bool("support_screen_readers", scope, false)
        .bool("announce_notifications", scope, true)
        .string("announce_mode", scope, "AFTER_CURRENT_OUTPUT")
        .bool("sound_status_bar_progress", scope, false);
    for signal in EVENTS_CHILDREN {
        keys = keys.bool(signal.key, scope, false);
    }
    for group in SOUND_GROUPS {
        keys = keys.bool(group.key, scope, false);
        for signal in group.children {
            keys = keys.bool(signal.key, scope, false);
        }
    }
    keys
}

struct AccessibilityState {
    current: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    open_combo: Option<&'static str>,
}

impl AccessibilityState {
    fn new(values: BTreeMap<String, Value>) -> Self {
        Self {
            current: values.clone(),
            baseline: values,
            open_combo: None,
        }
    }

    fn bool_of(&self, key: &str) -> bool {
        self.current
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn text_of(&self, key: &str) -> &str {
        self.current.get(key).and_then(Value::as_str).unwrap_or("")
    }

    fn toggle(&mut self, key: &str) {
        let next = !self.bool_of(key);
        self.current.insert(key.to_string(), Value::Bool(next));
    }

    fn toggle_group(&mut self, children: &[SoundSignal]) {
        let next = !children.iter().all(|child| self.bool_of(child.key));
        for child in children {
            self.current
                .insert(child.key.to_string(), Value::Bool(next));
        }
    }

    fn toggle_combo(&mut self, combo: &'static str) {
        self.open_combo = (self.open_combo != Some(combo)).then_some(combo);
    }

    fn pick(&mut self, combo: &str, value: String) {
        self.open_combo = None;
        self.current.insert(combo.to_string(), Value::String(value));
    }

    fn group_state(&self, children: &[SoundSignal]) -> CheckState {
        let on = children
            .iter()
            .filter(|child| self.bool_of(child.key))
            .count();
        if on == 0 {
            CheckState::Off
        } else if on == children.len() {
            CheckState::On
        } else {
            CheckState::Partial
        }
    }
}

pub(super) struct AccessibilityPageModule {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    state: Rc<RefCell<AccessibilityState>>,
}

pub(super) fn init_page(init: PageInitContext) -> AccessibilityPageModule {
    let keys = raw_keys();
    let _ = keys.register(init.settings.as_ref());
    let values = keys.load_all(init.settings.as_ref());
    AccessibilityPageModule {
        keys,
        settings: init.settings,
        state: Rc::new(RefCell::new(AccessibilityState::new(values))),
    }
}

impl AccessibilityPageModule {
    fn on_change(
        &self,
        cx: &Context<SettingsPagesHost>,
        edit: impl Fn(&mut AccessibilityState) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        move |_, _, cx| {
            edit(&mut state.borrow_mut());
            let _ = weak.update(cx, |_, cx| cx.notify());
        }
    }

    fn on_pick(
        &self,
        cx: &Context<SettingsPagesHost>,
        combo: &'static str,
    ) -> impl Fn(&ClickEvent, String, &mut Window, &mut App) + Clone + 'static {
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        move |_, value, _, cx| {
            state.borrow_mut().pick(combo, value);
            let _ = weak.update(cx, |_, cx| cx.notify());
        }
    }
}

impl SettingsPageModule<SettingsPagesHost> for AccessibilityPageModule {
    fn page_id(&self) -> &'static str {
        "accessibility"
    }

    fn factory_key(&self) -> &'static str {
        self.page_id()
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn owns_key(&self, key: &str) -> bool {
        self.keys.specs().any(|spec| spec.key == key)
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, _cx: &App) -> bool {
        let state = self.state.borrow();
        state.current != state.baseline
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        let state = self.state.borrow();
        self.keys.build_updates(&state.current, &state.baseline)
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {
        let mut state = self.state.borrow_mut();
        state.baseline = state.current.clone();
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        _window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        let values = self.keys.load_all(self.settings.as_ref());
        *self.state.borrow_mut() = AccessibilityState::new(values);
        cx.notify();
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        match self.state.borrow().current.get(field)? {
            Value::String(value) => Some(value.clone()),
            Value::Bool(value) => Some(value.to_string()),
            _ => None,
        }
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        _node: &TreeNode,
        s: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let state = self.state.borrow();
        let zoom = state.text_of("zoom");
        let contrast = state.bool_of("contrast_scrollbars");
        let color_blindness = state.bool_of("color_blindness");
        let support = state.bool_of("support_screen_readers");
        let announce = state.bool_of("announce_notifications");
        let announce_mode = state.text_of("announce_mode");

        // ---------- Vision ----------
        let header1 = controls::section_header(
            idea_text(cx, IDE_BUNDLE, "accessibility.group.vision", "视觉"),
            s,
        );

        let zoom_combo = {
            let items: Vec<(String, String, bool, String)> = ZOOM_OPTIONS
                .iter()
                .map(|value| {
                    (
                        format!("settings-accessibility-zoom-{}", slug(value)),
                        (*value).to_string(),
                        zoom == *value,
                        (*value).to_string(),
                    )
                })
                .collect();
            div()
                .relative()
                .child(controls::split_combo_box(
                    "settings-accessibility-zoom-combo",
                    zoom,
                    86.,
                    true,
                    s,
                    self.on_change(cx, |state| state.toggle_combo("zoom")),
                ))
                .when(state.open_combo == Some("zoom"), |this| {
                    this.child(combo_dropdown(s, 86., items, self.on_pick(cx, "zoom")))
                })
        };
        let zoom_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(24.))
            .child(div().w(px(37.)).flex_none().child(controls::label(
                idea_text(cx, IDE_BUNDLE, "combobox.ide.scale.percent", "缩放:"),
                s,
            )))
            .child(div().w(px(6.)).flex_none())
            .child(zoom_combo)
            .child(div().w(px(12.)).flex_none())
            .child(controls::secondary_text(
                "settings-accessibility-zoom-comment",
                super::tr_bundle_format(
                    cx,
                    IDE_BUNDLE,
                    "combobox.ide.scale.comment.format",
                    &[
                        ("0", "Alt+Shift+="),
                        ("1", "Alt+Shift+-"),
                        ("2", "Alt+Shift+0"),
                    ],
                ),
                s,
            ))
            .when(zoom != "100%", |this| {
                this.child(div().w(px(12.)).flex_none()).child(
                    div()
                        .id("settings-accessibility-zoom-reset")
                        .aria_label(idea_text(
                            cx,
                            IDE_BUNDLE,
                            "ide.scale.reset.link",
                            "重置为默认",
                        ))
                        .test_support()
                        .text_size(px(12.))
                        .text_color(s.link)
                        .cursor_pointer()
                        .on_click(self.on_change(cx, |state| {
                            state.pick("zoom", "100%".to_string());
                        }))
                        .child(idea_text(
                            cx,
                            IDE_BUNDLE,
                            "ide.scale.reset.link",
                            "重置为默认",
                        )),
                )
            });

        let contrast_row = div().pl(px(24.)).child(controls::checkbox_row(
            "settings-accessibility-contrast-scrollbars",
            idea_text(
                cx,
                IDE_BUNDLE,
                "checkbox.accessibility.contrast.scrollbars",
                "使用对比度滚动条",
            ),
            contrast,
            true,
            s,
            self.on_change(cx, |state| state.toggle("contrast_scrollbars")),
        ));

        let color_blindness_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-accessibility-color-blindness",
                color_blindness,
                true,
                s,
                self.on_change(cx, |state| state.toggle("color_blindness")),
            ))
            .child(controls::label(
                idea_text(
                    cx,
                    "messages.UIBundle",
                    "color.blindness.checkbox.text",
                    "针对红-绿色觉缺陷调整颜色",
                ),
                s,
            ))
            .child(div().w(px(8.)).flex_none())
            .child(
                div()
                    .id("settings-accessibility-how-it-works")
                    .aria_label(idea_text(
                        cx,
                        "messages.UIBundle",
                        "color.blindness.link.to.help",
                        "运作方式",
                    ))
                    .test_support()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.link)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.view_message(
                            super::tr(cx, "keyide.accessibility.color-blindness.help").as_ref(),
                            cx,
                        )
                    }))
                    .child(format!(
                        "{} ↗",
                        idea_text(
                            cx,
                            "messages.UIBundle",
                            "color.blindness.link.to.help",
                            "运作方式"
                        )
                    )),
            );
        let color_blindness_comment =
            div()
                .pl(px(48.))
                .pt(px(9.))
                .h(px(24.))
                .child(controls::secondary_text(
                    "settings-accessibility-color-blindness-comment",
                    idea_text(
                        cx,
                        "messages.UIBundle",
                        "color.blindness.checkbox.comment",
                        "需要重启。针对红色盲和绿色盲。",
                    ),
                    s,
                ));

        // ---------- Screen Reader Mode ----------
        let header2 = controls::section_header(
            idea_text(
                cx,
                IDE_BUNDLE,
                "accessibility.group.screen.reader.mode",
                "屏幕阅读器模式",
            ),
            s,
        );
        let support_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-accessibility-support-screen-readers",
                support,
                true,
                s,
                self.on_change(cx, |state| state.toggle("support_screen_readers")),
            ))
            .child(controls::label(
                idea_text(
                    cx,
                    IDE_BUNDLE,
                    "checkbox.support.screen.readers",
                    "支持屏幕阅读器",
                ),
                s,
            ))
            .child(div().w(px(8.)).flex_none())
            .child(controls::secondary_text(
                "settings-accessibility-support-screen-readers-restart",
                idea_text(
                    cx,
                    IDE_BUNDLE,
                    "ide.restart.required.comment",
                    "需要重新启动",
                ),
                s,
            ));
        let support_comment =
            div()
                .pl(px(48.))
                .pt(px(9.))
                .h(px(24.))
                .child(controls::secondary_text(
                    "settings-accessibility-support-screen-readers-comment",
                    idea_text(
                        cx,
                        IDE_BUNDLE,
                        "support.screen.readers.comment",
                        "禁用鼠标悬停工具提示。启用声音信号。",
                    ),
                    s,
                ));
        let announce_label_color = if support { s.text } else { s.text_disabled };
        let announce_row = div()
            .pl(px(48.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-accessibility-announce-notifications",
                announce,
                support,
                s,
                self.on_change(cx, |state| state.toggle("announce_notifications")),
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(announce_label_color)
                    .whitespace_nowrap()
                    .child(idea_text(
                        cx,
                        IDE_BUNDLE,
                        "notifications.configurable.announcing.checkbox",
                        "使用屏幕阅读器播报通知",
                    )),
            );
        let announce_enabled = support && announce;
        let mode_items: Vec<(String, String, bool, String)> = ANNOUNCE_MODES
            .iter()
            .map(|(key, message_key, fallback)| {
                (
                    format!("settings-accessibility-announce-mode-{}", slug(key)),
                    idea_text(cx, IDE_BUNDLE, message_key, fallback).to_string(),
                    announce_mode == *key,
                    (*key).to_string(),
                )
            })
            .collect();
        let mode_label = ANNOUNCE_MODES
            .iter()
            .find(|(key, _, _)| *key == announce_mode)
            .map(|(_, message_key, fallback)| {
                idea_text(cx, IDE_BUNDLE, message_key, fallback).to_string()
            })
            .unwrap_or_else(|| "当前输出完成后".to_string());
        let mode_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-accessibility-announce-mode-combo",
                mode_label,
                None,
                230.,
                announce_enabled,
                s,
                self.on_change(cx, |state| state.toggle_combo("announce_mode")),
            ))
            .when(
                state.open_combo == Some("announce_mode") && announce_enabled,
                |this| {
                    this.child(combo_dropdown(
                        s,
                        230.,
                        mode_items,
                        self.on_pick(cx, "announce_mode"),
                    ))
                },
            );
        let mode_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(72.))
            .child(
                div()
                    .w(px(126.))
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if announce_enabled {
                        s.text_secondary
                    } else {
                        s.text_disabled
                    })
                    .child(idea_text(
                        cx,
                        IDE_BUNDLE,
                        "notifications.configurable.announcing.title",
                        "公告模式:",
                    )),
            )
            .child(div().w(px(7.)).flex_none())
            .child(mode_combo);

        // ---------- Sound Signals ----------
        let header3 = controls::section_header(
            idea_text(cx, IDE_BUNDLE, "sound.signals.group.title", "声音信号"),
            s,
        );
        let signal_row = |id: SharedString,
                          key: &'static str,
                          label: &'static str,
                          checked: bool,
                          top_level: bool| {
            let label = signal_text(cx, key, label);
            let label_width = if top_level { 210. } else { 186. };
            div()
                .flex()
                .items_center()
                .child(div().w(px(16.)).flex_none().child(controls::checkbox_box(
                    id,
                    checked,
                    true,
                    s,
                    self.on_change(cx, move |state| state.toggle(key)),
                )))
                .child(div().w(px(8.)).flex_none())
                .child(
                    div()
                        .w(px(label_width))
                        .flex_none()
                        .child(controls::label(label.clone(), s)),
                )
                .child(speaker_preview_button(key, label.clone(), s, cx))
        };
        let group_row = |id: SharedString, group: &'static SoundGroup, top_level: bool| {
            let state_value = state.group_state(group.children);
            let label_width = if top_level { 210. } else { 186. };
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .w(px(16.))
                        .flex_none()
                        .child(controls::checkbox_box_state(
                            id,
                            state_value,
                            true,
                            s,
                            self.on_change(cx, move |state| state.toggle_group(group.children)),
                        )),
                )
                .child(div().w(px(8.)).flex_none())
                .child(
                    div()
                        .w(px(label_width))
                        .flex_none()
                        .child(controls::label(group_text(cx, group.key, group.title), s)),
                )
        };
        let events_children = div()
            .pl(px(24.))
            .pt(px(13.))
            .flex()
            .flex_col()
            .gap(px(13.))
            .children(EVENTS_CHILDREN.iter().map(|child| {
                signal_row(
                    SharedString::from(format!("settings-accessibility-{}", child.key)),
                    child.key,
                    child.title,
                    state.bool_of(child.key),
                    false,
                )
            }));
        // Events 行是三态组复选框（点击联动全部事件子信号）。
        let events_group_row = {
            let state_value = state.group_state(EVENTS_CHILDREN);
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .w(px(16.))
                        .flex_none()
                        .child(controls::checkbox_box_state(
                            "settings-accessibility-sound-events-group",
                            state_value,
                            true,
                            s,
                            self.on_change(cx, |state| state.toggle_group(EVENTS_CHILDREN)),
                        )),
                )
                .child(div().w(px(8.)).flex_none())
                .child(controls::label(
                    idea_text(cx, IDE_BUNDLE, "sound.signal.group.events", "事件"),
                    s,
                ))
        };

        let status_row = signal_row(
            "settings-accessibility-sound-status-bar-progress".into(),
            "sound_status_bar_progress",
            "状态栏进度",
            state.bool_of("sound_status_bar_progress"),
            true,
        );

        let sound_groups = div()
            .pl(px(24.))
            .pt(px(9.))
            .flex()
            .flex_col()
            .child(events_group_row)
            .child(events_children)
            .child(div().pt(px(21.)).child(status_row))
            .children(SOUND_GROUPS.iter().map(|group| {
                let id = SharedString::from(format!("settings-accessibility-{}-group", group.key));
                div()
                    .pt(px(21.))
                    .flex()
                    .flex_col()
                    .child(group_row(id, group, true))
                    .child(
                        div()
                            .pl(px(24.))
                            .pt(px(13.))
                            .flex()
                            .flex_col()
                            .gap(px(13.))
                            .children(group.children.iter().map(|child| {
                                signal_row(
                                    SharedString::from(format!(
                                        "settings-accessibility-{}",
                                        child.key
                                    )),
                                    child.key,
                                    child.title,
                                    state.bool_of(child.key),
                                    false,
                                )
                            })),
                    )
            }));

        div()
            .id("settings-accessibility-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(582.))
            .mt(px(-1.))
            .pb(px(0.))
            .child(header1)
            .child(div().pt(px(9.)).child(zoom_row))
            .child(div().pt(px(12.)).child(contrast_row))
            .child(div().pt(px(13.)).child(color_blindness_row))
            .child(color_blindness_comment)
            .child(div().pt(px(31.)).child(header2))
            .child(div().pt(px(9.)).child(support_row))
            .child(support_comment)
            .child(div().pt(px(12.)).child(announce_row))
            .child(div().pt(px(13.)).child(mode_row))
            .child(div().pt(px(31.)).child(header3))
            .child(sound_groups)
            .into_any_element()
    }
}

fn combo_dropdown(
    s: &Settings,
    width: f32,
    items: Vec<(String, String, bool, String)>,
    on_pick: impl Fn(&ClickEvent, String, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let mut menu = div()
        .id("settings-accessibility-combo-menu")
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
    for (id, label, selected, value) in items {
        let on_pick = on_pick.clone();
        let value = value.clone();
        menu = menu.child(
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
                .text_color(s.text)
                .cursor_pointer()
                .when(selected, |this| this.bg(s.row_selected_bg))
                .when(!selected, |this| {
                    this.hover(|style| style.bg(s.row_hover_bg))
                })
                .on_click(
                    move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                        on_pick(event, value.clone(), window, cx);
                    },
                )
                .child(label),
        );
    }
    controls::choice_popup(menu)
}

const SPEAKER_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.5 6.2h2.3L7.4 3.8v8.4L4.8 9.8H2.5V6.2Z" fill="#000000"/><path d="M9.6 5.6c.8.7 1.2 1.5 1.2 2.4s-.4 1.7-1.2 2.4" stroke="#000000" stroke-width="1.2" stroke-linecap="round"/><path d="M11.4 3.8c1.3 1.1 2 2.5 2 4.2s-.7 3.1-2 4.2" stroke="#000000" stroke-width="1.2" stroke-linecap="round"/></svg>"##;

fn speaker_preview_button(
    key: &'static str,
    label: SharedString,
    s: &Settings,
    cx: &Context<SettingsPagesHost>,
) -> AnyElement {
    let id = SharedString::from(format!("settings-accessibility-preview-{key}"));
    let aria = format!(
        "{}: {label}",
        super::tr(cx, "keyide.accessibility.sound.preview")
    );
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .cursor_pointer()
        .hover(|style| style.bg(s.row_hover_bg))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            preview_sound_beep();
            let message = format!(
                "{}: {label}",
                super::tr(cx, "keyide.accessibility.sound.preview")
            );
            this.view_message(&message, cx);
        }))
        .child(
            crate::api::kit::component::Icon::default()
                .data(SPEAKER_SVG)
                .size(px(16.))
                .text_color(s.icon),
        )
        .into_any_element()
}

#[cfg(target_os = "windows")]
fn preview_sound_beep() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBeep(u_type: u32) -> i32;
    }
    // SAFETY: Win32 MessageBeep 无指针参数、线程安全，0xFFFFFFFF 播放系统默认提示音。
    unsafe {
        MessageBeep(0xFFFF_FFFF);
    }
}

#[cfg(not(target_os = "windows"))]
fn preview_sound_beep() {}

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
