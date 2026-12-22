//! 设置窗口「路径导航」页（`editor.general.breadcrumbs`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的 `BreadcrumbsConfigurable.java` /
//! `BreadcrumbsConfigurableUI.kt` / `EditorSettingsExternalizable.java` /
//! `BreadcrumbsProvider.java`（本机 OSS 2027.1 `intellij.platform.ide.impl.jar` 类常量池一致）：
//! - 顶部 `Show breadcrumbs` 复选框（`显示路径导航`，绑定 `show_breadcrumbs`，默认 `true`）；
//! - 缩进 24px 的 `Placement:` 行：`顶部`（`show_breadcrumbs_above=true`）/ `底部`（`false`，
//!   默认底部）两个互斥单选；仅当 Show 勾选时启用；
//! - 缩进 24px 的 `Languages:` 标签 + 7 个语言复选框 3 列网格（列优先 `rowCount = ceil(N/3)`：
//!   第 1 行 HTML/Markdown/YAML，第 2 行 Java/XHTML，第 3 行 JSON/XML；列起点 rel x=24/142/289，
//!   行顶 rel y=87/116/145，行距 29；仅当 Show 勾选时启用）；
//! - 顶部对齐无缩进的 `Manage colors` 链接（`管理颜色`，rel (0,182)，始终可用），点击经
//!   `cx.defer` 导航到 `editor.colors`（对齐 `ColorAndFontOptions.selectOrEditColor` 跳转
//!   `GeneralColorsPage` 的入口；keyide 尚未接线真正的 `Breadcrumbs//Current` 颜色项搜索）；
//! - 禁用态：仅 `show=false` 时禁用 Placement 标签/单选、Languages 标签/7 个复选框；颜色沿用
//!   `controls` 既有禁用令牌（`text_disabled` / `control_disabled_bg` / `scope_icon`）；
//! - 语言列表按参考截图 7 项且默认全部未勾选：源码中 HTML/XHTML/XML/JSON/Markdown/YAML 的
//!   provider `isShownByDefault()` 为 false，Java 依赖 `UISettings.showMembersInNavigationBar`
//!   （源码默认 true，但参考截图为未勾选，按规格 §1/§5.3/§7 决策采用参考图默认 false）。
//!
//! 布局对照 `.scratch/idea-ref/settings/editor.general.breadcrumbs.png`（884×692，Islands Dark，
//! 页面原点 (272,85)、尺寸 596×540）：所有控件按规格 §4/§5.3 的页面相对坐标绝对定位；
//! 页面无说明文字、无帮助段落、无滚动条。
//!
//! 持久化（全部 Application scope，owner = `generic::STORAGE_PREFIX`，raw key + schema 校验）：
//! - `idea.settings.editor.general.breadcrumbs.show_breadcrumbs`：bool，默认 `true`；
//! - `idea.settings.editor.general.breadcrumbs.show_breadcrumbs_above`：bool，默认 `false`
//!   （`true`=顶部，`false`=底部）；
//! - `idea.settings.editor.general.breadcrumbs.language_overrides`：JSON 对象
//!   `{"<languageId>": bool}`，默认 `{}`；稀疏保存（只写相对 baseline 变化的已知语言，把已存
//!   true 改回未勾选时显式写入 `false` 而不删键）；未知语言 ID 键原样保留；语言 ID 为
//!   `HTML` / `JAVA` / `JSON` / `Markdown` / `XHTML` / `XML` / `YAML`。
//!
//! Apply 只返回相对 baseline 变化的键；禁用块中的草稿（先改语言再取消 Show）仍计入 dirty 并
//! 参与 Apply（对齐源码 `DialogPanel.apply/isModified` 未使用 `applyIfEnabled`）；`discard`/
//! `reload` 重读持久化并重置 baseline。
//!
//! 未接线边界（登记而非占位实现）：keyide 当前没有面包屑渲染器、`BreadcrumbsProvider` 扩展点/
//! 语言 provider 注册或 per-language 开关消费者；本页只负责真实控件、草稿、校验、持久化与
//! 导航，不伪造运行时联动或颜色编辑项。
//!
//! 测试观察字段（`SettingsPagesHost::breadcrumbs_value`）：
//! - `"show"`：`"true"` / `"false"`；
//! - `"placement"`：`"top"` / `"bottom"`；
//! - `"language:{id}"`：`"true"` / `"false"`；`{id}` 接受语言 ID（`HTML`/`JAVA`/`JSON`/
//!   `Markdown`/`XHTML`/`XML`/`YAML`，大小写不敏感）或小写 slug（`html`/`java`/`json`/
//!   `markdown`/`xhtml`/`xml`/`yaml`）；未知语言返回 `None`。

