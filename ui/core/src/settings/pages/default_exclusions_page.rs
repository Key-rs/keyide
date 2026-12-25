//! Community AnalysisIgnoreDefaultsConfigurable: sorted patterns with an inline editor.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, IntoElement as _,
    ParentElement as _, Styled as _, Subscription, Window, div, px,
};
use keyide_platform::language::analysis_exclusions::{self, KEY};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use std::collections::BTreeSet;

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, widgets};
use crate::design::Settings;

const PAGE: &str = "language.default-exclusions";
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 515.;
const BAR: f32 = 26.;

fn id(field: &str) -> String {
    format!("settings-default-exclusions-{field}")
}

struct Edit {
    old: Option<String>,
    error: Option<&'static str>,
}

struct ExclusionsPage {
    settings: Option<SettingsService>,
    chinese: bool,
    saved: BTreeSet<String>,
    patterns: BTreeSet<String>,
    selection: Option<String>,
    edit: Option<Edit>,
    input: Entity<InputState>,
    _events: Subscription,
}

fn read_patterns(settings: Option<&SettingsService>) -> BTreeSet<String> {
    settings
        .map(analysis_exclusions::load_patterns)
        .unwrap_or_else(analysis_exclusions::default_patterns)
        .into_iter()
        .collect()
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let settings = init
            .application
            .as_ref()
            .map(|app| app.settings_service().clone());
        let saved = read_patterns(settings.as_ref());
        let input = cx.new(|cx| InputState::new(window, cx));
        let events = cx.subscribe_in(
            &input,
            window,
            |page: &mut ExclusionsPage, _, event: &InputEvent, _, cx| match event {
                InputEvent::PressEnter { .. } => page.submit(cx),
                InputEvent::Change => {
                    if let Some(edit) = &mut page.edit
                        && edit.error.take().is_some()
                    {
                        cx.notify();
                    }
                }
                _ => {}
            },
        );
        ExclusionsPage {
            settings,
            chinese: init
                .application
                .as_ref()
                .is_none_or(|app| app.i18n().locale().starts_with("zh")),
            patterns: saved.clone(),
            saved,
            selection: None,
            edit: None,
            input,
            _events: events,
        }
    })
}

impl ExclusionsPage {
    fn text(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.chinese { zh } else { en }
    }

