//! 设置窗口「可访问性」页（逐页像素对齐，IDEA Community 2026.3 `AccessibilityConfigurable`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/accessibility.png`（884×692，Islands Dark）：
//! 分组标题线起点 y94（Vision）/ y264（Screen Reader Mode）/ y434（Sound Signals）；控件列
//! x296（缩进 24），子项 x320（缩进 48），扬声器预览按钮列 x530；缩放组合框 (339,114) 86×28，
//! 公告模式组合框 (477,365) 230×28 禁用态；复选组三态；全部声音信号（Events/Code highlighting/
//! Diff view/Editor gutter/Editor code folding）默认关闭。选项语义/默认值来自
//! `AccessibilityConfigurable.kt`、`SoundSignalsSettingsGroup.kt`、`UISettingsState.kt`。

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls::{self, CheckState};
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("accessibility");

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

const ZOOM_OPTIONS: [&str; 10] = [
    "50%", "75%", "100%", "125%", "150%", "175%", "200%", "250%", "300%", "400%",
];
const ANNOUNCE_MODES: [(&str, &str); 2] = [
    ("AFTER_CURRENT_OUTPUT", "当前输出完成后"),
    ("INTERRUPT_CURRENT_OUTPUT", "中断当前输出"),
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

fn default_bool(key: &str) -> bool {
    matches!(key, "announce_notifications")
}

fn default_text(key: &str) -> &'static str {
    match key {
        "zoom" => "100%",
        "announce_mode" => "AFTER_CURRENT_OUTPUT",
        _ => "",
    }
}

fn all_keys() -> Vec<&'static str> {
    let mut keys = vec![
        "zoom",
        "contrast_scrollbars",
        "color_blindness",
        "support_screen_readers",
        "announce_notifications",
        "announce_mode",
        "sound_status_bar_progress",
    ];
    for child in EVENTS_CHILDREN {
        keys.push(child.key);
    }
    for group in SOUND_GROUPS {
        keys.push(group.key);
        for child in group.children {
            keys.push(child.key);
        }
    }
    keys
}

fn is_text_key(key: &str) -> bool {
    matches!(key, "zoom" | "announce_mode")
}

fn default_value(key: &str) -> Value {
    if is_text_key(key) {
        Value::String(default_text(key).to_string())
    } else {
        Value::Bool(default_bool(key))
    }
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in all_keys() {
        let text = is_text_key(key);
        let validator = move |value: &Value| {
            if text {
                if value.is_string() {
                    Ok(())
                } else {
                    Err("需要字符串".to_string())
                }
            } else if value.is_boolean() {
                Ok(())
            } else {
                Err("需要布尔值".to_string())
            }
        };
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default_value(key),
            validator,
        );
    }
}

/// 可访问性页草稿状态（raw key → 当前/基线值）。
pub(super) struct AccessibilityUiState {
    current: BTreeMap<&'static str, Value>,
    baseline: BTreeMap<&'static str, Value>,
    open_combo: Option<&'static str>,
}

