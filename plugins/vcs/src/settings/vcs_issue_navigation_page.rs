//! 设置窗口「问题导航 / Issue Navigation」页（`vcs.issue-navigation`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`IssueNavigationConfigurable.kt`、
//! `IssueNavigationConfiguration.java`、`IssueLinkConfigurationDialog.kt` 与
//! `.scratch/specs/vcs-issue-navigation.md`；几何对照 `.scratch/idea-ref/settings/vcs.issue-navigation.png`
//! （884×692，真实参考页，596 宽归一化到 keyide 页面原点 (272,85)）。
//!
//! 持久化：Project 作用域 raw key `idea.settings.vcs.issue-navigation.links`（JSON 数组
//! `[{"issue_regexp":string,"link_regexp":string}]`，默认 `[]`，顺序敏感；schema 只校验
//! 结构/字符串类型，不在加载/Apply 时编译正则，与 IDEA 源码一致）。Apply 只在列表变化时写键；
//! Reset/discard 重读并清选中；弹层草稿/菜单/选中不参与 dirty。
//!
//! 校验：新增/编辑链接弹层使用真实 `regex` 编译问题正则并计算示例替换（支持 Java `$0`/`$n`
//! 捕获组与 `\` 转义）；非法正则/替换组引用显示「无效的正则表达式: {message}」并禁用确定；
//! 空问题 ID 按源码 quirk 保持确定可用且不改示例（已在文件头登记）。
//!
//! 运行时未接线：keyide 无 `IssueNavigationConfiguration` 提交消息/日志/URL 引用跳转管线；
//! 本页只持久化定义列表。弹层为应用内嵌入近似（无原生命模态焦点/Esc 关闭）。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::regex_support::{Captures, Regex};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.issue-navigation";
const PREFIX: &str = "idea.settings.vcs.issue-navigation";
const KEY_LINKS: &str = "links";
const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const DESCRIPTION: &str =
    "IntelliJ IDEA 将在签入注释中搜索指定的模式，并将它们链接到问题跟踪器中的问题:";
const DEFAULT_ISSUE_REGEXP: &str = "Task_([A-Za-z]+)_(\\d+)";
const DEFAULT_LINK_REGEXP: &str = "https://example.com/issue/$1/$2";
const DEFAULT_EXAMPLE_ISSUE: &str = "Task_DA_113";
const NO_MATCH: &str = "<无匹配>";

#[derive(Clone, Debug, PartialEq, Eq)]
struct IssueNavigationLink {
    issue_regexp: String,
    link_regexp: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UrlKind {
    YouTrack,
    Jira,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DialogState {
    Link { editing: Option<usize> },
    Url(UrlKind),
}

struct IssueNavigationState {
    links: Vec<IssueNavigationLink>,
    baseline: Vec<IssueNavigationLink>,
    selected: Option<usize>,
    add_menu_open: bool,
    dialog: Option<DialogState>,
    confirm_delete: bool,
    issue_regexp_text: String,
    link_regexp_text: String,
    example_issue_text: String,
    example_link_text: String,
    url_text: String,
    dialog_error: Option<String>,
}

impl IssueNavigationState {
    fn new(loaded_links: Vec<IssueNavigationLink>) -> Self {
        Self {
            links: loaded_links.clone(),
            baseline: loaded_links,
            selected: None,
            add_menu_open: false,
            dialog: None,
            confirm_delete: false,
            issue_regexp_text: String::new(),
            link_regexp_text: String::new(),
            example_issue_text: DEFAULT_EXAMPLE_ISSUE.to_string(),
            example_link_text: String::new(),
            url_text: String::new(),
            dialog_error: None,
        }
    }

    fn is_dirty(&self) -> bool {
        self.links != self.baseline
    }

    fn refresh_feedback(&mut self) {
        self.dialog_error = None;
        if self.issue_regexp_text.is_empty() {
            // 源码 updateFeedback：空问题 ID 不进入校验分支，示例链接保持上次值。
            return;
        }
        let pattern = match Regex::new(&self.issue_regexp_text) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.dialog_error = Some(format!("无效的正则表达式: {error}"));
                self.example_link_text.clear();
                return;
            }
        };
        let target = if let Some(captures) = pattern.captures_iter(&self.example_issue_text).next()
        {
            match expand_replacement(&self.link_regexp_text, &captures) {
                Ok(value) => Some(value),
                Err(error) => {
                    self.dialog_error = Some(format!("无效的正则表达式: {error}"));
                    self.example_link_text.clear();
                    return;
                }
            }
        } else {
            None
        };
        self.example_link_text = target.unwrap_or_else(|| NO_MATCH.to_string());
    }

