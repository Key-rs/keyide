//! The Community language-injection table manages two independent configuration layers.
//! PSI providers (such as fenced Markdown blocks) do not consume these rule records.

use std::collections::BTreeSet;

use crate::api::kit::component::IndexPath;
use crate::api::kit::component::input::{Input, InputState, Textarea, TextareaState};
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::component::select::{SearchableVec, Select, SelectItem, SelectState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls;
use crate::design::Settings;
use keyide_platform::language::LanguageRegistry;
use keyide_platform::regex_support::Regex;
use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::serde_json::{self, Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::widgets::{self, DialogButtonSpec};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost};

const PAGE_ID: &str = "editor.language-injection";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("language-injection");
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 540.;
const TABLE_H: f32 = 523.;
const BODY_Y: f32 = 51.;
const BODY_H: f32 = 471.;
const ROW_H: f32 = 28.;
const NAME_X: f32 = 28.;
const LANGUAGE_X: f32 = 103.;
const SCOPE_X: f32 = 260.;
const HEADER_W: f32 = 335.;
const EMPTY: &str = "未配置任何注入";
const ENGINE_UNAVAILABLE: &str = "规则仅保存为配置，编辑器不会执行这些注入。";
const DUPLICATE: &str = "此作用域已存在相同名称和语言的注入。";

const ENABLE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 2h12v12H2z M4.5 8l2.3 2.3 4.5-4.5" fill="none" stroke="black"/></svg>"#;
const DISABLE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 2h12v12H2z M5 8h6" fill="none" stroke="black"/></svg>"#;
const MOVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 5v4h4 M3 9l6-6 M13 11V7H9 M13 7l-6 6" fill="none" stroke="black"/></svg>"#;
const IMPORT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2v7 M5 6l3 3 3-3 M3 10v4h10v-4" fill="none" stroke="black"/></svg>"#;
const EXPORT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M7 9l6-6 M9 3h4v4 M11 9v4H3V5h4" fill="none" stroke="black"/></svg>"#;

fn id(suffix: &str) -> SharedString {
    format!("settings-editor-language-injection-{suffix}").into()
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Layer {
    Ide,
    Project,
}

impl Layer {
    const ALL: [Self; 2] = [Self::Ide, Self::Project];

    fn field(self) -> &'static str {
        match self {
            Self::Ide => "ide_injections",
            Self::Project => "project_injections",
        }
    }

    fn scope(self) -> SettingScope {
        match self {
            Self::Ide => SettingScope::Application,
            Self::Project => SettingScope::Project,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ide => "IDE",
            Self::Project => "项目",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Ide => Self::Project,
            Self::Project => Self::Ide,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde")]
struct Rule {
    display_name: String,
    language: String,
    prefix: String,
    suffix: String,
    value_pattern: String,
    single_file: bool,
    places: Vec<Place>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde")]
struct Place {
    pattern: String,
    enabled: bool,
}

impl Rule {
    fn identity(&self) -> (&str, &str) {
        (self.display_name.as_str(), self.language.as_str())
    }

    fn validate(&self) -> Result<(), String> {
        if self.display_name.trim().is_empty() || self.display_name.trim() != self.display_name {
            return Err("名称不得为空或包含首尾空白。".into());
        }
        if self.language.trim().is_empty() || self.language.trim() != self.language {
            return Err("请选择已注册的语言。".into());
        }
        if self.places.is_empty() {
            return Err("请填写至少一个位置模式。".into());
        }
        let mut patterns = BTreeSet::new();
        for place in &self.places {
            if place.pattern.trim().is_empty() || place.pattern.lines().count() != 1 {
                return Err("每行必须包含一个非空位置模式。".into());
            }
            if !patterns.insert(place.pattern.trim()) {
                return Err("位置模式不得重复。".into());
            }
        }
        if !self.value_pattern.is_empty() {
            let regex =
                Regex::new(&self.value_pattern).map_err(|_| "值模式不是有效的正则表达式。")?;
            if regex.captures_len() != 2 {
                return Err("值模式应包含一个捕获组。".into());
            }
        }
        Ok(())
    }

    fn enabled(&self) -> bool {
        self.places.iter().any(|place| place.enabled)
    }

    fn set_enabled(&mut self, enabled: bool) {
        for place in &mut self.places {
            place.enabled = enabled;
        }
    }
}

fn validate_list(value: &Value) -> Result<(), String> {
    let list = Vec::<Rule>::deserialize(value).map_err(|_| "无效的语言注入记录列表。")?;
    let mut names = BTreeSet::new();
    for rule in &list {
        rule.validate()?;
        if !names.insert(rule.identity()) {
            return Err(DUPLICATE.into());
        }
    }
    Ok(())
}

type Layers = [Vec<Rule>; 2];

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Row(Layer, usize);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Column {
    Name,
    Language,
    Scope,
}

#[derive(Clone, Copy)]
enum Edit {
    Add,
    Existing(Row),
    Copy(Row),
}

#[derive(Clone)]
struct LanguageChoice {
    id: String,
    name: SharedString,
}

impl SelectItem for LanguageChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.id
    }
}

struct RuleEditor {
    action: Edit,
    name: Entity<InputState>,
    language: Entity<SelectState<SearchableVec<LanguageChoice>>>,
    prefix: Entity<InputState>,
    suffix: Entity<InputState>,
    value_pattern: Entity<InputState>,
    places: Entity<TextareaState>,
    single_file: bool,
    error: Option<String>,
}

impl RuleEditor {
    fn read(&self, cx: &App) -> Rule {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let places = self.places.read(cx).value();
        Rule {
            display_name: self.name.read(cx).value().trim().into(),
            language: self
                .language
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_default(),
            prefix: text(&self.prefix),
            suffix: text(&self.suffix),
            value_pattern: text(&self.value_pattern),
            single_file: self.single_file,
            places: places
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| {
                    let (pattern, enabled) = if let Some(disabled) = line.strip_prefix('-') {
                        (disabled, false)
                    } else {
                        (line.strip_prefix('+').unwrap_or(line), true)
                    };
                    Place {
                        pattern: pattern.trim().into(),
                        enabled,
                    }
                })
                .collect(),
        }
    }
}

struct InjectionPage {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    languages: LanguageRegistry,
    initial: Layers,
    draft: Layers,
    has_project: bool,
    selected: BTreeSet<Row>,
    anchor: Option<Row>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    sort: (Column, bool),
    editor: Option<RuleEditor>,
    message: Option<String>,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let mut keys = RawKeySet::new(PREFIX);
        for layer in Layer::ALL {
            keys = keys.value(layer.field(), layer.scope(), json!([]), validate_list);
        }
        let settings = init.settings.clone();
        let message = keys.register(settings.as_ref()).err();
        let has_project = init.project.is_some();
        let initial = InjectionPage::load(&keys, settings.as_ref(), has_project);
        let languages = init
            .application
            .as_ref()
            .and_then(|app| app.services().get::<LanguageRegistry>())
            .map(|registry| (*registry).clone())
            .unwrap_or_default();
        InjectionPage {
            keys,
            settings,
            languages,
            draft: initial.clone(),
            initial,
            has_project,
            selected: BTreeSet::new(),
            anchor: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            sort: (Column::Name, true),
            editor: None,
            message,
        }
    })
}

