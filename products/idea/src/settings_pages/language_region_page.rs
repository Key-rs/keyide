//! 设置窗口「语言和区域」页（`system-settings.language-region`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `LanguageAndRegionConfigurable.kt` / `LanguageAndRegionUi`（_ref）：
//! 语言下拉（可选 locale + “获取更多语言…”，右侧 “需要重新启动”）与区域下拉（`Region` 枚举按
//! displayOrdinal 排序，末尾分隔线 + “未指定”）；区域下拉下方注释 3 行含蓝色“文档 ↗”链接。
//! 布局对照 `.scratch/idea-ref/settings/system-settings.language-region.png`（884×692）：
//! 两行下拉 (338,85)/(338,125) 均 213×28、bg #26282C/边 #40434A/圆角 4；标签 x272；重启提示 x564；
//! 注释 x338 行高 15（字形 y162/177/192）。语言/区域草稿在 Apply 时提交（语言经
//! `appearance::set_language`，区域写 raw key），任一变更后提示需要重新启动。

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.system-settings.language-region";
const REGION_KEY: &str = "region";
const DEFAULT_REGION: &str = "china";
const HELP_URL: &str = "https://www.jetbrains.com/help/idea/region-settings.html";

/// 区域枚举（顺序/外部名/中文标题与 `Region.java` + IdeBundle 中文一致）。
const REGIONS: [(&str, &str); 7] = [
    ("africa", "非洲"),
    ("americas", "美洲"),
    ("apac", "亚洲(中国大陆除外)"),
    ("china", "中国大陆"),
    ("europe", "欧洲"),
    ("middle_east", "中东"),
    ("oceania", "大洋洲"),
];

fn region_storage_key() -> String {
    format!("{PREFIX}.{REGION_KEY}")
}

fn region_label(code: &str) -> &'static str {
    if code == "not_set" {
        return "未指定";
    }
    REGIONS
        .iter()
        .find(|(id, _)| *id == code)
        .map(|(_, label)| *label)
        .unwrap_or("中国大陆")
}