use std::collections::BTreeMap;

use crate::api::design::Settings;
use crate::api::kit::component::input::InputState;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.general.breadcrumbs");
const KEY_SHOW_BREADCRUMBS: &str = "show_breadcrumbs";
const KEY_SHOW_BREADCRUMBS_ABOVE: &str = "show_breadcrumbs_above";
const KEY_LANGUAGE_OVERRIDES: &str = "language_overrides";

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const SHOW_LABEL: &str = "显示路径导航";
const PLACEMENT_LABEL: &str = "放置:";
const PLACEMENT_TOP_LABEL: &str = "顶部";
const PLACEMENT_BOTTOM_LABEL: &str = "底部";
const LANGUAGES_LABEL: &str = "语言:";
const MANAGE_COLORS_LABEL: &str = "管理颜色";
const MANAGE_COLORS_TARGET_PAGE: &str = "editor.colors";

/// 语言列表（源码 `StringUtil.naturalCompare` 排序后的 7 项；显示名与语言 ID 对齐参考图）。
const LANGUAGE_COUNT: usize = 7;

struct LanguageDescriptor {
    display: String,
    id: String,
    slug: String,
}

const LANGUAGE_LABEL_KEYS: [&str; LANGUAGE_COUNT] = [
    "settings.breadcrumbs.lang.0",
    "settings.breadcrumbs.lang.1",
    "settings.breadcrumbs.lang.2",
    "settings.breadcrumbs.lang.3",
    "settings.breadcrumbs.lang.4",
    "settings.breadcrumbs.lang.5",
    "settings.breadcrumbs.lang.6",
];

fn languages(cx: &App) -> Vec<LanguageDescriptor> {
    LANGUAGE_LABEL_KEYS
        .iter()
        .map(|key| {
            let display = super::tr(cx, key).to_string();
            let slug = display.to_ascii_lowercase();
            let id = display.to_ascii_uppercase();
            LanguageDescriptor { display, id, slug }
        })
        .collect()
}