    fn open_add_link(&mut self) {
        self.add_menu_open = false;
        self.dialog = Some(DialogState::Link { editing: None });
        self.issue_regexp_text = DEFAULT_ISSUE_REGEXP.to_string();
        self.link_regexp_text = DEFAULT_LINK_REGEXP.to_string();
        self.example_issue_text = DEFAULT_EXAMPLE_ISSUE.to_string();
        self.example_link_text.clear();
        self.refresh_feedback();
    }

    fn open_edit_link(&mut self, index: usize) {
        if let Some(link) = self.links.get(index).cloned() {
            self.dialog = Some(DialogState::Link {
                editing: Some(index),
            });
            self.issue_regexp_text = link.issue_regexp;
            self.link_regexp_text = link.link_regexp;
            self.example_issue_text = DEFAULT_EXAMPLE_ISSUE.to_string();
            self.example_link_text.clear();
            self.refresh_feedback();
        }
    }

    fn open_url_dialog(&mut self, kind: UrlKind) {
        self.add_menu_open = false;
        self.dialog = Some(DialogState::Url(kind));
        self.url_text.clear();
    }

    fn close_dialogs(&mut self) {
        self.dialog = None;
        self.add_menu_open = false;
        self.confirm_delete = false;
        self.dialog_error = None;
    }

    fn apply_link_dialog(&mut self) {
        let Some(DialogState::Link { editing }) = self.dialog.clone() else {
            return;
        };
        if self.dialog_error.is_some() {
            return;
        }
        if let Some(index) = editing {
            if let Some(link) = self.links.get_mut(index) {
                link.issue_regexp = self.issue_regexp_text.clone();
                link.link_regexp = add_https_if_missing(&self.link_regexp_text);
            }
        } else {
            self.links.push(IssueNavigationLink {
                issue_regexp: self.issue_regexp_text.clone(),
                link_regexp: self.link_regexp_text.clone(),
            });
        }
        self.dialog = None;
    }

    fn apply_url_dialog(&mut self) {
        let Some(DialogState::Url(kind)) = self.dialog else {
            return;
        };
        let mut url = self.url_text.clone();
        if !url.ends_with('/') {
            url.push('/');
        }
        let url = add_https_if_missing(&url);
        let suffix = match kind {
            UrlKind::YouTrack => "issue/$0",
            UrlKind::Jira => "browse/$0",
        };
        self.links.push(IssueNavigationLink {
            issue_regexp: "[A-Z]+\\-\\d+".to_string(),
            link_regexp: format!("{url}{suffix}"),
        });
        self.dialog = None;
    }

    fn confirm_remove(&mut self) {
        if let Some(index) = self.selected
            && index < self.links.len()
        {
            self.links.remove(index);
            self.selected = if self.links.is_empty() {
                None
            } else {
                Some(index.min(self.links.len() - 1))
            };
        }
        self.confirm_delete = false;
    }

    fn serialize_links(&self) -> Value {
        serialize_links(&self.links)
    }
}

fn add_https_if_missing(value: &str) -> String {
    if value.contains("://") {
        value.to_string()
    } else {
        format!("https://{value}")
    }
}