impl InjectionPage {
    fn load(keys: &RawKeySet, settings: Option<&SettingsService>, has_project: bool) -> Layers {
        Layer::ALL.map(|layer| {
            if layer == Layer::Project && !has_project {
                return Vec::new();
            }
            settings
                .and_then(|s| {
                    s.get_raw_in(&keys.key_of(layer.field()), layer.scope())
                        .ok()
                        .flatten()
                })
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default()
        })
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<_> = Layer::ALL
            .into_iter()
            .flat_map(|layer| (0..self.draft[layer as usize].len()).map(move |i| Row(layer, i)))
            .collect();
        rows.sort_by(|a, b| {
            let (left, right) = (self.rule(*a), self.rule(*b));
            let order = match self.sort.0 {
                Column::Name => left.identity().cmp(&right.identity()),
                Column::Language => left.language.cmp(&right.language),
                Column::Scope => a.0.label().cmp(b.0.label()),
            };
            (if self.sort.1 { order } else { order.reverse() }).then(a.cmp(b))
        });
        rows
    }

    fn rule(&self, row: Row) -> &Rule {
        &self.draft[row.0 as usize][row.1]
    }

    fn rule_mut(&mut self, row: Row) -> &mut Rule {
        &mut self.draft[row.0 as usize][row.1]
    }

