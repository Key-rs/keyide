//! 设置窗口「GitHub」与「GitLab」页（`vcs.github` / `vcs.gitlab`，Version Control 子页）。
//!
//! 布局对照本机实时补采真实参考帧 `.scratch/idea-ref/settings/vcs.github.png` 与
//! `vcs.gitlab.png`（884×692，页面 596×540；表格盒 596×413、工具栏 25px、空态两行、
//! 底部复选/超时/自定义服务器行）；行为参考 IDEA Community（Apache-2.0）
//! `GithubSettingsConfigurable` / `GitLabSettingsConfigurable` 页面结构（账户列表 +
//! 集成选项）。keyide 无 GitHub/GitLab OAuth/账户/自定义服务器服务，因此账户列表保持
//! 真实空态（不伪造账户），工具栏按钮禁用、空态链接文本仅作视觉/说明展示并登记未接线。
//!
//! 持久化（Application 作用域 raw key，前缀 `idea.settings.vcs.github` / `.gitlab`）：
//! - GitHub：`clone_using_ssh`(false)、`mark_opened_files_as_viewed`(false)、
//!   `unread_markers_on_pull_requests`(true)、`connection_timeout`(5，1..=3600)。
//! - GitLab：`mark_opened_files_as_viewed`(false)、`clone_using_ssh`(false)。

use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{ControlSpec, FormPageModule, FormPageSpec, FormRow};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;
const TABLE_W: f32 = 596.;
const TABLE_H: f32 = 413.;
const TOOLBAR_H: f32 = 25.;

const GITHUB_PREFIX: &str = "idea.settings.vcs.github";
const GITLAB_PREFIX: &str = "idea.settings.vcs.gitlab";

const EMPTY_TITLE: &str = "未添加任何账户";
const EMPTY_ACTION: &str = "添加帐户… (Alt+Insert)";

fn elem(prefix: &str, suffix: &str) -> String {
    format!("settings-{}-{suffix}", prefix.replace('.', "-"))
}

fn validate_timeout(value: &Value) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (1..=3600).contains(&number) => Ok(()),
        Some(_) => Err("请输入 1 到 3600 的数字".to_string()),
        None => Err("需要整数".to_string()),
    }
}

fn github_keys() -> RawKeySet {
    RawKeySet::new(GITHUB_PREFIX)
        .bool("clone_using_ssh", SettingScope::Application, false)
        .bool(
            "mark_opened_files_as_viewed",
            SettingScope::Application,
            false,
        )
        .bool(
            "unread_markers_on_pull_requests",
            SettingScope::Application,
            true,
        )
        .value(
            "connection_timeout",
            SettingScope::Application,
            keyide_platform::serde_json::json!(5),
            validate_timeout,
        )
}

fn gitlab_keys() -> RawKeySet {
    RawKeySet::new(GITLAB_PREFIX)
        .bool(
            "mark_opened_files_as_viewed",
            SettingScope::Application,
            false,
        )
        .bool("clone_using_ssh", SettingScope::Application, false)
}

fn account_table_elements(page_slug: &str, s: &Settings) -> Vec<AnyElement> {
    let mut children: Vec<AnyElement> = Vec::new();
    children.push(widgets::table_box(
        elem(page_slug, "table"),
        0.,
        0.,
        TABLE_W,
        TABLE_H,
        s,
        Vec::new(),
    ));
    let toolbar_children = vec![
        widgets::icon_button(
            elem(page_slug, "add"),
            "添加",
            widgets::PLUS_SVG,
            1.,
            0.,
            24.,
            24.,
            14.,
            false,
            s,
            |_, _, _| {},
        ),
        widgets::icon_button(
            elem(page_slug, "remove"),
            "移除",
            widgets::MINUS_SVG,
            26.,
            0.,
            24.,
            24.,
            14.,
            false,
            s,
            |_, _, _| {},
        ),
        widgets::icon_button(
            elem(page_slug, "edit"),
            "检查",
            widgets::CHECK_SVG,
            51.,
            0.,
            24.,
            24.,
            14.,
            false,
            s,
            |_, _, _| {},
        ),
    ];
    children.push(widgets::toolbar(
        elem(page_slug, "toolbar"),
        0.,
        0.,
        TABLE_W,
        TOOLBAR_H,
        s,
        toolbar_children,
    ));
    children.push(
        div()
            .id(SharedString::from(elem(page_slug, "empty-title")))
            .test_support()
            .aria_label(EMPTY_TITLE.to_string())
            .absolute()
            .left(px(0.))
            .top(px(140.))
            .w(px(TABLE_W))
            .h(px(16.))
            .flex()
            .justify_center()
            .text_size(px(widgets::TEXT_SIZE))
            .line_height(px(widgets::TEXT_LINE_HEIGHT))
            .text_color(s.text_secondary)
            .child(EMPTY_TITLE)
            .into_any_element(),
    );
    children.push(
        div()
            .id(SharedString::from(elem(page_slug, "empty-action")))
            .test_support()
            .aria_label(EMPTY_ACTION.to_string())
            .absolute()
            .left(px(0.))
            .top(px(160.))
            .w(px(TABLE_W))
            .h(px(16.))
            .flex()
            .justify_center()
            .text_size(px(widgets::TEXT_SIZE))
            .line_height(px(widgets::TEXT_LINE_HEIGHT))
            .text_color(s.link)
            .child(EMPTY_ACTION)
            .into_any_element(),
    );
    children
}