fn locale_label(locale: &str) -> &'static str {
    match locale {
        "zh-CN" => "简体中文",
        "en-US" => "English",
        _ => "English",
    }
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let _ = settings.register_raw(
        region_storage_key(),
        super::generic::STORAGE_PREFIX,
        SettingScope::Application,
        Value::String(DEFAULT_REGION.to_string()),
        |value| {
            if value.is_string() {
                Ok(())
            } else {
                Err("区域需要字符串".to_string())
            }
        },
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenMenu {
    Language,
    Region,
}

/// 语言和区域页草稿状态。
pub(super) struct LanguageRegionUiState {
    region: String,
    baseline_region: String,
    language: String,
    baseline_language: String,
    open_menu: Option<OpenMenu>,
}

impl LanguageRegionUiState {
    pub(super) fn new(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut keyide_ui::api::kit::Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        let _ = (window, cx);
        register_schema(settings);
        let mut region = DEFAULT_REGION.to_string();
        if let Some(settings) = settings
            && let Ok(Value::String(stored)) = settings.get_raw(&region_storage_key())
            && (stored == "not_set" || REGIONS.iter().any(|(id, _)| *id == stored))
        {
            region = stored;
        }
        let language = application
            .map(keyide_ui::api::design::appearance::current_language)
            .unwrap_or_else(|| "zh-CN".to_string());
        Self {
            baseline_region: region.clone(),
            region,
            baseline_language: language.clone(),
            language,
            open_menu: None,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.region != self.baseline_region || self.language != self.baseline_language
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        if self.region != self.baseline_region {
            vec![(
                region_storage_key(),
                SettingScope::Application,
                Value::String(self.region.clone()),
            )]
        } else {
            Vec::new()
        }
    }

    pub(super) fn take_language(&self) -> Option<String> {
        (self.language != self.baseline_language).then(|| self.language.clone())
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline_region = self.region.clone();
        self.baseline_language = self.language.clone();
    }

    pub(super) fn reload(
        &mut self,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) {
        let mut region = DEFAULT_REGION.to_string();
        if let Some(settings) = settings
            && let Ok(Value::String(stored)) = settings.get_raw(&region_storage_key())
            && (stored == "not_set" || REGIONS.iter().any(|(id, _)| *id == stored))
        {
            region = stored;
        }
        let language = application
            .map(keyide_ui::api::design::appearance::current_language)
            .unwrap_or_else(|| "zh-CN".to_string());
        self.region = region.clone();
        self.baseline_region = region;
        self.language = language.clone();
        self.baseline_language = language;
        self.open_menu = None;
    }
}

impl IdeaSettingsPages {
    pub(super) fn language_region_init(
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut keyide_ui::api::kit::Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> LanguageRegionUiState {
        LanguageRegionUiState::new(application, settings, window, cx)
    }

    fn language_region_toggle_menu(&mut self, menu: OpenMenu, cx: &mut Context<Self>) {
        let next = if self.language_region_ui.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        self.language_region_ui.open_menu = next;
        cx.notify();
    }

    fn language_region_select_language(&mut self, locale: &str, cx: &mut Context<Self>) {
        self.language_region_ui.language = locale.to_string();
        self.language_region_ui.open_menu = None;
        cx.notify();
    }

    fn language_region_select_region(&mut self, region: &str, cx: &mut Context<Self>) {
        self.language_region_ui.region = region.to_string();
        self.language_region_ui.open_menu = None;
        cx.notify();
    }

    fn language_region_more_languages(&mut self, cx: &mut Context<Self>) {
        self.language_region_ui.open_menu = None;
        self.view_message("可在 插件 设置中搜索 Language Pack 安装更多界面语言", cx);
    }

    fn language_region_show_help(&mut self, cx: &mut Context<Self>) {
        self.view_message(&format!("区域设置文档: {HELP_URL}"), cx);
    }

    pub(super) fn language_region_discard(&mut self, cx: &mut Context<Self>) {
        let application = self.application.clone();
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.language_region_ui
            .reload(application.as_ref(), settings.as_ref());
        cx.notify();
    }

    pub fn language_region_value(&self, key: &str) -> Option<String> {
        match key {
            "language" => Some(self.language_region_ui.language.clone()),
            "region" => Some(self.language_region_ui.region.clone()),
            _ => None,
        }
    }

    pub fn language_region_is_dirty(&self) -> bool {
        self.language_region_ui.is_dirty()
    }

    pub fn language_region_open_menu(&self) -> Option<&'static str> {
        match self.language_region_ui.open_menu {
            Some(OpenMenu::Language) => Some("language"),
            Some(OpenMenu::Region) => Some("region"),
            None => None,
        }
    }

    pub(super) fn language_region_updates(&self) -> Vec<(String, SettingScope, Value)> {
        self.language_region_ui.build_updates()
    }

    pub(super) fn language_region_apply_language(
        &mut self,
        application: &Application,
        cx: &mut App,
    ) -> Result<bool, String> {
        let Some(locale) = self.language_region_ui.take_language() else {
            return Ok(false);
        };
        keyide_ui::api::design::appearance::set_language(application, Some(&locale), cx)?;
        Ok(true)
    }

    pub(super) fn language_region_mark_saved(&mut self) {
        self.language_region_ui.mark_saved();
    }

    fn language_region_combo(
        &self,
        id: &'static str,
        label: &'static str,
        menu: OpenMenu,
        width: f32,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.language_region_ui.open_menu == Some(menu);
        let mut col = div().relative().w(px(width)).flex().flex_col();
        let label_for_click = label;
        let combo = controls::combo_box(
            id,
            label_for_click,
            None,
            width,
            true,
            s,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.language_region_toggle_menu(menu, cx)
            }),
        );
        col = col.child(combo);
        if open {
            col = col.child(language_region_menu(self, menu, width, s, cx));
        }
        col.into_any_element()
    }

    pub(super) fn language_region_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.language_region_ui;
        let language_text = locale_label(&state.language);
        let region_text = region_label(&state.region);
        let language_combo = self.language_region_combo(
            "settings-language-region-language",
            language_text,
            OpenMenu::Language,
            213.,
            s,
            cx,
        );
        let region_combo = self.language_region_combo(
            "settings-language-region-region",
            region_text,
            OpenMenu::Region,
            213.,
            s,
            cx,
        );

        let label = |text: &'static str| {
            div()
                .w(px(66.))
                .flex_none()
                .flex()
                .items_center()
                .h(px(28.))
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .child(text)
        };

        let language_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(label("语言:"))
            .child(language_combo)
            .child(div().w(px(14.)).flex_none())
            .child(
                div()
                    .id("settings-language-region-restart")
                    .test_support()
                    .relative()
                    .top(px(3.))
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(s.text_secondary)
                    .child("需要重新启动"),
            );

        let region_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(label("区域:"))
            .child(region_combo);

        let line = |text: &'static str| {
            div()
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.text_secondary)
                .child(text)
        };
        let hint = div().pl(px(66.)).child(
            div()
                .id("settings-language-region-hint")
                .test_support()
                .w(px(530.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(15.))
                        .flex()
                        .items_start()
                        .child(line("选择一个区域以确保许可、JetBrains Marketplace 和")),
                )
                .child(
                    div()
                        .h(px(15.))
                        .flex()
                        .items_start()
                        .child(line("其他针对特定区域的功能和链接正常工作。")),
                )
                .child(
                    div()
                        .h(px(15.))
                        .flex()
                        .items_center()
                        .child(line("需要重新启动。有关详情，请参阅"))
                        .child(
                            div()
                                .id("settings-language-region-doc-link")
                                .aria_label("文档")
                                .test_support()
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .cursor_pointer()
                                .text_size(px(12.))
                                .line_height(px(15.))
                                .text_color(s.link)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.language_region_show_help(cx)
                                }))
                                .child("文档")
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .line_height(px(10.))
                                        .text_color(s.link)
                                        .child("↗"),
                                ),
                        )
                        .child(line("。")),
                ),
        );

        div()
            .id("settings-language-region-page")
            .test_support()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(language_row)
            .child(div().pt(px(12.)).child(region_row))
            .child(div().pt(px(7.)).child(hint))
            .into_any_element()
    }
}