impl AccessibilityUiState {
    pub(super) fn new(
        _application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let mut values = BTreeMap::new();
        for key in all_keys() {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(stored) = settings.get_raw(&storage_key(key))
                && (!is_text_key(key) && stored.is_boolean()
                    || is_text_key(key) && stored.is_string())
            {
                value = stored;
            }
            values.insert(key, value);
        }
        Self {
            current: values.clone(),
            baseline: values,
            open_combo: None,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut out = Vec::new();
        for key in all_keys() {
            if self.current.get(key) != self.baseline.get(key) {
                out.push((
                    storage_key(key),
                    SettingScope::Application,
                    self.current.get(key).cloned().unwrap_or(Value::Null),
                ));
            }
        }
        out
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline = self.current.clone();
    }

    pub(super) fn reload(&mut self, settings: Option<&SettingsService>) {
        let mut next = BTreeMap::new();
        for key in all_keys() {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(stored) = settings.get_raw(&storage_key(key))
                && (!is_text_key(key) && stored.is_boolean()
                    || is_text_key(key) && stored.is_string())
            {
                value = stored;
            }
            next.insert(key, value);
        }
        self.current = next.clone();
        self.baseline = next;
        self.open_combo = None;
    }

    fn bool_of(&self, key: &str) -> bool {
        self.current
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn text_of(&self, key: &str) -> String {
        self.current
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    fn set_bool(&mut self, key: &str, value: bool) {
        self.current.insert(
            all_keys()
                .into_iter()
                .find(|candidate| *candidate == key)
                .unwrap_or("zoom"),
            Value::Bool(value),
        );
    }

    fn set_text(&mut self, key: &str, value: String) {
        let found = all_keys()
            .into_iter()
            .find(|candidate| *candidate == key)
            .unwrap_or("zoom");
        self.current.insert(found, Value::String(value));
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

impl SettingsPagesHost {
    pub(super) fn accessibility_init(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> AccessibilityUiState {
        AccessibilityUiState::new(application, settings)
    }

    fn accessibility_set_bool(&mut self, key: &str, value: bool) {
        self.accessibility_ui.set_bool(key, value);
    }

    fn accessibility_toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        let next = !self.accessibility_ui.bool_of(key);
        self.accessibility_set_bool(key, next);
        cx.notify();
    }

    fn accessibility_toggle_group(
        &mut self,
        children: &'static [SoundSignal],
        cx: &mut Context<Self>,
    ) {
        let all_on = children
            .iter()
            .all(|child| self.accessibility_ui.bool_of(child.key));
        let next = !all_on;
        for child in children {
            self.accessibility_set_bool(child.key, next);
        }
        cx.notify();
    }

    fn accessibility_open_combo(&mut self, combo: &'static str, cx: &mut Context<Self>) {
        self.accessibility_ui.open_combo = if self.accessibility_ui.open_combo == Some(combo) {
            None
        } else {
            Some(combo)
        };
        cx.notify();
    }

    fn accessibility_pick(&mut self, combo: &'static str, value: String, cx: &mut Context<Self>) {
        self.accessibility_ui.open_combo = None;
        match combo {
            "zoom" => self.accessibility_ui.set_text("zoom", value),
            "announce_mode" => self.accessibility_ui.set_text("announce_mode", value),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn accessibility_discard(&mut self, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.accessibility_ui.reload(settings.as_ref());
        cx.notify();
    }

    pub fn accessibility_value(&self, key: &str) -> Option<String> {
        let state = &self.accessibility_ui;
        if is_text_key(key) {
            Some(state.text_of(key))
        } else if all_keys().contains(&key) {
            Some(state.bool_of(key).to_string())
        } else {
            None
        }
    }

    pub fn accessibility_is_dirty(&self) -> bool {
        self.accessibility_ui.is_dirty()
    }

    pub(super) fn accessibility_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let state = &self.accessibility_ui;
        let zoom = state.text_of("zoom");
        let contrast = state.bool_of("contrast_scrollbars");
        let color_blindness = state.bool_of("color_blindness");
        let support = state.bool_of("support_screen_readers");
        let announce = state.bool_of("announce_notifications");
        let announce_mode = state.text_of("announce_mode");

        // ---------- Vision ----------
        let header1 = controls::section_header("视觉", s);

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
            let weak_pick = weak.clone();
            let pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
                let _ = weak_pick.update(cx, |this, cx| this.accessibility_pick("zoom", value, cx));
            };
            div()
                .relative()
                .child(controls::split_combo_box(
                    "settings-accessibility-zoom-combo",
                    zoom.clone(),
                    86.,
                    true,
                    s,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.accessibility_open_combo("zoom", cx)
                    }),
                ))
                .when(state.open_combo == Some("zoom"), |this| {
                    this.child(combo_dropdown(s, 86., items, pick))
                })
        };
        let zoom_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(24.))
            .child(
                div()
                    .w(px(37.))
                    .flex_none()
                    .child(controls::label("缩放:", s)),
            )
            .child(div().w(px(6.)).flex_none())
            .child(zoom_combo)
            .child(div().w(px(12.)).flex_none())
            .child(controls::secondary_text(
                "settings-accessibility-zoom-comment",
                "通过 Alt+Shift+= 或 Alt+Shift+- 进行更改。通过 Alt+Shift+0 设置为 100%",
                s,
            ))
            .when(zoom != "100%", |this| {
                this.child(div().w(px(12.)).flex_none()).child(
                    div()
                        .id("settings-accessibility-zoom-reset")
                        .aria_label("重置为默认")
                        .test_support()
                        .text_size(px(12.))
                        .text_color(s.link)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.accessibility_pick("zoom", "100%".to_string(), cx);
                        }))
                        .child("重置为默认"),
                )
            });

        let weak_contrast = weak.clone();
        let contrast_row = div().pl(px(24.)).child(controls::checkbox_row(
            "settings-accessibility-contrast-scrollbars",
            "使用对比度滚动条",
            contrast,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_contrast.update(cx, |this, cx| {
                    this.accessibility_toggle("contrast_scrollbars", cx)
                });
            },
        ));

        let weak_cb = weak.clone();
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
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_cb.update(cx, |this, cx| {
                        this.accessibility_toggle("color_blindness", cx)
                    });
                },
            ))
            .child(controls::label("针对红-绿色觉缺陷调整颜色", s))
            .child(div().w(px(8.)).flex_none())
            .child(
                div()
                    .id("settings-accessibility-how-it-works")
                    .aria_label("运作方式")
                    .test_support()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.link)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.view_message(
                            "颜色觉缺陷校准会使用色盲友好配色方案，应用后需要重新启动。",
                            cx,
                        )
                    }))
                    .child("运作方式 ↗"),
            );
        let color_blindness_comment =
            div()
                .pl(px(48.))
                .pt(px(9.))
                .h(px(24.))
                .child(controls::secondary_text(
                    "settings-accessibility-color-blindness-comment",
                    "需要重启。针对红色盲和绿色盲。",
                    s,
                ));

        // ---------- Screen Reader Mode ----------
        let header2 = controls::section_header("屏幕阅读器模式", s);
        let weak_sr = weak.clone();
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
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_sr.update(cx, |this, cx| {
                        this.accessibility_toggle("support_screen_readers", cx)
                    });
                },
            ))
            .child(controls::label("支持屏幕阅读器", s))
            .child(div().w(px(8.)).flex_none())
            .child(controls::secondary_text(
                "settings-accessibility-support-screen-readers-restart",
                "需要重新启动",
                s,
            ));
        let support_comment =
            div()
                .pl(px(48.))
                .pt(px(9.))
                .h(px(24.))
                .child(controls::secondary_text(
                    "settings-accessibility-support-screen-readers-comment",
                    "禁用鼠标悬停工具提示。启用声音信号。",
                    s,
                ));
        let weak_announce = weak.clone();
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
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_announce.update(cx, |this, cx| {
                        this.accessibility_toggle("announce_notifications", cx)
                    });
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(announce_label_color)
                    .whitespace_nowrap()
                    .child("使用屏幕阅读器播报通知"),
            );
        let announce_enabled = support && announce;
        let mode_items: Vec<(String, String, bool, String)> = ANNOUNCE_MODES
            .iter()
            .map(|(key, label)| {
                (
                    format!("settings-accessibility-announce-mode-{}", slug(key)),
                    (*label).to_string(),
                    announce_mode == *key,
                    (*key).to_string(),
                )
            })
            .collect();
        let weak_mode_pick = weak.clone();
        let mode_pick = move |_: &ClickEvent, value: String, _: &mut Window, cx: &mut App| {
            let _ = weak_mode_pick.update(cx, |this, cx| {
                this.accessibility_pick("announce_mode", value, cx)
            });
        };
        let mode_label = ANNOUNCE_MODES
            .iter()
            .find(|(key, _)| *key == announce_mode)
            .map(|(_, label)| *label)
            .unwrap_or("当前输出完成后");
        let mode_combo = div()
            .relative()
            .child(controls::combo_box(
                "settings-accessibility-announce-mode-combo",
                mode_label,
                None,
                230.,
                announce_enabled,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.accessibility_open_combo("announce_mode", cx)
                }),
            ))
            .when(
                state.open_combo == Some("announce_mode") && announce_enabled,
                |this| this.child(combo_dropdown(s, 230., mode_items, mode_pick)),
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
                    .child("公告模式:"),
            )
            .child(div().w(px(7.)).flex_none())
            .child(mode_combo);

        // ---------- Sound Signals ----------
        let header3 = controls::section_header("声音信号", s);
        let mut signal_row = |id: SharedString,
                              key: &'static str,
                              label: &'static str,
                              checked: bool,
                              top_level: bool| {
            let weak = weak.clone();
            let label_width = if top_level { 210. } else { 186. };
            div()
                .flex()
                .items_center()
                .child(div().w(px(16.)).flex_none().child(controls::checkbox_box(
                    id,
                    checked,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.accessibility_toggle(key, cx);
                        });
                    },
                )))
                .child(div().w(px(8.)).flex_none())
                .child(
                    div()
                        .w(px(label_width))
                        .flex_none()
                        .child(controls::label(label, s)),
                )
                .child(speaker_preview_button(key, label, s, cx))
        };
        let group_row = |id: SharedString, group: &'static SoundGroup, top_level: bool| {
            let weak = weak.clone();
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
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.accessibility_toggle_group(group.children, cx)
                                });
                            },
                        )),
                )
                .child(div().w(px(8.)).flex_none())
                .child(
                    div()
                        .w(px(label_width))
                        .flex_none()
                        .child(controls::label(group.title, s)),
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
            let weak_group = weak.clone();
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
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_group.update(cx, |this, cx| {
                                    this.accessibility_toggle_group(EVENTS_CHILDREN, cx)
                                });
                            },
                        )),
                )
                .child(div().w(px(8.)).flex_none())
                .child(controls::label("事件", s))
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
    menu.into_any_element()
}

const SPEAKER_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M2.5 6.2h2.3L7.4 3.8v8.4L4.8 9.8H2.5V6.2Z" fill="#000000"/><path d="M9.6 5.6c.8.7 1.2 1.5 1.2 2.4s-.4 1.7-1.2 2.4" stroke="#000000" stroke-width="1.2" stroke-linecap="round"/><path d="M11.4 3.8c1.3 1.1 2 2.5 2 4.2s-.7 3.1-2 4.2" stroke="#000000" stroke-width="1.2" stroke-linecap="round"/></svg>"##;

fn speaker_preview_button(
    key: &'static str,
    label: &'static str,
    s: &Settings,
    cx: &mut Context<SettingsPagesHost>,
) -> AnyElement {
    let id = SharedString::from(format!("settings-accessibility-preview-{key}"));
    let aria = format!("预览声音: {label}");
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
            this.view_message(&format!("已预览声音信号：{label}"), cx);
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