    fn select_only(&mut self, row: Row) {
        self.selected.clear();
        self.selected.insert(row);
        self.anchor = Some(row);
    }

    fn select(&mut self, row: Row, window: &Window) {
        let modifiers = window.modifiers();
        if modifiers.shift
            && let Some(anchor) = self.anchor
        {
            let rows = self.rows();
            let start = rows.iter().position(|item| *item == anchor).unwrap_or(0);
            let end = rows.iter().position(|item| *item == row).unwrap_or(start);
            self.selected = rows[start.min(end)..=start.max(end)]
                .iter()
                .copied()
                .collect();
        } else if modifiers.control || modifiers.platform {
            if !self.selected.remove(&row) {
                self.selected.insert(row);
            }
            self.anchor = Some(row);
        } else {
            self.select_only(row);
        }
    }

    fn selected_one(&self) -> Option<Row> {
        (self.selected.len() == 1)
            .then(|| self.selected.first().copied())
            .flatten()
    }

    fn remove_selected(&mut self) {
        for layer in Layer::ALL {
            let mut index = 0;
            self.draft[layer as usize].retain(|_| {
                let retain = !self.selected.contains(&Row(layer, index));
                index += 1;
                retain
            });
        }
        self.selected.clear();
        self.anchor = None;
    }

    fn set_selected_enabled(&mut self, enabled: bool) {
        for &Row(layer, index) in &self.selected {
            self.draft[layer as usize][index].set_enabled(enabled);
        }
    }

    fn move_target(&self) -> Option<Layer> {
        let source = self.selected.first()?.0;
        (self.has_project && self.selected.iter().all(|row| row.0 == source))
            .then(|| source.other())
    }

    fn move_selected(&mut self) {
        let Some(target) = self.move_target() else {
            return;
        };
        if self.selected.iter().any(|&row| {
            self.draft[target as usize]
                .iter()
                .any(|rule| rule.identity() == self.rule(row).identity())
        }) {
            self.message = Some(DUPLICATE.into());
            return;
        }
        let source = target.other();
        let first = self.draft[target as usize].len();
        let (ide, project) = self.draft.split_at_mut(1);
        let (from, to) = match source {
            Layer::Ide => (&mut ide[0], &mut project[0]),
            Layer::Project => (&mut project[0], &mut ide[0]),
        };
        // Remove from highest index so earlier indices remain valid, then restore source order.
        to.extend(self.selected.iter().rev().map(|row| from.remove(row.1)));
        to[first..].reverse();
        self.selected = (first..to.len()).map(|i| Row(target, i)).collect();
        self.anchor = self.selected.first().copied();
    }

