//! 设置窗口「数据共享」页（`system-settings.privacy`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `ConsentConfigurable.java` / `ConsentSettingsBody.kt` / `ConsentSettingsUi.java`
//! 与 `consents.json`（`intellij.platform.resources.jar`）：
//! - 顶部说明 `gdpr.data.sharing.title.comment.text`（2 行槽位）；
//! - 分组标题 `gdpr.data.sharing.consents.title` = 适用于所有已安装的 JetBrains 产品；
//! - 三项同意：AI 详细数据收集（`ai.data.collection.and.use.policy`，默认未勾选）、
//!   EAP 反馈与调查（`eap`，默认未勾选）、EAP 匿名使用统计（`rsch.send.usage.stat`，
//!   EAP 参考实拍默认勾选）；复选注释按 HTML 段落 `margin-top:10px` 渲染（实测段落间隔 13px，
//!   含外链图标的行多 2px 行盒）。
//!
//! 布局对照 `.scratch/idea-ref/settings/system-settings.privacy.png`（884×692，Islands Dark）：
//! 说明 x272 y94/109；标题文字 y158..170、分隔线 y164 x521..867；复选项 x296 盒 16px
//! + 标签 x320，行位 y184/399/483；注释 x320 宽 420、行高 15。

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("system-settings.privacy");

const KEYS: [&str; 3] = ["ai_data_collection", "eap_feedback", "eap_usage_statistics"];