fn account_table_row(page_slug: &'static str) -> FormRow {
    FormRow::custom(
        "account-table-region",
        0.,
        0.,
        PAGE_WIDTH,
        PAGE_HEIGHT,
        move |_view, s, cx| {
            let _ = cx;
            let children = account_table_elements(page_slug, s);
            div()
                .relative()
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .children(children)
                .into_any_element()
        },
    )
}

fn build_github_spec() -> FormPageSpec {
    let slug = "vcs-github";
    FormPageSpec::new("vcs.github", GITHUB_PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(github_keys())
        .row(account_table_row(slug))
        .row(FormRow::checkbox(
            "clone_using_ssh",
            "使用 SSH 克隆 Git 仓库",
            0.,
            425.,
        ))
        .row(FormRow::checkbox(
            "mark_opened_files_as_viewed",
            "自动将打开的文件标记为已查看",
            0.,
            454.,
        ))
        .row(FormRow::checkbox(
            "unread_markers_on_pull_requests",
            "在列表中为拉取请求启用未读标记",
            0.,
            483.,
        ))
        .row(FormRow::label("timeout-label", "连接超时:", 0., 518., 100.))
        .row(FormRow::control(ControlSpec::int_input(
            "connection_timeout",
            1,
            3600,
            1,
            None,
            112.,
            512.,
            52.,
        )))
        .row(FormRow::label("timeout-unit", "秒", 172., 518., 80.))
}

fn build_gitlab_spec() -> FormPageSpec {
    let slug = "vcs-gitlab";
    FormPageSpec::new("vcs.gitlab", GITLAB_PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(gitlab_keys())
        .row(account_table_row(slug))
        .row(FormRow::checkbox(
            "mark_opened_files_as_viewed",
            "自动将打开的文件标记为已查看",
            0.,
            425.,
        ))
        .row(FormRow::checkbox(
            "clone_using_ssh",
            "使用 SSH 克隆",
            0.,
            454.,
        ))
        .row(FormRow::label(
            "custom-servers",
            "› 自定义服务器",
            0.,
            503.,
            160.,
        ))
        .row(FormRow::separator(
            "custom-servers-line",
            128.,
            509.,
            PAGE_WIDTH - 128.,
        ))
}

pub(super) fn init_github_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let spec = build_github_spec();
    let _ = spec.keys.register(init.settings.as_ref());
    Box::new(FormPageModule::new(window, cx, init, spec))
}

pub(super) fn init_gitlab_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let spec = build_gitlab_spec();
    let _ = spec.keys.register(init.settings.as_ref());
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::serde_json::json;

    #[test]
    fn account_page_schemas_validate_timeout_and_defaults() {
        let keys = github_keys();
        let defaults = keys.load_all(None);
        assert_eq!(defaults.get("clone_using_ssh"), Some(&json!(false)));
        assert_eq!(
            defaults.get("unread_markers_on_pull_requests"),
            Some(&json!(true))
        );
        assert_eq!(defaults.get("connection_timeout"), Some(&json!(5)));
        assert!(validate_timeout(&json!(1)).is_ok());
        assert!(validate_timeout(&json!(3600)).is_ok());
        assert!(validate_timeout(&json!(0)).is_err());
        assert!(validate_timeout(&json!(3601)).is_err());
        assert!(validate_timeout(&json!("5")).is_err());
        let gitlab = gitlab_keys();
        let defaults = gitlab.load_all(None);
        assert_eq!(defaults.get("clone_using_ssh"), Some(&json!(false)));
        assert_eq!(
            defaults.get("mark_opened_files_as_viewed"),
            Some(&json!(false))
        );
        assert_eq!(
            elem("vcs.github", "empty-title"),
            "settings-vcs-github-empty-title"
        );
        assert_eq!(elem("vcs.gitlab", "table"), "settings-vcs-gitlab-table");
    }
}