fn language_region_menu(
    pages: &IdeaSettingsPages,
    menu: OpenMenu,
    width: f32,
    s: &Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let mut menu_el = div()
        .id(match menu {
            OpenMenu::Language => "settings-language-region-language-menu",
            OpenMenu::Region => "settings-language-region-region-menu",
        })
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

    let separator = |s: &Settings| {
        div()
            .h(px(1.))
            .my(px(4.))
            .mx(px(4.))
            .bg(s.menu_border)
            .into_any_element()
    };

    match menu {
        OpenMenu::Language => {
            let application = pages.application.clone();
            let locales = application
                .as_ref()
                .map(keyide_ui::api::design::appearance::available_languages)
                .unwrap_or_else(|| vec!["zh-CN".to_string(), "en-US".to_string()]);
            let current = pages.language_region_ui.language.clone();
            for locale in locales {
                let selected = locale == current;
                let label = locale_label(&locale).to_string();
                let locale_for_click = locale.clone();
                menu_el = menu_el.child(
                    div()
                        .id(format!("settings-language-region-language-{locale}"))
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
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.language_region_select_language(&locale_for_click, cx)
                        }))
                        .child(label),
                );
            }
            menu_el = menu_el.child(separator(s)).child(
                div()
                    .id("settings-language-region-language-more")
                    .aria_label("获取更多语言…")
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
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.language_region_more_languages(cx)
                    }))
                    .child("获取更多语言…"),
            );
        }
        OpenMenu::Region => {
            let current = pages.language_region_ui.region.clone();
            for (code, label) in REGIONS {
                let selected = code == current;
                menu_el = menu_el.child(
                    div()
                        .id(format!("settings-language-region-region-{code}"))
                        .aria_label(label)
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
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.language_region_select_region(code, cx)
                        }))
                        .child(label),
                );
            }
            let selected = current == "not_set";
            menu_el = menu_el.child(separator(s)).child(
                div()
                    .id("settings-language-region-region-not_set")
                    .aria_label("未指定")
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
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.language_region_select_region("not_set", cx)
                    }))
                    .child("未指定"),
            );
        }
    }
    menu_el.into_any_element()
}