fn default_value(key: &str) -> bool {
    match key {
        // consents.json：AI 详细数据收集与 EAP 反馈默认 false；参考实拍 EAP 匿名使用统计已勾选。
        "eap_usage_statistics" => true,
        _ => false,
    }
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEYS {
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            Value::Bool(default_value(key)),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
}

/// 数据共享页草稿状态。
pub(super) struct PrivacyUiState {
    current: BTreeMap<&'static str, bool>,
    baseline: BTreeMap<&'static str, bool>,
}

impl PrivacyUiState {
    pub(super) fn new(
        _application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let mut values = BTreeMap::new();
        for key in KEYS {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(Value::Bool(stored)) = settings.get_raw(&storage_key(key))
            {
                value = stored;
            }
            values.insert(key, value);
        }
        Self {
            current: values.clone(),
            baseline: values,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        for key in KEYS {
            if self.current.get(key) != self.baseline.get(key) {
                updates.push((
                    storage_key(key),
                    SettingScope::Application,
                    Value::Bool(self.current.get(key).copied().unwrap_or(false)),
                ));
            }
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline = self.current.clone();
    }

    pub(super) fn reload(&mut self, settings: Option<&SettingsService>) {
        let mut values = BTreeMap::new();
        for key in KEYS {
            let mut value = default_value(key);
            if let Some(settings) = settings
                && let Ok(Value::Bool(stored)) = settings.get_raw(&storage_key(key))
            {
                value = stored;
            }
            values.insert(key, value);
        }
        self.current = values.clone();
        self.baseline = values;
    }

    fn get(&self, key: &str) -> bool {
        KEYS.iter()
            .find(|candidate| **candidate == key)
            .and_then(|key| self.current.get(key).copied())
            .unwrap_or(false)
    }

    fn set(&mut self, key: &'static str, value: bool) {
        self.current.insert(key, value);
    }
}

impl SettingsPagesHost {
    pub(super) fn privacy_init(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> PrivacyUiState {
        PrivacyUiState::new(application, settings)
    }

    fn privacy_toggle(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let next = !self.privacy_ui.get(key);
        self.privacy_ui.set(key, next);
        cx.notify();
    }

    pub(super) fn privacy_discard(&mut self, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.privacy_ui.reload(settings.as_ref());
        cx.notify();
    }

    pub fn privacy_value(&self, key: &str) -> Option<bool> {
        KEYS.contains(&key).then(|| self.privacy_ui.get(key))
    }

    pub fn privacy_is_dirty(&self) -> bool {
        self.privacy_ui.is_dirty()
    }

    pub(super) fn privacy_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.privacy_ui;
        let ai_checked = state.get("ai_data_collection");
        let eap_feedback_checked = state.get("eap_feedback");
        let eap_usage_checked = state.get("eap_usage_statistics");

        let url_data_collection = super::tr(cx, "settings.privacy.url_data_collection").to_string();
        let url_ai_policy = super::tr(cx, "settings.privacy.url_ai_policy").to_string();
        let url_privacy_policy = super::tr(cx, "settings.privacy.url_privacy_policy").to_string();
        let comment_text = |text: &str| {
            div()
                .font_family("Segoe UI")
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.text_secondary)
                .whitespace_nowrap()
                .child(text.to_string())
        };
        let line_text = |text: &str| {
            div()
                .font_family("Segoe UI")
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.text_secondary)
                .child(text.to_string())
        };

        // ---------- 顶部说明（2 行槽位，链接「此处」） ----------
        let intro = div()
            .id("settings-privacy-intro")
            .test_support()
            .flex()
            .flex_col()
            .w_full()
            .child(div().h(px(15.)).flex().items_start().child(comment_text(
                super::tr(cx, "settings.privacy.copy.1").as_ref(),
            )))
            .child(
                div()
                    .h(px(15.))
                    .flex()
                    .items_center()
                    .child(line_text(
                        "您可以让我们更好地了解您如何使用我们的工具，并帮助我们改进这些工具。点击",
                    ))
                    .child(privacy_link(
                        "settings-privacy-intro-link",
                        "此处",
                        url_data_collection.clone(),
                        true,
                        s,
                        cx,
                    ))
                    .child(line_text("了解详情。")),
            );

        // ---------- 分组标题 ----------
        let header = div()
            .id("settings-privacy-consents-header")
            .test_support()
            .w_full()
            .child(controls::section_header(
                super::tr(cx, "settings.privacy.copy.2").to_string(),
                s,
            ));

        let weak_ai = cx.weak_entity();
        let ai_checkbox = controls::checkbox_box(
            "settings-privacy-ai",
            ai_checked,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_ai.update(cx, |this, cx| this.privacy_toggle("ai_data_collection", cx));
            },
        );

        // AI 详细数据收集：consents.json 原文（无官方中文资源，按来源真值展示并逐行对齐参考换行）；
        // 注释 3 段（实测段高 62 / 30 / 60，段间距 13）。
        let ai_comment = div()
            .id("settings-privacy-ai-comment")
            .test_support()
            .pl(px(24.))
            .flex()
            .flex_col()
            .w(px(444.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(15.))
                            .flex()
                            .items_start()
                            .child(comment_text(
                                super::tr(cx, "settings.privacy.copy.3").as_ref(),
                            ))
                            .child(privacy_link(
                                "settings-privacy-ai-policy-link",
                                "collect",
                                url_ai_policy.clone(),
                                false,
                                s,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .h(px(17.))
                            .flex()
                            .items_start()
                            .child(privacy_link(
                                "settings-privacy-ai-policy-link-long",
                                "non-anonymous information",
                                url_ai_policy.clone(),
                                true,
                                s,
                                cx,
                            ))
                            .child(line_text(
                                " about its usage, which includes the full text of",
                            )),
                    )
                    .child(
                        div().h(px(15.)).flex().items_start().child(comment_text(
                            "inputs sent by the IDE to the large language model and its responses, including",
                        )),
                    )
                    .child(
                        div().h(px(15.)).flex().items_start().child(comment_text(
                            "source code snippets.",
                        )),
                    ),
            )
            .child(div().pt(px(13.)).child(
                div().h(px(30.)).flex().flex_col().child(
                    div().h(px(15.)).flex().items_start().child(comment_text(
                        super::tr(cx, "settings.privacy.copy.4").as_ref(),
                    )),
                ).child(
                    div().h(px(15.)).flex().items_start().child(comment_text("IDEs.")),
                ),
            ))
            .child(div().pt(px(13.)).child(
                div().h(px(60.)).flex().flex_col()
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "Even if this setting is disabled, the AI Assistant plugin will send the data",
                    )))
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "essential for this feature to large language model providers and models hosted",
                    )))
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        super::tr(cx, "settings.privacy.copy.5").as_ref(),
                    )))
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "your data, you can disable the plugin.",
                    ))),
            ));
        let ai_block = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(16.))
                    .child(ai_checkbox)
                    .child(privacy_label(
                        super::tr(cx, "settings.privacy.copy.6").to_string(),
                        s,
                    )),
            )
            .child(div().pt(px(7.)).child(ai_comment));

        let weak_feedback = cx.weak_entity();
        let feedback_checkbox = controls::checkbox_box(
            "settings-privacy-eap-feedback",
            eap_feedback_checked,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_feedback.update(cx, |this, cx| this.privacy_toggle("eap_feedback", cx));
            },
        );
        let feedback_comment = div()
            .id("settings-privacy-eap-feedback-comment")
            .test_support()
            .pl(px(24.))
            .flex()
            .flex_col()
            .child(div().h(px(15.)).flex().items_start().child(comment_text(
                super::tr(cx, "settings.privacy.copy.7").as_ref(),
            )))
            .child(
                div()
                    .h(px(17.))
                    .flex()
                    .items_start()
                    .child(line_text("this purpose in accordance with the "))
                    .child(privacy_link(
                        "settings-privacy-eap-privacy-link",
                        "Privacy Policy",
                        url_privacy_policy.clone(),
                        true,
                        s,
                        cx,
                    ))
                    .child(line_text(". I can withdraw my")),
            )
            .child(div().h(px(15.)).flex().items_start().child(comment_text(
                super::tr(cx, "settings.privacy.copy.8").as_ref(),
            )));
        let feedback_block = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(16.))
                    .child(feedback_checkbox)
                    .child(privacy_label(
                        "Send me EAP-related feedback requests and surveys".to_string(),
                        s,
                    )),
            )
            .child(div().pt(px(7.)).child(feedback_comment));

        let weak_usage = cx.weak_entity();
        let usage_checkbox = controls::checkbox_box(
            "settings-privacy-eap-usage",
            eap_usage_checked,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_usage.update(cx, |this, cx| {
                    this.privacy_toggle("eap_usage_statistics", cx)
                });
            },
        );
        let usage_comment = div()
            .id("settings-privacy-eap-usage-comment")
            .test_support()
            .pl(px(24.))
            .flex()
            .flex_col()
            .child(
                div().h(px(45.)).flex().flex_col()
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "This information includes, but is not limited to, anonymous data about your",
                    )))
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "feature and plugin usage, hardware and software configuration, file type",
                    )))
                    .child(div().h(px(15.)).flex().items_start().child(comment_text(
                        "statistics, and the number of files per project.",
                    ))),
            )
            .child(
                div()
                    .pt(px(13.))
                    .flex()
                    .flex_col()
                    .child(
                        div().h(px(15.)).flex().items_start().child(comment_text(
                            "No personal data or sensitive information, such as source code or file names, is",
                        )),
                    )
                    .child(
                        div()
                            .h(px(15.))
                            .flex()
                            .items_center()
                            .child(line_text("shared with us. Learn more "))
                            .child(privacy_link(
                                "settings-privacy-eap-usage-link",
                                "here",
                                url_data_collection.clone(),
                                true,
                                s,
                                cx,
                            ))
                            .child(line_text(".")),
                    ),
            );
        let usage_block = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(16.))
                    .child(usage_checkbox)
                    .child(privacy_label(
                        "Send anonymous usage statistics when using EAP versions".to_string(),
                        s,
                    )),
            )
            .child(div().pt(px(7.)).child(usage_comment));

        div()
            .id("settings-privacy-page")
            .test_support()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(div().pt(px(6.)).child(intro))
            .child(div().pt(px(33.)).child(header))
            .child(div().pt(px(9.)).pl(px(24.)).child(ai_block))
            .child(div().pt(px(14.)).pl(px(24.)).child(feedback_block))
            .child(div().pt(px(14.)).pl(px(24.)).child(usage_block))
            .into_any_element()
    }
}

fn privacy_label(text: String, s: &Settings) -> AnyElement {
    div()
        .font_family("Segoe UI")
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 12px 蓝色链接 + 外链箭头（点击显示真实 URL）。
fn privacy_link(
    id: &'static str,
    label: &'static str,
    url: String,
    show_arrow: bool,
    s: &Settings,
    cx: &mut Context<SettingsPagesHost>,
) -> AnyElement {
    let url_for_click = url.clone();
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .flex()
        .items_center()
        .gap(px(2.))
        .flex_none()
        .cursor_pointer()
        .font_family("Segoe UI")
        .text_size(px(12.))
        .line_height(px(15.))
        .text_color(s.link)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.view_message(&format!("{label}: {url_for_click}"), cx);
        }))
        .child(label)
        .when(show_arrow, |this| {
            this.child(
                div()
                    .text_size(px(10.))
                    .line_height(px(10.))
                    .text_color(s.link)
                    .child("↗"),
            )
        })
        .into_any_element()
}
