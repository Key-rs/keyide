//! 设置窗口「语言和区域」页（`system-settings.language-region`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `LanguageAndRegionConfigurable.kt` / `LanguageAndRegionUi`（_ref）：
//! 语言下拉（可选 locale + “获取更多语言…”，右侧 “需要重新启动”）与区域下拉（`Region` 枚举按
//! displayOrdinal 排序，末尾分隔线 + “未指定”）；区域下拉下方注释 3 行含蓝色“文档 ↗”链接。
//! 布局对照 `.scratch/idea-ref/settings/system-settings.language-region.png`（884×692）：
//! 两行下拉 (338,85)/(338,125) 均 213×28、bg #26282C/边 #40434A/圆角 4；标签 x272；重启提示 x564；
//! 注释 x338 行高 15（字形 y162/177/192）。语言/区域草稿在 Apply 时提交（语言经
//! `appearance::set_language`，区域写 raw key），任一变更后提示需要重新启动。

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, WeakEntity, Window, div, px,
};
use crate::api::settings::ui::controls;
use crate::settings::ui::SettingsView;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState, show_message};
use super::{PageInitContext, SettingsPagesHost};

const PREFIX: &str =
    keyide_platform::product_settings_key_prefix!("system-settings.language-region");
const REGION_KEY: &str = "region";
const DEFAULT_REGION: &str = "china";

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

fn register_schema(settings: Option<&SettingsService>) {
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

fn load_values(
    application: Option<&Application>,
    settings: Option<&SettingsService>,
) -> (String, String) {
    let mut region = DEFAULT_REGION.to_string();
    if let Some(settings) = settings
        && let Ok(Value::String(stored)) = settings.get_raw(&region_storage_key())
        && (stored == "not_set" || REGIONS.iter().any(|(id, _)| *id == stored))
    {
        region = stored;
    }
    let language = application
        .map(crate::api::design::appearance::current_language)
        .unwrap_or_else(|| "zh-CN".to_string());
    (region, language)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenMenu {
    Language,
    Region,
}

/// 语言和区域页草稿状态。
pub(super) struct LanguageRegionUiState {
    application: Option<Application>,
    settings: Option<SettingsService>,
    view: WeakEntity<SettingsView>,
    region: String,
    baseline_region: String,
    language: String,
    baseline_language: String,
    open_menu: Option<OpenMenu>,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<LanguageRegionUiState> {
    OwnedPage::new(cx, |_cx| LanguageRegionUiState::new(init))
}

impl LanguageRegionUiState {
    fn new(init: &PageInitContext) -> Self {
        register_schema(init.settings.as_ref());
        let (region, language) = load_values(init.application.as_ref(), init.settings.as_ref());
        Self {
            application: init.application.clone(),
            settings: init.settings.clone(),
            view: init.view.clone(),
            baseline_region: region.clone(),
            region,
            baseline_language: language.clone(),
            language,
            open_menu: None,
        }
    }

    fn reload(&mut self) {
        let (region, language) = load_values(self.application.as_ref(), self.settings.as_ref());
        self.region = region.clone();
        self.baseline_region = region;
        self.language = language.clone();
        self.baseline_language = language;
        self.open_menu = None;
    }
}

impl LanguageRegionUiState {
    fn language_region_toggle_menu(&mut self, menu: OpenMenu, cx: &mut Context<Self>) {
        let next = if self.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        self.open_menu = next;
        cx.notify();
    }

    fn language_region_select_language(&mut self, locale: &str, cx: &mut Context<Self>) {
        self.language = locale.to_string();
        self.open_menu = None;
        cx.notify();
    }

    fn language_region_select_region(&mut self, region: &str, cx: &mut Context<Self>) {
        self.region = region.to_string();
        self.open_menu = None;
        cx.notify();
    }

    fn language_region_more_languages(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        show_message(
            &self.view,
            "可在 插件 设置中搜索 Language Pack 安装更多界面语言",
            cx,
        );
    }

    fn language_region_show_help(&mut self, cx: &mut Context<Self>) {
        show_message(
            &self.view,
            &format!(
                "区域设置文档: {}",
                super::tr(cx, "settings.language_region.help_url")
            ),
            cx,
        );
    }

    fn value(&self, key: &str) -> Option<String> {
        match key {
            "language" => Some(self.language.clone()),
            "region" => Some(self.region.clone()),
            _ => None,
        }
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
        let open = self.open_menu == Some(menu);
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
}

impl OwnedPageState for LanguageRegionUiState {
    const PAGE_ID: &'static str = "system-settings.language-region";
    const KEY_PREFIX: &'static str = PREFIX;

    fn is_dirty(&self, _cx: &App) -> bool {
        self.region != self.baseline_region || self.language != self.baseline_language
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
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

    fn mark_saved(&mut self, _cx: &App) {
        self.baseline_region = self.region.clone();
        self.baseline_language = self.language.clone();
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.reload();
        cx.notify();
    }

    fn after_apply(
        &mut self,
        application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(application) = application
            && self.language != self.baseline_language
        {
            crate::api::design::appearance::set_language(application, Some(&self.language), cx)?;
        }
        self.mark_saved(cx);
        Ok(())
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = self;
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

        let line = |text: &str| {
            div()
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(s.text_secondary)
                .child(text.to_string())
        };
        let hint = div().pl(px(66.)).child(
            div()
                .id("settings-language-region-hint")
                .test_support()
                .w(px(530.))
                .flex()
                .flex_col()
                .child(div().h(px(15.)).flex().items_start().child(line(
                    super::tr(cx, "settings.language_region.hint_line_1").as_ref(),
                )))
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
    state: &LanguageRegionUiState,
    menu: OpenMenu,
    width: f32,
    s: &Settings,
    cx: &mut Context<LanguageRegionUiState>,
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
            let locales = state
                .application
                .as_ref()
                .map(crate::api::design::appearance::available_languages)
                .unwrap_or_else(|| vec!["zh-CN".to_string(), "en-US".to_string()]);
            let current = &state.language;
            for locale in locales {
                let selected = &locale == current;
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
            let current = &state.region;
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

impl SettingsPagesHost {
    pub fn language_region_value(&self, key: &str, cx: &App) -> Option<String> {
        self.owned_page_state::<LanguageRegionUiState>(cx)
            .value(key)
    }

    pub fn language_region_is_dirty(&self, cx: &App) -> bool {
        self.owned_page_state::<LanguageRegionUiState>(cx)
            .is_dirty(cx)
    }

    pub fn language_region_open_menu(&self, cx: &App) -> Option<&'static str> {
        match self.owned_page_state::<LanguageRegionUiState>(cx).open_menu {
            Some(OpenMenu::Language) => Some("language"),
            Some(OpenMenu::Region) => Some("region"),
            None => None,
        }
    }
}
