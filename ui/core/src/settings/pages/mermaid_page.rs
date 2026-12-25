//! 设置窗口「Mermaid」页（`language.mermaid`，源码真值实现）。
//!
//! 规格来自 `.scratch/specs/language-mermaid.md` 与本机 Community `mermaid.jar` 字节码
//! （`MermaidSettingsConfigurable` / `MermaidSettingsState` / `MermaidBundle`）：
//! - `MermaidSettingsConfigurable` 是应用级 `BoundSearchableConfigurable`，页面只有一行
//!   `Theme:`（中文 `主题:`）枚举下拉，6 项顺序固定为
//!   `Follow IDE / Default / Neutral / Dark / Forest / Base`，默认 `Follow IDE`；
//! - 源码 `Theme.value` 为 `follow-ide/default/neutral/dark/forest/base`；中文语言包不翻译
//!   枚举显示名，选项文本保持英文；
//! - 无启用复选框、无最大宽度、无说明文字、无页面内重置按钮；IsModified 仅比较当前选择与
//!   已保存值，Apply 只写主题键，Reset/放弃恢复已保存值，不立即写盘。
//!
//! 持久化：应用级 raw key `idea.settings.language.mermaid.theme`，值使用源码 `Theme.value`
//! 字符串；旧中文值或未知值在校验读取失败时回退 `follow-ide`，不读取/改写旧 `enabled`/
//! `max_width` 键。keyide 目前没有 Mermaid 渲染器或 Markdown 预览消费者，本页只负责真实
//! 控件、草稿与持久化，不伪造图表刷新；参考环境插件禁用，精确像素宽度按 UI DSL 推导，
//! 待可用参考图复核。

use crate::api::design::Settings;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPagesHost, widgets};

const PAGE: &str = "language.mermaid";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("language.mermaid");
const STORAGE_KEY: &str = keyide_platform::product_settings_key_prefix!("language.mermaid.theme");
const THEME_FIELD: &str = "theme";

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const COMBO_WIDTH: f32 = 116.;
const ROW_TOP: f32 = 6.;
const MENU_TOP: f32 = 29.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MermaidTheme {
    FollowIde,
    Default,
    Neutral,
    Dark,
    Forest,
    Base,
}

impl MermaidTheme {
    const ALL: [Self; 6] = [
        Self::FollowIde,
        Self::Default,
        Self::Neutral,
        Self::Dark,
        Self::Forest,
        Self::Base,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::FollowIde => "Follow IDE",
            Self::Default => "Default",
            Self::Neutral => "Neutral",
            Self::Dark => "Dark",
            Self::Forest => "Forest",
            Self::Base => "Base",
        }
    }

    const fn storage_value(self) -> &'static str {
        match self {
            Self::FollowIde => "follow-ide",
            Self::Default => "default",
            Self::Neutral => "neutral",
            Self::Dark => "dark",
            Self::Forest => "forest",
            Self::Base => "base",
        }
    }

    fn from_storage(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.storage_value() == value)
    }

    fn option_id(self) -> String {
        format!("settings-mermaid-theme-option-{}", self.storage_value())
    }
}

const THEME_VALUES: &[&str] = &["follow-ide", "default", "neutral", "dark", "forest", "base"];

fn load_theme(keys: &RawKeySet, settings: Option<&SettingsService>) -> MermaidTheme {
    keys.load_all(settings)
        .get(THEME_FIELD)
        .and_then(Value::as_str)
        .and_then(MermaidTheme::from_storage)
        .unwrap_or(MermaidTheme::FollowIde)
}

pub(super) struct MermaidUiState {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    draft: MermaidTheme,
    baseline: MermaidTheme,
    open_menu: bool,
    menu_focus: FocusHandle,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<MermaidUiState> {
    OwnedPage::new(cx, |cx| {
        let keys = RawKeySet::new(PREFIX).choice(
            THEME_FIELD,
            SettingScope::Application,
            MermaidTheme::FollowIde.storage_value(),
            THEME_VALUES,
        );
        let _ = keys.register(init.settings.as_ref());
        let draft = load_theme(&keys, init.settings.as_ref());
        MermaidUiState {
            keys,
            settings: init.settings.clone(),
            draft,
            baseline: draft,
            open_menu: false,
            menu_focus: cx.focus_handle(),
        }
    })
}

impl MermaidUiState {
    fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu {
            self.open_menu = false;
        } else {
            self.open_menu = true;
            window.focus(&self.menu_focus, cx);
        }
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.open_menu {
            self.open_menu = false;
            cx.notify();
        }
    }

    fn select_theme(&mut self, theme: MermaidTheme, cx: &mut Context<Self>) {
        self.draft = theme;
        self.open_menu = false;
        cx.notify();
    }
}

impl OwnedPageState for MermaidUiState {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(PAGE_WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn is_dirty(&self, _cx: &App) -> bool {
        self.draft != self.baseline
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        if self.draft == self.baseline {
            return Vec::new();
        }
        vec![(
            STORAGE_KEY.to_string(),
            SettingScope::Application,
            Value::String(self.draft.storage_value().to_string()),
        )]
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.baseline = self.draft;
        self.open_menu = false;
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let theme = load_theme(&self.keys, self.settings.as_ref());
        self.draft = theme;
        self.baseline = theme;
        self.open_menu = false;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let current = self.draft;
        let open = self.open_menu;
        let mut page = div()
            .id("settings-language-mermaid-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .track_focus(&self.menu_focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.open_menu {
                    page.open_menu = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }));

        if open {
            page = page.child(widgets::popup_backdrop(
                "settings-mermaid-theme-backdrop",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                cx.listener(|page, _: &ClickEvent, _, cx| page.close_menu(cx)),
            ));
        }

        let combo = controls::combo_box(
            "settings-mermaid-theme",
            current.label(),
            None,
            COMBO_WIDTH,
            true,
            s,
            cx.listener(|page, _: &ClickEvent, window, cx| page.toggle_menu(window, cx)),
        );
        let mut combo_column = div()
            .id("settings-mermaid-theme-combo-wrap")
            .test_support()
            .relative()
            .w(px(COMBO_WIDTH))
            .h(px(28.))
            .flex_none()
            .child(combo);
        if open {
            let items = MermaidTheme::ALL
                .iter()
                .map(|theme| widgets::MenuItem {
                    id: theme.option_id(),
                    label: theme.label().to_string(),
                    selected: *theme == current,
                })
                .collect();
            let weak = cx.weak_entity();
            combo_column = combo_column.child(widgets::popup_menu(
                "settings-mermaid-theme-menu",
                items,
                0.,
                MENU_TOP,
                COMBO_WIDTH,
                s,
                move |index, _, cx| {
                    let theme = MermaidTheme::ALL[index];
                    let _ = weak.update(cx, |page, cx| page.select_theme(theme, cx));
                },
            ));
        }

        let row = div()
            .id("settings-mermaid-theme-row")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(ROW_TOP))
            .w_full()
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .id("settings-mermaid-theme-label")
                    .aria_label("主题:")
                    .test_support()
                    .flex_none()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .whitespace_nowrap()
                    .child("主题:"),
            )
            .child(combo_column);
        page.child(row).into_any_element()
    }
}