    fn begin(&mut self, old: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(old.as_deref().unwrap_or_default(), window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.edit = Some(Edit { old, error: None });
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        if let Some(pattern) = self.selection.take() {
            self.patterns.remove(&pattern);
            self.selection = self
                .patterns
                .range(pattern..)
                .next()
                .or_else(|| self.patterns.last())
                .cloned();
            cx.notify();
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(Edit { old, .. }) = &self.edit else {
            return;
        };
        let value = self.input.read(cx).value().to_string();
        let error = if !analysis_exclusions::validate_pattern(&value) {
            Some(self.text(
                "不支持此排除模式",
                "This exclusion pattern is not supported",
            ))
        } else if old.as_deref() != Some(value.as_str()) && self.patterns.contains(&value) {
            Some(self.text("模式已存在", "Pattern already exists"))
        } else {
            None
        };
        if let Some(error) = error {
            self.edit.as_mut().unwrap().error = Some(error);
        } else {
            if let Some(old) = self.edit.take().and_then(|edit| edit.old) {
                self.patterns.remove(&old);
            }
            self.patterns.insert(value.clone());
            self.selection = Some(value);
        }
        cx.notify();
    }
}

impl OwnedPageState for ExclusionsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = KEY;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.input.clone()]
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.patterns != self.saved
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        vec![(KEY.into(), SettingScope::Application, json!(self.patterns))]
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved.clone_from(&self.patterns);
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = read_patterns(self.settings.as_ref());
        self.patterns.clone_from(&self.saved);
        self.selection = None;
        self.edit = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let idle = self.edit.is_none();
        let selected = idle && self.selection.is_some();
        let actions = vec![
            widgets::icon_button(
                id("add"),
                "Add Pattern",
                widgets::PLUS_SVG,
                0.,
                0.,
                BAR,
                BAR,
                14.,
                idle,
                s,
                cx.listener(|page, _, window, cx| page.begin(None, window, cx)),
            ),
            widgets::icon_button(
                id("remove"),
                "Remove Pattern",
                widgets::MINUS_SVG,
                BAR,
                0.,
                BAR,
                BAR,
                14.,
                selected,
                s,
                cx.listener(|page, _, _, cx| page.remove(cx)),
            ),
            widgets::icon_button(
                id("edit"),
                "Edit Pattern",
                widgets::PENCIL_SVG,
                2. * BAR,
                0.,
                BAR,
                BAR,
                14.,
                selected,
                s,
                cx.listener(|page, _, window, cx| page.begin(page.selection.clone(), window, cx)),
            ),
        ];
        let width = WIDTH - 2.;
        let mut contents = vec![widgets::toolbar(
            id("toolbar"),
            0.,
            0.,
            width,
            BAR,
            s,
            actions,
        )];
        let mut top = BAR;
        if let Some(edit) = &self.edit {
            contents.extend([
                widgets::input_box(
                    id("input"),
                    &self.input,
                    "Exclusion pattern",
                    3.,
                    top + 2.,
                    width - 60.,
                    28.,
                    true,
                    s,
                ),
                widgets::icon_button(
                    id("accept"),
                    "Save Pattern",
                    widgets::CHECK_SVG,
                    width - 54.,
                    top + 2.,
                    26.,
                    28.,
                    14.,
                    true,
                    s,
                    cx.listener(|page, _, _, cx| page.submit(cx)),
                ),
                widgets::icon_button(
                    id("cancel"),
                    "Cancel Pattern Editing",
                    widgets::CLOSE_SVG,
                    width - 28.,
                    top + 2.,
                    26.,
                    28.,
                    14.,
                    true,
                    s,
                    cx.listener(|page, _, _, cx| {
                        page.edit = None;
                        cx.notify();
                    }),
                ),
            ]);
            top += 32.;
            if let Some(error) = edit.error {
                contents.push(widgets::label_box(
                    id("error"),
                    error,
                    5.,
                    top,
                    width - 10.,
                    17.,
                    s,
                    s.error,
                    widgets::TEXT_SIZE,
                ));
                top += 18.;
            }
        }
        let rows = self
            .patterns
            .iter()
            .enumerate()
            .map(|(index, pattern)| {
                let current = self.selection.as_ref() == Some(pattern);
                let pattern = pattern.clone();
                widgets::list_row(
                    id(&format!("row-{pattern}")),
                    0.,
                    index as f32 * widgets::ROW_HEIGHT,
                    width,
                    widgets::ROW_HEIGHT,
                    current,
                    idle,
                    s,
                    cx.listener({
                        let pattern = pattern.clone();
                        move |page, event: &ClickEvent, window, cx| {
                            page.selection = Some(pattern.clone());
                            if event.click_count() == 2 {
                                page.begin(Some(pattern.clone()), window, cx);
                            }
                            cx.notify();
                        }
                    }),
                    vec![
                        div()
                            .pl(px(7.))
                            .text_size(px(widgets::TEXT_SIZE))
                            .text_color(s.text)
                            .child(pattern)
                            .into_any_element(),
                    ],
                )
            })
            .collect();
        contents.push(widgets::scroll_rows(
            id("scroll"),
            top,
            widgets::ROW_HEIGHT,
            rows,
        ));
        div()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT + 24.))
            .child(widgets::table_box(
                id("list"),
                0.,
                0.,
                WIDTH,
                HEIGHT,
                s,
                contents,
            ))
            .child(widgets::secondary_label(
                id("hint"),
                self.text(
                    "默认在分析和搜索时排除这些模式。",
                    "These patterns are excluded from analysis and search by default.",
                ),
                0.,
                HEIGHT + 5.,
                WIDTH,
                17.,
                s,
            ))
            .into_any_element()
    }
}