fn expand_replacement(replacement: &str, captures: &Captures<'_>) -> Result<String, String> {
    let mut output = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    output.push(next);
                }
            }
            '$' => {
                if chars.peek() == Some(&'$') {
                    chars.next();
                    output.push('$');
                    continue;
                }
                let mut digits = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_digit() {
                        digits.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if digits.is_empty() {
                    output.push('$');
                    continue;
                }
                let index: usize = digits.parse().map_err(|_| "捕获组编号过大".to_string())?;
                let group = captures
                    .get(index)
                    .ok_or_else(|| format!("没有编号为 {index} 的捕获组"))?;
                output.push_str(group.as_str());
            }
            other => output.push(other),
        }
    }
    Ok(output)
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX).value(KEY_LINKS, SettingScope::Project, json!([]), |value| {
        let Some(items) = value.as_array() else {
            return Err("问题导航链接需要数组".to_string());
        };
        for item in items {
            let Some(object) = item.as_object() else {
                return Err("问题导航链接项需要对象".to_string());
            };
            match object.get("issue_regexp") {
                Some(Value::String(_)) => {}
                _ => return Err("问题导航链接 issue_regexp 需要字符串".to_string()),
            }
            match object.get("link_regexp") {
                Some(Value::String(_)) => {}
                _ => return Err("问题导航链接 link_regexp 需要字符串".to_string()),
            }
        }
        Ok(())
    })
}