    fn open_editor(&mut self, action: Edit, window: &mut Window, cx: &mut Context<Self>) {
        let rule = match action {
            Edit::Add => Rule {
                single_file: true,
                ..Rule::default()
            },
            Edit::Existing(row) | Edit::Copy(row) => self.rule(row).clone(),
        };
        let mut places = String::new();
        for place in rule.places {
            if !places.is_empty() {
                places.push('\n');
            }
            places.push_str(if place.enabled { "+ " } else { "- " });
            places.push_str(&place.pattern);
        }
        let mut input = |value| cx.new(|cx| InputState::new(window, cx).default_value(value));
        let name = input(rule.display_name);
        let prefix = input(rule.prefix);
        let suffix = input(rule.suffix);
        let value_pattern = input(rule.value_pattern);
        let mut choices = self.languages.descriptors();
        choices.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let selected = choices
            .iter()
            .position(|choice| choice.id == rule.language)
            .map(IndexPath::new);
        let choices: Vec<_> = choices
            .into_iter()
            .map(|choice| LanguageChoice {
                name: choice.name.into(),
                id: choice.id,
            })
            .collect();
        let language = cx.new(|cx| {
            SelectState::new(SearchableVec::new(choices), selected, window, cx).searchable(true)
        });
        let places = cx.new(|cx| TextareaState::new(window, cx).default_value(places));
        name.update(cx, |input, cx| input.focus(window, cx));
        self.editor = Some(RuleEditor {
            action,
            name,
            language,
            prefix,
            suffix,
            value_pattern,
            places,
            single_file: rule.single_file,
            error: None,
        });
        cx.notify();
    }

    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let candidate = editor.read(cx);
        let (layer, replace) = match editor.action {
            Edit::Add | Edit::Copy(_) => (Layer::Ide, None),
            Edit::Existing(Row(layer, index)) => (layer, Some(index)),
        };
        let list = &mut self.draft[layer as usize];
        let validation = candidate.validate().and_then(|()| {
            if self.languages.descriptor(&candidate.language).is_none() {
                return Err("请选择已注册的语言。".into());
            }
            if list.iter().enumerate().any(|(i, existing)| {
                Some(i) != replace && existing.identity() == candidate.identity()
            }) {
                return Err(DUPLICATE.into());
            }
            Ok(())
        });
        if let Err(error) = validation {
            editor.error = Some(error);
            cx.notify();
            return;
        }
        let index = if let Some(index) = replace {
            list[index] = candidate;
            index
        } else {
            list.push(candidate);
            list.len() - 1
        };
        self.select_only(Row(layer, index));
        self.close_editor(window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            if event.keystroke.key == "escape" {
                self.close_editor(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        if event.keystroke.key != "space" || self.selected.is_empty() {
            return;
        }
        self.message = None;
        if event.keystroke.modifiers.shift {
            self.move_selected();
        } else {
            self.set_selected_enabled(self.selected.iter().all(|&row| !self.rule(row).enabled()));
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_editor(
        &self,
        editor: &RuleEditor,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const W: f32 = 486.;
        const H: f32 = 379.;
        let mut fields = Vec::new();
        for (field, label, y, input) in [
            ("name", "名称:", 42., &editor.name),
            ("prefix", "前缀:", 110., &editor.prefix),
            ("suffix", "后缀:", 144., &editor.suffix),
            ("value-pattern", "值模式:", 178., &editor.value_pattern),
        ] {
            fields.push(widgets::label_box(
                id(&format!("{field}-label")),
                label,
                16.,
                y,
                75.,
                28.,
                s,
                s.text,
                13.,
            ));
            fields.push(
                div()
                    .id(id(field))
                    .test_support()
                    .absolute()
                    .top(px(y))
                    .left(px(93.))
                    .right(px(16.))
                    .child(
                        Input::new(input)
                            .aria_label(label)
                            .h(px(28.))
                            .w_full()
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .text_size(px(13.)),
                    )
                    .into_any_element(),
            );
        }
        fields.push(widgets::label_box(
            id("language-label"),
            "语言:",
            16.,
            76.,
            75.,
            28.,
            s,
            s.text,
            13.,
        ));
        fields.push(
            div()
                .absolute()
                .top(px(76.))
                .left(px(93.))
                .right(px(16.))
                .id(id("language"))
                .test_support()
                .aria_label("语言")
                .child(
                    Select::new(&editor.language)
                        .placeholder("请选择语言")
                        .search_placeholder("搜索语言")
                        .menu_max_h(px(192.))
                        .w_full(),
                )
                .into_any_element(),
        );
        fields.push(widgets::label_box(
            id("places-label"),
            "位置模式（每行一条，可用 + / - 标记启用或禁用）",
            16.,
            211.,
            454.,
            20.,
            s,
            s.text,
            13.,
        ));
        fields.push(
            div()
                .id(id("places"))
                .test_support()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .top(px(234.))
                .child(
                    Textarea::new(&editor.places)
                        .aria_label("位置模式")
                        .h(px(51.))
                        .w_full()
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .text_size(px(13.)),
                )
                .into_any_element(),
        );
        fields.push(widgets::checkbox_row(
            id("single-file"),
            "单文件",
            16.,
            290.,
            editor.single_file,
            true,
            s,
            cx.listener(|page, _, _, cx| {
                if let Some(editor) = page.editor.as_mut() {
                    editor.single_file = !editor.single_file;
                }
                cx.notify();
            }),
        ));
        fields.extend(widgets::dialog_footer(
            W,
            H,
            editor.error.as_deref(),
            DialogButtonSpec::new(id("editor-ok"), "确定", true, true),
            DialogButtonSpec::new(id("editor-cancel"), "取消", true, false),
            s,
            cx.listener(|page, _, window, cx| page.save_editor(window, cx)),
            cx.listener(|page, _, window, cx| page.close_editor(window, cx)),
        ));
        widgets::dialog_shell(
            id("editor-layer"),
            id("editor"),
            WIDTH,
            HEIGHT,
            (WIDTH - W) / 2.,
            (HEIGHT - H) / 2.,
            W,
            H,
            Some("语言注入设置"),
            s,
            cx.listener(|page, _, window, cx| page.close_editor(window, cx)),
            fields,
        )
    }

    fn render_toolbar(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        type Handler = fn(&mut InjectionPage, &mut Window, &mut Context<InjectionPage>);
        let selected = !self.selected.is_empty();
        let single = self.selected_one().is_some();
        let move_label = match self.move_target() {
            Some(Layer::Ide) => "移至 IDE 作用域",
            Some(Layer::Project) => "移至项目作用域",
            None => "移至其他作用域",
        };
        let buttons: [(_, _, _, _, Option<Handler>); 9] = [
            (
                "add",
                "添加注入配置",
                widgets::PLUS_SVG,
                true,
                Some(|page, window, cx| page.open_editor(Edit::Add, window, cx)),
            ),
            (
                "remove",
                "删除所选注入",
                widgets::MINUS_SVG,
                selected,
                Some(|page, _, _| page.remove_selected()),
            ),
            (
                "edit",
                "编辑注入",
                widgets::PENCIL_SVG,
                single,
                Some(|page, window, cx| {
                    if let Some(row) = page.selected_one() {
                        page.open_editor(Edit::Existing(row), window, cx);
                    }
                }),
            ),
            (
                "duplicate",
                "复制注入",
                widgets::COPY_SVG,
                single,
                Some(|page, window, cx| {
                    if let Some(row) = page.selected_one() {
                        page.open_editor(Edit::Copy(row), window, cx);
                    }
                }),
            ),
            (
                "enable",
                "启用所选注入",
                ENABLE,
                selected,
                Some(|page, _, _| page.set_selected_enabled(true)),
            ),
            (
                "disable",
                "禁用所选注入",
                DISABLE,
                selected,
                Some(|page, _, _| page.set_selected_enabled(false)),
            ),
            (
                "move",
                move_label,
                MOVE,
                self.move_target().is_some(),
                Some(|page, _, _| page.move_selected()),
            ),
            (
                "import",
                "导入不可用：不支持注入配置文件",
                IMPORT,
                false,
                None,
            ),
            (
                "export",
                "导出不可用：不支持注入配置文件",
                EXPORT,
                false,
                None,
            ),
        ];
        let buttons = buttons
            .into_iter()
            .enumerate()
            .map(|(i, (name, label, svg, enabled, handler))| {
                widgets::icon_button(
                    id(name),
                    label,
                    svg,
                    1. + i as f32 * 26.,
                    0.,
                    24.,
                    24.,
                    16.,
                    enabled,
                    s,
                    cx.listener(move |page, _, window, cx| {
                        if let Some(handler) = handler {
                            page.message = None;
                            handler(page, window, cx);
                            cx.notify();
                        }
                    }),
                )
            })
            .collect();
        widgets::toolbar(id("toolbar"), 1., 1., WIDTH - 2., 25., s, buttons)
    }

    fn render_header(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let columns = [
            (Column::Name, "name", "名称", NAME_X, LANGUAGE_X - NAME_X),
            (
                Column::Language,
                "language",
                "语言",
                LANGUAGE_X,
                SCOPE_X - LANGUAGE_X,
            ),
            (
                Column::Scope,
                "scope",
                "作用域",
                SCOPE_X,
                HEADER_W - SCOPE_X,
            ),
        ];
        let cells = columns
            .into_iter()
            .filter(|(column, ..)| self.has_project || *column != Column::Scope)
            .map(|(column, name, title, x, w)| {
                div()
                    .id(id(&format!("header-{name}")))
                    .test_support()
                    .aria_label(title)
                    .absolute()
                    .left(px(x))
                    .w(px(w))
                    .h_full()
                    .pl(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .border_l_1()
                    .border_color(s.border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.sort = (column, page.sort.0 != column || !page.sort.1);
                        cx.notify();
                    }))
                    .child(title)
                    .when(self.sort.0 == column, |this| {
                        this.child(if self.sort.1 { "⌃" } else { "⌄" })
                    })
                    .into_any_element()
            })
            .collect();
        widgets::table_header(id("header"), 1., 26., HEADER_W, 25., s, cells)
    }

    fn render_body(&self, rows: &[Row], s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let w = WIDTH - 2.;
        let body = div()
            .id(id("body"))
            .test_support()
            .absolute()
            .left(px(1.))
            .top(px(BODY_Y))
            .w(px(w))
            .h(px(BODY_H));
        if rows.is_empty() {
            return body
                .child(widgets::empty_state_at(
                    id("empty"),
                    EMPTY,
                    0.,
                    0.,
                    w,
                    BODY_H,
                    s,
                ))
                .into_any_element();
        }
        let registry = &self.languages;
        let row_content = rows.iter().copied().enumerate().map(|(i, row)| {
            let rule = self.rule(row);
            let checked = rule.enabled();
            let selected = self.selected.contains(&row);
            let cell = |column: &str, text: SharedString, x, width, color| {
                div()
                    .id(id(&format!("row-{i}-{column}")))
                    .test_support()
                    .aria_label(text.clone())
                    .absolute()
                    .left(px(x))
                    .w(px(width))
                    .h_full()
                    .pl(px(3.))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .text_color(color)
                    .child(text)
                    .into_any_element()
            };
            let checkbox = div()
                .absolute()
                .left(px(6.))
                .top(px(6.))
                .child(controls::checkbox_box(
                    id(&format!("row-{i}-enabled")),
                    checked,
                    true,
                    s,
                    cx.listener(move |page, _, _, cx| {
                        page.message = None;
                        page.rule_mut(row).set_enabled(!checked);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ))
                .into_any_element();
            let language = registry
                .descriptor(&rule.language)
                .map(|description| description.name)
                .unwrap_or_else(|| rule.language.clone());
            let mut cells = vec![
                checkbox,
                cell(
                    "name",
                    rule.display_name.clone().into(),
                    NAME_X,
                    LANGUAGE_X - NAME_X,
                    s.text,
                ),
                cell(
                    "language",
                    language.into(),
                    LANGUAGE_X,
                    SCOPE_X - LANGUAGE_X,
                    s.text,
                ),
            ];
            if self.has_project {
                cells.push(cell(
                    "scope",
                    row.0.label().into(),
                    SCOPE_X,
                    HEADER_W - SCOPE_X,
                    if selected { s.text } else { s.text_secondary },
                ));
            }
            widgets::list_row(
                id(&format!("row-{i}")),
                0.,
                i as f32 * ROW_H,
                w,
                ROW_H,
                selected,
                true,
                s,
                cx.listener(move |page, event: &ClickEvent, window, cx| {
                    page.message = None;
                    window.focus(&page.focus, cx);
                    if event.click_count() == 2 {
                        page.select_only(row);
                        page.open_editor(Edit::Existing(row), window, cx);
                    } else {
                        page.select(row, window);
                    }
                    cx.notify();
                }),
                cells,
            )
        });
        body.child(
            div()
                .id(id("scroll"))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(rows.len() as f32 * ROW_H))
                        .children(row_content),
                ),
        )
        .child(
            Scrollbar::vertical(&self.scroll)
                .mode(ScrollbarMode::Always)
                .styles(|styles| {
                    styles
                        .track(|track| track.bg(Hsla::transparent_black()).width(px(10.)))
                        .thumb(|thumb| {
                            thumb
                                .bg(s.scrollbar_thumb)
                                .width(px(8.))
                                .inset(px(2.))
                                .radius(px(4.))
                        })
                }),
        )
        .into_any_element()
    }
}

impl OwnedPageState for InjectionPage {
    const PAGE_ID: &'static str = PAGE_ID;
    const KEY_PREFIX: &'static str = PREFIX;

    fn is_dirty(&self, _: &App) -> bool {
        self.draft != self.initial
    }

    fn validate(&self, _: &App) -> Result<(), String> {
        if self.editor.is_some() {
            return Err("请先完成或取消注入配置编辑。".into());
        }
        // Applying a draft from another settings window must not overwrite a newer layer.
        if self.draft != self.initial {
            let saved = Self::load(&self.keys, self.settings.as_ref(), self.has_project);
            for i in 0..self.draft.len() {
                if self.draft[i] != self.initial[i] && saved[i] != self.initial[i] {
                    return Err("此作用域的注入配置已在其他窗口更改。请重新加载后再编辑。".into());
                }
            }
        }
        Ok(())
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        Layer::ALL
            .into_iter()
            .filter(|&layer| self.draft[layer as usize] != self.initial[layer as usize])
            .map(|layer| {
                (
                    self.keys.key_of(layer.field()),
                    layer.scope(),
                    json!(self.draft[layer as usize]),
                )
            })
            .collect()
    }

    fn mark_saved(&mut self, cx: &App) {
        if self.is_dirty(cx) {
            self.initial = Self::load(&self.keys, self.settings.as_ref(), self.has_project);
            self.draft.clone_from(&self.initial);
            self.selected.clear();
            self.anchor = None;
        }
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.initial = Self::load(&self.keys, self.settings.as_ref(), self.has_project);
        self.draft.clone_from(&self.initial);
        self.selected.clear();
        self.anchor = None;
        self.editor = None;
        self.message = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows();
        let mut total = 0;
        let mut enabled = 0;
        for row in &rows {
            let places = &self.rule(*row).places;
            total += places.len();
            enabled += places.iter().filter(|place| place.enabled).count();
        }
        let status = if rows.is_empty() {
            EMPTY.into()
        } else {
            format!(
                "{} 个注入（{} 个位置中的 {} 个已启用）",
                rows.len(),
                total,
                enabled
            )
        };
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .child(widgets::table_box(
                id("box"),
                0.,
                0.,
                WIDTH,
                TABLE_H,
                s,
                vec![
                    self.render_toolbar(s, cx),
                    self.render_header(s, cx),
                    self.render_body(&rows, s, cx),
                ],
            ))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(1.))
                    .top(px(TABLE_H))
                    .h(px(HEIGHT - TABLE_H))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child(
                        div()
                            .id(id("runtime-status"))
                            .test_support()
                            .aria_label(ENGINE_UNAVAILABLE)
                            .child(ENGINE_UNAVAILABLE),
                    )
                    .child(
                        div()
                            .id(id("status"))
                            .test_support()
                            .aria_label(status.clone())
                            .whitespace_nowrap()
                            .child(status),
                    ),
            )
            .when_some(self.message.as_ref(), |this, message| {
                this.child(
                    div()
                        .id(id("error"))
                        .test_support()
                        .aria_label(message.clone())
                        .absolute()
                        .left(px(7.))
                        .bottom(px(21.))
                        .text_color(s.error)
                        .bg(s.content_bg)
                        .text_size(px(12.))
                        .child(message.clone()),
                )
            })
            .when_some(self.editor.as_ref(), |this, editor| {
                this.child(self.render_editor(editor, s, cx))
            })
            .into_any_element()
    }
}