/// 列优先网格映射（`BreadcrumbsConfigurableUI.kt` 的 `rowCount=(N+2)/3`、
/// `sortedList[i + rowCount * j]`；索引指向 `LANGUAGES`）。
const LANGUAGE_GRID: [[Option<usize>; 3]; 3] = [
    [Some(0), Some(3), Some(6)],
    [Some(1), Some(4), None],
    [Some(2), Some(5), None],
];
const LANGUAGE_COLUMN_LEFT: [f32; 3] = [24., 142., 289.];
const LANGUAGE_ROW_TOP: [f32; 3] = [87., 116., 145.];

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_overrides(settings: Option<&SettingsService>) -> BTreeMap<String, bool> {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_LANGUAGE_OVERRIDES)).ok())
        .and_then(|value| value.as_object().cloned())
        .map(|object| {
            object
                .into_iter()
                .filter_map(|(language_id, value)| {
                    value.as_bool().map(|enabled| (language_id, enabled))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn effective_languages(
    overrides: &BTreeMap<String, bool>,
    languages: &[LanguageDescriptor],
) -> [bool; LANGUAGE_COUNT] {
    let mut states = [false; LANGUAGE_COUNT];
    for (index, language) in languages.iter().enumerate() {
        // 参考截图 7 项默认全部未勾选（规格 §1/§5.3/§7）；有覆盖键则取覆盖值。
        states[index] = overrides
            .get(language.id.as_str())
            .copied()
            .unwrap_or(false);
    }
    states
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for (key, default) in [
        (KEY_SHOW_BREADCRUMBS, true),
        (KEY_SHOW_BREADCRUMBS_ABOVE, false),
    ] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Bool(default),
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
        storage_key(KEY_LANGUAGE_OVERRIDES),
        owner,
        SettingScope::Application,
        Value::Object(Map::new()),
        |value| {
            let Some(overrides) = value.as_object() else {
                return Err("语言覆盖设置需要对象".to_string());
            };
            for (language_id, enabled) in overrides {
                if !enabled.is_boolean() {
                    return Err(format!("语言 {language_id} 的路径导航显示设置需要布尔值"));
                }
            }
            Ok(())
        },
    );
}

/// 路径导航页草稿状态（无文本输入；各布尔草稿与 baseline 分离用于脏态/只写变化）。
pub(super) struct BreadcrumbsUiState {
    show: bool,
    baseline_show: bool,
    above: bool,
    baseline_above: bool,
    overrides: BTreeMap<String, bool>,
    language_ids: Vec<String>,
    language_slugs: Vec<String>,
    languages: [bool; LANGUAGE_COUNT],
    baseline_languages: [bool; LANGUAGE_COUNT],
}

impl BreadcrumbsUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        register_schema(settings);
        let _ = window;
        let descriptors = languages(cx);
        let language_ids = descriptors.iter().map(|item| item.id.clone()).collect();
        let language_slugs = descriptors.iter().map(|item| item.slug.clone()).collect();
        let show = load_bool(settings, KEY_SHOW_BREADCRUMBS, true);
        let above = load_bool(settings, KEY_SHOW_BREADCRUMBS_ABOVE, false);
        let overrides = load_overrides(settings);
        let languages = effective_languages(&overrides, &descriptors);
        Self {
            show,
            baseline_show: show,
            above,
            baseline_above: above,
            overrides,
            language_ids,
            language_slugs,
            languages,
            baseline_languages: languages,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        Vec::new()
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        let _ = cx;
        self.show != self.baseline_show
            || self.above != self.baseline_above
            || self.languages != self.baseline_languages
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let _ = cx;
        Ok(())
    }

    /// 当前草稿相对 baseline 发生变化时需要写入的语言覆盖映射；无变化返回 `None`。
    /// 克隆既有存储以保留未知语言键；仅把发生变化的已知语言写入新 bool（含显式 `false`）。
    fn updated_overrides(&self) -> Option<BTreeMap<String, bool>> {
        if self.languages == self.baseline_languages {
            return None;
        }
        let mut overrides = self.overrides.clone();
        for (index, language_id) in self.language_ids.iter().enumerate() {
            if self.languages[index] != self.baseline_languages[index] {
                overrides.insert(language_id.clone(), self.languages[index]);
            }
        }
        Some(overrides)
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let _ = cx;
        let mut updates = Vec::new();
        if self.show != self.baseline_show {
            updates.push((
                storage_key(KEY_SHOW_BREADCRUMBS),
                SettingScope::Application,
                Value::Bool(self.show),
            ));
        }
        if self.above != self.baseline_above {
            updates.push((
                storage_key(KEY_SHOW_BREADCRUMBS_ABOVE),
                SettingScope::Application,
                Value::Bool(self.above),
            ));
        }
        if let Some(overrides) = self.updated_overrides() {
            let mut map = Map::new();
            for (language_id, enabled) in overrides {
                map.insert(language_id, Value::Bool(enabled));
            }
            updates.push((
                storage_key(KEY_LANGUAGE_OVERRIDES),
                SettingScope::Application,
                Value::Object(map),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let _ = cx;
        if let Some(overrides) = self.updated_overrides() {
            self.overrides = overrides;
        }
        self.baseline_show = self.show;
        self.baseline_above = self.above;
        self.baseline_languages = self.languages;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        let _ = window;
        let descriptors = languages(cx);
        self.language_ids = descriptors.iter().map(|item| item.id.clone()).collect();
        self.language_slugs = descriptors.iter().map(|item| item.slug.clone()).collect();
        self.show = load_bool(settings, KEY_SHOW_BREADCRUMBS, true);
        self.baseline_show = self.show;
        self.above = load_bool(settings, KEY_SHOW_BREADCRUMBS_ABOVE, false);
        self.baseline_above = self.above;
        self.overrides = load_overrides(settings);
        self.languages = effective_languages(&self.overrides, &descriptors);
        self.baseline_languages = self.languages;
    }
}

pub(super) fn watch_inputs(
    state: &BreadcrumbsUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    let _ = (state, cx);
    Vec::new()
}

fn text_label(
    id: &'static str,
    text: &'static str,
    left: f32,
    top: f32,
    color: Hsla,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(16.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

impl SettingsPagesHost {
    pub(super) fn breadcrumbs_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> BreadcrumbsUiState {
        BreadcrumbsUiState::new(settings, window, cx)
    }

    fn breadcrumbs_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn breadcrumbs_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.breadcrumbs_settings();
        self.breadcrumbs_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn breadcrumbs_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.breadcrumbs_ui.build_updates(cx)
    }

    pub(super) fn breadcrumbs_mark_saved(&mut self, cx: &App) {
        self.breadcrumbs_ui.mark_saved(cx);
    }

    pub(super) fn breadcrumbs_dirty(&self, cx: &App) -> bool {
        self.breadcrumbs_ui.is_dirty(cx)
    }

    pub(super) fn breadcrumbs_validate(&self, cx: &App) -> Result<(), String> {
        self.breadcrumbs_ui.validate(cx)
    }

    pub fn breadcrumbs_is_dirty(&self, cx: &App) -> bool {
        self.breadcrumbs_ui.is_dirty(cx)
    }

    /// 测试/宿主观察草稿值：`show`、`placement`、`language:{id}`（字段约定见模块文档）。
    pub fn breadcrumbs_value(&self, field: &str) -> Option<String> {
        let state = &self.breadcrumbs_ui;
        match field {
            "show" => Some(state.show.to_string()),
            "placement" => Some(if state.above { "top" } else { "bottom" }.to_string()),
            _ => field.strip_prefix("language:").and_then(|language| {
                let language = language.trim();
                (0..state.language_ids.len())
                    .find(|index| {
                        state.language_ids[*index].eq_ignore_ascii_case(language)
                            || state.language_slugs[*index].eq_ignore_ascii_case(language)
                    })
                    .map(|index| state.languages[index].to_string())
            }),
        }
    }

    fn breadcrumbs_toggle_show(&mut self, cx: &mut Context<Self>) {
        self.breadcrumbs_ui.show = !self.breadcrumbs_ui.show;
        cx.notify();
    }

    fn breadcrumbs_set_above(&mut self, above: bool, cx: &mut Context<Self>) {
        if !self.breadcrumbs_ui.show {
            return;
        }
        if self.breadcrumbs_ui.above != above {
            self.breadcrumbs_ui.above = above;
            cx.notify();
        }
    }

    fn breadcrumbs_toggle_language(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.breadcrumbs_ui.show || index >= LANGUAGE_COUNT {
            return;
        }
        self.breadcrumbs_ui.languages[index] = !self.breadcrumbs_ui.languages[index];
        cx.notify();
    }

    fn breadcrumbs_manage_colors(&mut self, cx: &mut Context<Self>) {
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page(MANAGE_COLORS_TARGET_PAGE, true, cx);
            });
        });
    }

    pub(super) fn breadcrumbs_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.breadcrumbs_ui;
        let show = state.show;
        let above = state.above;
        let language_states = state.languages;
        let indent_color = if show { s.text } else { s.text_disabled };

        // ---------- 顶部 Show breadcrumbs ----------
        let show_checkbox = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(16.))
                .h(px(16.))
                .flex()
                .child(controls::checkbox_box(
                    "settings-breadcrumbs-show",
                    show,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.breadcrumbs_toggle_show(cx));
                    },
                ))
        };
        let show_label = text_label(
            "settings-breadcrumbs-show-label",
            SHOW_LABEL,
            24.,
            0.,
            s.text,
        );

        // ---------- Placement 行（缩进 24px，show 关闭时禁用） ----------
        let placement_label = div()
            .id("settings-breadcrumbs-placement-label")
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(29.))
            .w(px(78.))
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(indent_color)
            .whitespace_nowrap()
            .child(PLACEMENT_LABEL);
        let placement_top = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(102.))
                .top(px(29.))
                .w(px(16.))
                .h(px(16.))
                .flex()
                .child(controls::radio_button(
                    "settings-breadcrumbs-placement-top",
                    above,
                    show,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.breadcrumbs_set_above(true, cx));
                    },
                ))
        };
        let placement_top_label = text_label(
            "settings-breadcrumbs-placement-top-label",
            PLACEMENT_TOP_LABEL,
            126.,
            29.,
            indent_color,
        );
        let placement_bottom = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(165.))
                .top(px(29.))
                .w(px(16.))
                .h(px(16.))
                .flex()
                .child(controls::radio_button(
                    "settings-breadcrumbs-placement-bottom",
                    !above,
                    show,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.breadcrumbs_set_above(false, cx));
                    },
                ))
        };
        let placement_bottom_label = text_label(
            "settings-breadcrumbs-placement-bottom-label",
            PLACEMENT_BOTTOM_LABEL,
            189.,
            29.,
            indent_color,
        );

        // ---------- Languages 标签与 3 列网格（缩进 24px，show 关闭时禁用） ----------
        let languages_label = text_label(
            "settings-breadcrumbs-languages-label",
            LANGUAGES_LABEL,
            24.,
            58.,
            indent_color,
        );

        let mut page = div()
            .id("settings-breadcrumbs-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(show_checkbox)
            .child(show_label)
            .child(placement_label)
            .child(placement_top)
            .child(placement_top_label)
            .child(placement_bottom)
            .child(placement_bottom_label)
            .child(languages_label);

        let language_defs = languages(cx);
        for (row_index, row) in LANGUAGE_GRID.iter().enumerate() {
            for (column_index, slot) in row.iter().enumerate() {
                let Some(language_index) = *slot else {
                    continue;
                };
                let language = &language_defs[language_index];
                let left = LANGUAGE_COLUMN_LEFT[column_index];
                let top = LANGUAGE_ROW_TOP[row_index];
                let weak = cx.weak_entity();
                let checkbox = div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(16.))
                    .h(px(16.))
                    .flex()
                    .child(controls::checkbox_box(
                        format!("settings-breadcrumbs-language-{}", language.slug),
                        language_states[language_index],
                        show,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.breadcrumbs_toggle_language(language_index, cx);
                            });
                        },
                    ));
                let label = div()
                    .id(format!(
                        "settings-breadcrumbs-language-{}-label",
                        language.slug
                    ))
                    .test_support()
                    .absolute()
                    .left(px(left + 24.))
                    .top(px(top))
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(indent_color)
                    .whitespace_nowrap()
                    .child(language.display.clone());
                page = page.child(checkbox).child(label);
            }
        }

        // ---------- Manage colors 链接（无缩进，始终可用；点击导航到 editor.colors） ----------
        let manage_colors = div()
            .id("settings-breadcrumbs-manage-colors")
            .aria_label(MANAGE_COLORS_LABEL)
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(182.))
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.link)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|style| style.text_color(s.link_hover))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.breadcrumbs_manage_colors(cx)))
            .child(MANAGE_COLORS_LABEL);

        page.child(manage_colors).into_any_element()
    }
}