fn parse_links(value: Option<&Value>) -> Vec<IssueNavigationLink> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let object = item.as_object()?;
                    let issue_regexp = object.get("issue_regexp")?.as_str()?.to_string();
                    let link_regexp = object.get("link_regexp")?.as_str()?.to_string();
                    Some(IssueNavigationLink {
                        issue_regexp,
                        link_regexp,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn serialize_links(links: &[IssueNavigationLink]) -> Value {
    Value::Array(
        links
            .iter()
            .map(|link| {
                json!({
                    "issue_regexp": link.issue_regexp,
                    "link_regexp": link.link_regexp,
                })
            })
            .collect(),
    )
}

struct NavigationInputs {
    issue_regexp: Entity<InputState>,
    link_regexp: Entity<InputState>,
    example_issue: Entity<InputState>,
    url: Entity<InputState>,
}

pub(super) struct VcsIssueNavigationModule {
    state: Rc<RefCell<IssueNavigationState>>,
    inputs: NavigationInputs,
    settings: Option<SettingsService>,
    register_error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl VcsIssueNavigationModule {
    /// 从真实 InputState 实体同步文本（`set_value` 不触发 Change 事件，测试/宿主直接写入后
    /// 通过渲染同步；真实键盘输入仍由 Change 订阅实时刷新校验）。
    fn sync_inputs_from_entities(&self, cx: &App) {
        let mut state = self.state.borrow_mut();
        state.issue_regexp_text = self.inputs.issue_regexp.read(cx).value().to_string();
        state.link_regexp_text = self.inputs.link_regexp.read(cx).value().to_string();
        state.example_issue_text = self.inputs.example_issue.read(cx).value().to_string();
        state.url_text = self.inputs.url.read(cx).value().to_string();
        if matches!(state.dialog, Some(DialogState::Link { .. })) {
            state.refresh_feedback();
        }
    }
}

impl SettingsPageModule<IdeaSettingsPages> for VcsIssueNavigationModule {
    fn page_id(&self) -> &'static str {
        PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        PAGE_ID
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn input_entities(&self, _host: &IdeaSettingsPages, _cx: &App) -> Vec<Entity<InputState>> {
        vec![
            self.inputs.issue_regexp.clone(),
            self.inputs.link_regexp.clone(),
            self.inputs.example_issue.clone(),
            self.inputs.url.clone(),
        ]
    }

    fn is_dirty(&self, _host: &IdeaSettingsPages, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _host: &IdeaSettingsPages, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        let current =
            BTreeMap::from([(KEY_LINKS.to_string(), self.state.borrow().serialize_links())]);
        keys().validate_all(&current)
    }

    fn build_updates(
        &self,
        _host: &IdeaSettingsPages,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        let state = self.state.borrow();
        let current = BTreeMap::from([(KEY_LINKS.to_string(), state.serialize_links())]);
        let baseline = BTreeMap::from([(KEY_LINKS.to_string(), serialize_links(&state.baseline))]);
        keys().build_updates(&current, &baseline)
    }

    fn mark_saved(&mut self, _host: &mut IdeaSettingsPages, _cx: &mut Context<IdeaSettingsPages>) {
        let mut state = self.state.borrow_mut();
        state.baseline = state.links.clone();
        state.selected = None;
        state.close_dialogs();
    }

    fn discard(
        &mut self,
        _host: &mut IdeaSettingsPages,
        _window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let loaded = keys().load_all(self.settings.as_ref());
        let links = parse_links(loaded.get(KEY_LINKS));
        *self.state.borrow_mut() = IssueNavigationState::new(links);
        cx.notify();
    }

    #[allow(clippy::vec_init_then_push)]
    fn render(
        &self,
        _host: &IdeaSettingsPages,
        _node: &keyide_ui::api::settings::ui::tree::TreeNode,
        s: &Settings,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> AnyElement {
        self.sync_inputs_from_entities(cx);
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        let snapshot = state.borrow();
        let has_selection = snapshot.selected.is_some();
        let links = snapshot.links.clone();
        let selected = snapshot.selected;
        let dialog = snapshot.dialog.clone();
        let add_menu_open = snapshot.add_menu_open;
        let confirm_delete = snapshot.confirm_delete;

        let mut page = div()
            .id("settings-vcs-issue-navigation-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT));

        page = page.child(
            div()
                .id("settings-vcs-issue-navigation-description")
                .aria_label(DESCRIPTION)
                .test_support()
                .absolute()
                .left(px(1.))
                .top(px(1.))
                .w(px(596.))
                .h(px(34.))
                .text_size(px(13.))
                .line_height(px(17.))
                .text_color(s.text)
                .child(DESCRIPTION),
        );

        let mut box_el = div()
            .id("settings-vcs-issue-navigation-box")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(46.))
            .w(px(596.))
            .h(px(494.))
            .border_1()
            .border_color(s.border)
            .bg(s.content_bg)
            .overflow_hidden();

        // 工具栏（Add 弹出菜单 / Edit / Remove）。
        let add_button = {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            widgets::icon_button(
                "settings-vcs-issue-navigation-add",
                "添加…",
                widgets::PLUS_SVG,
                1.,
                0.,
                24.,
                24.,
                13.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let mut state = st.borrow_mut();
                    state.add_menu_open = !state.add_menu_open;
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            )
        };
        let edit_button = {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            let inputs = (
                self.inputs.issue_regexp.clone(),
                self.inputs.link_regexp.clone(),
                self.inputs.example_issue.clone(),
            );
            widgets::icon_button(
                "settings-vcs-issue-navigation-edit",
                "编辑",
                widgets::PENCIL_SVG,
                27.,
                0.,
                24.,
                24.,
                13.,
                has_selection,
                s,
                move |_: &ClickEvent, window, cx| {
                    let index = st.borrow().selected;
                    if let Some(index) = index {
                        st.borrow_mut().open_edit_link(index);
                        let (issue, link, example) = {
                            let state = st.borrow();
                            (
                                state.issue_regexp_text.clone(),
                                state.link_regexp_text.clone(),
                                state.example_issue_text.clone(),
                            )
                        };
                        inputs
                            .0
                            .update(cx, |input, cx| input.set_value(issue, window, cx));
                        inputs
                            .1
                            .update(cx, |input, cx| input.set_value(link, window, cx));
                        inputs
                            .2
                            .update(cx, |input, cx| input.set_value(example, window, cx));
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            )
        };
        let remove_button = {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            widgets::icon_button(
                "settings-vcs-issue-navigation-remove",
                "移除",
                widgets::MINUS_SVG,
                53.,
                0.,
                24.,
                24.,
                13.,
                has_selection,
                s,
                move |_: &ClickEvent, _, cx| {
                    st.borrow_mut().confirm_delete = true;
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            )
        };
        let toolbar = div()
            .id("settings-vcs-issue-navigation-toolbar")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(594.))
            .h(px(25.))
            .border_b_1()
            .border_color(s.border)
            .child(add_button)
            .child(edit_button)
            .child(remove_button);
        box_el = box_el.child(toolbar);

        // 表头。
        let header = div()
            .id("settings-vcs-issue-navigation-header")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(25.))
            .w(px(594.))
            .h(px(25.))
            .border_b_1()
            .border_color(s.border)
            .child(widgets::label_box(
                "settings-vcs-issue-navigation-header-issue",
                "问题",
                8.,
                0.,
                200.,
                24.,
                s,
                s.text,
                13.,
            ))
            .child(
                div()
                    .id("settings-vcs-issue-navigation-divider")
                    .test_support()
                    .absolute()
                    .left(px(297.))
                    .top(px(1.))
                    .w(px(1.))
                    .h(px(22.))
                    .bg(s.border),
            )
            .child(widgets::label_box(
                "settings-vcs-issue-navigation-header-link",
                "链接",
                305.,
                0.,
                200.,
                24.,
                s,
                s.text,
                13.,
            ));
        box_el = box_el.child(header);

        // 表体。
        let mut body = div()
            .id("settings-vcs-issue-navigation-body")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(50.))
            .w(px(594.))
            .h(px(442.))
            .flex()
            .flex_col()
            .overflow_hidden();
        if links.is_empty() {
            body = body.child(widgets::empty_state_at(
                "settings-vcs-issue-navigation-empty",
                "未配置模式",
                0.,
                0.,
                594.,
                442.,
                s,
            ));
        } else {
            let mut scroll = div()
                .id("settings-vcs-issue-navigation-scroll")
                .test_support()
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col();
            for (index, link) in links.iter().enumerate() {
                let is_selected = selected == Some(index);
                let st = Rc::clone(&state);
                let weak_row = weak.clone();
                let selected_bg = s.row_selected_bg;
                let hover_bg = s.row_hover_bg;
                scroll = scroll.child(
                    div()
                        .id(SharedString::from(format!(
                            "settings-vcs-issue-navigation-row-{index}"
                        )))
                        .aria_label(format!("{} {}", link.issue_regexp, link.link_regexp))
                        .test_support()
                        .occlude()
                        .h(px(24.))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .when(is_selected, |this| this.bg(selected_bg))
                        .when(!is_selected, |this| {
                            this.hover(move |style| style.bg(hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            st.borrow_mut().selected = Some(index);
                            let _ = weak_row.update(cx, |_, cx| cx.notify());
                        })
                        .child(
                            div()
                                .w(px(297.))
                                .h_full()
                                .flex()
                                .items_center()
                                .pl(px(4.))
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(link.issue_regexp.clone()),
                        )
                        .child(
                            div()
                                .w(px(297.))
                                .h_full()
                                .flex()
                                .items_center()
                                .pl(px(4.))
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .text_color(s.text)
                                .whitespace_nowrap()
                                .child(link.link_regexp.clone()),
                        ),
                );
            }
            body = body.child(scroll);
        }
        box_el = box_el.child(body);
        page = page.child(box_el);

        // 添加菜单。
        if add_menu_open {
            let st = Rc::clone(&state);
            let weak_bg = weak.clone();
            page = page.child(widgets::popup_backdrop(
                "settings-vcs-issue-navigation-menu-backdrop",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                move |_: &ClickEvent, _, cx| {
                    st.borrow_mut().add_menu_open = false;
                    let _ = weak_bg.update(cx, |_, cx| cx.notify());
                },
            ));
            let items = vec![
                widgets::MenuItem {
                    id: "settings-vcs-issue-navigation-add-youtrack".to_string(),
                    label: "添加 YouTrack 模式".to_string(),
                    selected: false,
                },
                widgets::MenuItem {
                    id: "settings-vcs-issue-navigation-add-jira".to_string(),
                    label: "添加 JIRA 模式".to_string(),
                    selected: false,
                },
                widgets::MenuItem {
                    id: "settings-vcs-issue-navigation-add-link".to_string(),
                    label: "添加问题导航链接".to_string(),
                    selected: false,
                },
            ];
            let st = Rc::clone(&state);
            let weak_menu = weak.clone();
            let url_input = self.inputs.url.clone();
            let issue_input = self.inputs.issue_regexp.clone();
            let link_input = self.inputs.link_regexp.clone();
            let example_input = self.inputs.example_issue.clone();
            page = page.child(widgets::popup_menu(
                "settings-vcs-issue-navigation-add-menu",
                items,
                2.,
                72.,
                220.,
                s,
                move |index, window, cx| {
                    match index {
                        0 | 1 => {
                            let kind = if index == 0 {
                                UrlKind::YouTrack
                            } else {
                                UrlKind::Jira
                            };
                            st.borrow_mut().open_url_dialog(kind);
                            url_input.update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        2 => {
                            st.borrow_mut().open_add_link();
                            let (issue, link, example) = {
                                let state = st.borrow();
                                (
                                    state.issue_regexp_text.clone(),
                                    state.link_regexp_text.clone(),
                                    state.example_issue_text.clone(),
                                )
                            };
                            issue_input.update(cx, |input, cx| input.set_value(issue, window, cx));
                            link_input.update(cx, |input, cx| input.set_value(link, window, cx));
                            example_input
                                .update(cx, |input, cx| input.set_value(example, window, cx));
                        }
                        _ => {}
                    }
                    let _ = weak_menu.update(cx, |_, cx| cx.notify());
                },
            ));
        }

        // 链接添加/编辑弹层。
        if let Some(DialogState::Link { editing }) = dialog {
            let title = if editing.is_some() {
                "编辑问题导航链接"
            } else {
                "添加问题导航链接"
            };
            let st = Rc::clone(&state);
            let weak_bg = weak.clone();
            let mut children: Vec<AnyElement> = Vec::new();
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-dialog-issue-label",
                "问题 ID (正则表达式):",
                16.,
                44.,
                420.,
                16.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::input_box(
                "settings-vcs-issue-navigation-dialog-issue-regexp",
                &self.inputs.issue_regexp,
                "问题 ID (正则表达式):",
                16.,
                64.,
                428.,
                28.,
                true,
                s,
            ));
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-dialog-link-label",
                "问题链接 (替换表达式):",
                16.,
                100.,
                420.,
                16.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::input_box(
                "settings-vcs-issue-navigation-dialog-link-regexp",
                &self.inputs.link_regexp,
                "问题链接 (替换表达式):",
                16.,
                120.,
                428.,
                28.,
                true,
                s,
            ));
            children.push(widgets::separator_line(
                "settings-vcs-issue-navigation-dialog-example-line",
                16.,
                160.,
                428.,
                s,
            ));
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-dialog-example-title",
                "示例",
                16.,
                156.,
                80.,
                16.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-dialog-example-issue-label",
                "问题 ID:",
                24.,
                180.,
                80.,
                28.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::input_box(
                "settings-vcs-issue-navigation-dialog-example-issue",
                &self.inputs.example_issue,
                "示例问题 ID",
                100.,
                180.,
                344.,
                28.,
                true,
                s,
            ));
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-dialog-example-link-label",
                "问题链接:",
                24.,
                220.,
                80.,
                28.,
                s,
                s.text,
                13.,
            ));
            let example_text = snapshot.example_link_text.clone();
            children.push(
                div()
                    .id("settings-vcs-issue-navigation-dialog-example-link")
                    .aria_label(example_text.clone())
                    .test_support()
                    .absolute()
                    .left(px(100.))
                    .top(px(220.))
                    .w(px(344.))
                    .h(px(28.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.input_bg)
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .text_color(s.text_disabled)
                    .whitespace_nowrap()
                    .child(example_text)
                    .into_any_element(),
            );
            if let Some(error) = &snapshot.dialog_error {
                children.push(widgets::label_box(
                    "settings-vcs-issue-navigation-dialog-error",
                    error.clone(),
                    16.,
                    252.,
                    428.,
                    16.,
                    s,
                    s.error,
                    12.,
                ));
            }
            {
                let st_cancel = Rc::clone(&st);
                let weak_cancel = weak.clone();
                children.push(widgets::outline_button_at(
                    "settings-vcs-issue-navigation-dialog-cancel",
                    "取消",
                    268.,
                    280.,
                    72.,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let mut state = st_cancel.borrow_mut();
                        state.dialog = None;
                        state.dialog_error = None;
                        let _ = weak_cancel.update(cx, |_, cx| cx.notify());
                    },
                ));
            }
            let ok_enabled = snapshot.dialog_error.is_none();
            {
                let st_ok = Rc::clone(&st);
                let weak_ok = weak.clone();
                children.push(widgets::outline_button_at(
                    "settings-vcs-issue-navigation-dialog-ok",
                    "确定",
                    348.,
                    280.,
                    72.,
                    ok_enabled,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        st_ok.borrow_mut().apply_link_dialog();
                        let _ = weak_ok.update(cx, |_, cx| cx.notify());
                    },
                ));
            }
            let st_bg = Rc::clone(&st);
            page = page.child(widgets::dialog_shell(
                "settings-vcs-issue-navigation-dialog",
                "settings-vcs-issue-navigation-dialog-panel",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                68.,
                110.,
                460.,
                320.,
                Some(title),
                s,
                move |_: &ClickEvent, _, cx| {
                    let mut state = st_bg.borrow_mut();
                    state.dialog = None;
                    state.dialog_error = None;
                    let _ = weak_bg.update(cx, |_, cx| cx.notify());
                },
                children,
            ));
        }

        // URL 输入弹层（YouTrack/Jira）。
        if let Some(DialogState::Url(kind)) = dialog {
            let (title, prompt) = match kind {
                UrlKind::YouTrack => ("添加 YouTrack 问题导航模式", "输入 YouTrack 安装 URL:"),
                UrlKind::Jira => ("添加 JIRA 问题导航模式", "输入 JIRA 安装 URL:"),
            };
            let weak_bg = weak.clone();
            let weak_cancel = weak.clone();
            let weak_ok = weak.clone();
            let st_cancel = Rc::clone(&state);
            let st_ok = Rc::clone(&state);
            let st_bg = Rc::clone(&state);
            let mut children: Vec<AnyElement> = Vec::new();
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-url-prompt",
                prompt,
                16.,
                44.,
                348.,
                16.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::input_box(
                "settings-vcs-issue-navigation-url-input",
                &self.inputs.url,
                "URL",
                16.,
                68.,
                348.,
                28.,
                true,
                s,
            ));
            children.push(widgets::outline_button_at(
                "settings-vcs-issue-navigation-url-cancel",
                "取消",
                220.,
                112.,
                72.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    st_cancel.borrow_mut().dialog = None;
                    let _ = weak_cancel.update(cx, |_, cx| cx.notify());
                },
            ));
            children.push(widgets::outline_button_at(
                "settings-vcs-issue-navigation-url-ok",
                "确定",
                300.,
                112.,
                72.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    st_ok.borrow_mut().apply_url_dialog();
                    let _ = weak_ok.update(cx, |_, cx| cx.notify());
                },
            ));
            page = page.child(widgets::dialog_shell(
                "settings-vcs-issue-navigation-url-dialog",
                "settings-vcs-issue-navigation-url-panel",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                96.,
                170.,
                380.,
                156.,
                Some(title),
                s,
                move |_: &ClickEvent, _, cx| {
                    st_bg.borrow_mut().dialog = None;
                    let _ = weak_bg.update(cx, |_, cx| cx.notify());
                },
                children,
            ));
        }

        // 删除确认弹层。
        if confirm_delete {
            let weak_bg = weak.clone();
            let weak_cancel = weak.clone();
            let weak_ok = weak.clone();
            let st_cancel = Rc::clone(&state);
            let st_ok = Rc::clone(&state);
            let st_bg = Rc::clone(&state);
            let mut children: Vec<AnyElement> = Vec::new();
            children.push(widgets::label_box(
                "settings-vcs-issue-navigation-delete-prompt",
                "删除所选导航链接?",
                16.,
                56.,
                328.,
                16.,
                s,
                s.text,
                13.,
            ));
            children.push(widgets::outline_button_at(
                "settings-vcs-issue-navigation-delete-cancel",
                "取消",
                204.,
                104.,
                72.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    st_cancel.borrow_mut().confirm_delete = false;
                    let _ = weak_cancel.update(cx, |_, cx| cx.notify());
                },
            ));
            children.push(widgets::outline_button_at(
                "settings-vcs-issue-navigation-delete-ok",
                "确定",
                284.,
                104.,
                72.,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    st_ok.borrow_mut().confirm_remove();
                    let _ = weak_ok.update(cx, |_, cx| cx.notify());
                },
            ));
            page = page.child(widgets::dialog_shell(
                "settings-vcs-issue-navigation-delete-dialog",
                "settings-vcs-issue-navigation-delete-panel",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                118.,
                180.,
                360.,
                148.,
                Some("删除问题导航链接"),
                s,
                move |_: &ClickEvent, _, cx| {
                    st_bg.borrow_mut().confirm_delete = false;
                    let _ = weak_bg.update(cx, |_, cx| cx.notify());
                },
                children,
            ));
        }

        page.into_any_element()
    }

    fn debug_input(&self, _host: &IdeaSettingsPages, field: &str) -> Option<Entity<InputState>> {
        Some(match field {
            "issue_regexp" => self.inputs.issue_regexp.clone(),
            "link_regexp" => self.inputs.link_regexp.clone(),
            "example_issue" => self.inputs.example_issue.clone(),
            "url" => self.inputs.url.clone(),
            _ => return None,
        })
    }

    fn debug_value(&self, _host: &IdeaSettingsPages, field: &str) -> Option<String> {
        let state = self.state.borrow();
        Some(match field {
            "links" => state.serialize_links().to_string(),
            "selected" => state
                .selected
                .map(|index| index.to_string())
                .unwrap_or_default(),
            "add_menu_open" => state.add_menu_open.to_string(),
            "dialog" => match &state.dialog {
                Some(DialogState::Link { editing }) => editing
                    .map(|index| format!("link-edit-{index}"))
                    .unwrap_or_else(|| "link-add".to_string()),
                Some(DialogState::Url(kind)) => match kind {
                    UrlKind::YouTrack => "url-youtrack".to_string(),
                    UrlKind::Jira => "url-jira".to_string(),
                },
                None => "none".to_string(),
            },
            "confirm_delete" => state.confirm_delete.to_string(),
            "dialog_error" => state.dialog_error.clone().unwrap_or_default(),
            "example_link" => state.example_link_text.clone(),
            "issue_regexp" => state.issue_regexp_text.clone(),
            "link_regexp" => state.link_regexp_text.clone(),
            "url_text" => state.url_text.clone(),
            _ => return None,
        })
    }
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let register_error = keys().register(init.settings.as_ref()).err();
    let loaded = keys().load_all(init.settings.as_ref());
    let links = parse_links(loaded.get(KEY_LINKS));
    let state = Rc::new(RefCell::new(IssueNavigationState::new(links)));
    let issue_regexp = cx.new(|cx| InputState::new(window, cx));
    let link_regexp = cx.new(|cx| InputState::new(window, cx));
    let example_issue = cx.new(|cx| {
        InputState::new(window, cx).default_value(SharedString::from(DEFAULT_EXAMPLE_ISSUE))
    });
    let url = cx.new(|cx| InputState::new(window, cx));

    let mut subscriptions = Vec::new();
    for (field, input) in [
        ("issue_regexp", issue_regexp.clone()),
        ("link_regexp", link_regexp.clone()),
        ("example_issue", example_issue.clone()),
        ("url", url.clone()),
    ] {
        let state = Rc::clone(&state);
        let input_clone = input.clone();
        subscriptions.push(
            cx.subscribe(&input, move |_this, _, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let value = input_clone.read(cx).value().to_string();
                let mut state = state.borrow_mut();
                match field {
                    "issue_regexp" => {
                        state.issue_regexp_text = value;
                        state.refresh_feedback();
                    }
                    "link_regexp" => {
                        state.link_regexp_text = value;
                        state.refresh_feedback();
                    }
                    "example_issue" => {
                        state.example_issue_text = value;
                        state.refresh_feedback();
                    }
                    "url" => state.url_text = value,
                    _ => {}
                }
                cx.notify();
            }),
        );
    }
    let settings = init.settings;
    Box::new(VcsIssueNavigationModule {
        state,
        inputs: NavigationInputs {
            issue_regexp,
            link_regexp,
            example_issue,
            url,
        },
        settings,
        register_error,
        _subscriptions: subscriptions,
    })
}
