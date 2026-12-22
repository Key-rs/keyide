//! 设置窗口「日志 / Log」页（`vcs.log`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`VcsLogConfigurable.kt`、
//! `VcsLogApplicationSettings.kt`、`VcsLogSharedSettings.java`、
//! `FileHistoryUiProperties.kt`、`VcsLogDefaultColumn.kt`、`VcsLogColumnUtil.kt`
//! 与 `.scratch/specs/vcs-log.md`；几何按 2026-12-22 补采真实
//! `.scratch/idea-ref/settings/vcs.log.png`（884×692，Git 工程，内容宽 582、页面可纵向滚动）。
//!
//! 页面只保留本页 key schema、布局坐标、文案与真实工程 VCS 能力判断；状态、输入同步、校验、
//! 稀疏 Apply、列 order/visibility 语义、条件行与控件由 `form` 公共框架承载。
//!
//! 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.log`，共 18 键）：
//! - Application（对应 IDEA vcs.xml 的 `Vcs.Log.App.Settings`）：
//!   `app_compact_references_view`(true)、`app_show_tag_names`(false)、
//!   `app_prefer_commit_date`(false)、`app_labels_left_aligned`(false)、
//!   `app_show_changes_from_parents`(false)、`app_show_issue_preview_on_hover`(true)、
//!   `app_show_issue_preview_on_hover_delay`(500，0..=2500)、`app_show_diff_preview`(false)、
//!   `app_diff_preview_vertical_split`(true=底部/false=右侧)、`app_column_order`（字符串数组，
//!   默认 `["Default.Root","Default.Subject","Default.Author","Default.Date"]`）、
//!   `app_column_visibility`（object<string,bool>，默认 {}）；
//! - Project：`indexing_enabled`(true)、`file_history_show_details`(false)、
//!   `file_history_show_root_names`(false)、`file_history_show_diff_preview`(true)、
//!   `file_history_diff_preview_vertical_split`(false=右侧)、`file_history_column_order`
//!   （默认 `["Default.Root","Default.Author","Default.Date","Default.Subject"]`）、
//!   `file_history_column_visibility`（默认 {}）。
//!
//! 延迟输入校验沿用框架中文消息（`请输入数字` / `请输入 0 到 2500 的数字`）并阻止 Apply；
//! Indexing/File History 分组按真实 `Project::root()` + `vcs::detect` 的
//! `capabilities().history` 近似显隐；无 VCS Log/索引/File History 运行时，仅持久化设置。

use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_platform::vcs;
use keyide_ui::api::kit::{Context, Window};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{
    ColumnSpec, Cond, ControlSpec, FormPageModule, FormPageSpec, FormRow,
};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.log";
const PREFIX: &str = "idea.settings.vcs.log";
const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT_MIN: f32 = 540.;
const PAGE_HEIGHT_FULL: f32 = 870.;

const APP_COMPACT: &str = "app_compact_references_view";
const APP_TAG: &str = "app_show_tag_names";
const APP_PREFER: &str = "app_prefer_commit_date";
const APP_LABELS_LEFT: &str = "app_labels_left_aligned";
const APP_PARENTS: &str = "app_show_changes_from_parents";
const APP_ISSUE: &str = "app_show_issue_preview_on_hover";
const APP_DELAY: &str = "app_show_issue_preview_on_hover_delay";
const APP_DIFF: &str = "app_show_diff_preview";
const APP_SPLIT: &str = "app_diff_preview_vertical_split";
const APP_ORDER: &str = "app_column_order";
const APP_VIS: &str = "app_column_visibility";
const INDEXING: &str = "indexing_enabled";
const FH_DETAILS: &str = "file_history_show_details";
const FH_NAMES: &str = "file_history_show_root_names";
const FH_DIFF: &str = "file_history_show_diff_preview";
const FH_SPLIT: &str = "file_history_diff_preview_vertical_split";
const FH_ORDER: &str = "file_history_column_order";
const FH_VIS: &str = "file_history_column_visibility";

const APP_DEFAULT_ORDER: &[&str] = &[
    "Default.Root",
    "Default.Subject",
    "Default.Author",
    "Default.Date",
];
const FH_DEFAULT_ORDER: &[&str] = &[
    "Default.Root",
    "Default.Author",
    "Default.Date",
    "Default.Subject",
];

fn validate_range(value: &Value, min: i64, max: i64) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (min..=max).contains(&number) => Ok(()),
        Some(number) => Err(format!("取值 {number} 超出范围 {min}..={max}")),
        None => Err("需要整数".to_string()),
    }
}

fn validate_string_array(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("需要字符串数组".to_string());
    };
    if items.iter().all(Value::is_string) {
        Ok(())
    } else {
        Err("数组项必须为字符串".to_string())
    }
}

fn validate_visibility(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("需要对象".to_string());
    };
    for (key, item) in object {
        if key.trim().is_empty() {
            return Err("列 id 不能为空".to_string());
        }
        if !item.is_boolean() {
            return Err(format!("列 {key} 的可见性需要布尔值"));
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool(APP_COMPACT, SettingScope::Application, true)
        .bool(APP_TAG, SettingScope::Application, false)
        .bool(APP_PREFER, SettingScope::Application, false)
        .bool(APP_LABELS_LEFT, SettingScope::Application, false)
        .bool(APP_PARENTS, SettingScope::Application, false)
        .bool(APP_ISSUE, SettingScope::Application, true)
        .value(
            APP_DELAY,
            SettingScope::Application,
            json!(500),
            move |value| validate_range(value, 0, 2500),
        )
        .bool(APP_DIFF, SettingScope::Application, false)
        .bool(APP_SPLIT, SettingScope::Application, true)
        .value(
            APP_ORDER,
            SettingScope::Application,
            json!(APP_DEFAULT_ORDER),
            validate_string_array,
        )
        .value(
            APP_VIS,
            SettingScope::Application,
            json!({}),
            validate_visibility,
        )
        .bool(INDEXING, SettingScope::Project, true)
        .bool(FH_DETAILS, SettingScope::Project, false)
        .bool(FH_NAMES, SettingScope::Project, false)
        .bool(FH_DIFF, SettingScope::Project, true)
        .bool(FH_SPLIT, SettingScope::Project, false)
        .value(
            FH_ORDER,
            SettingScope::Project,
            json!(FH_DEFAULT_ORDER),
            validate_string_array,
        )
        .value(
            FH_VIS,
            SettingScope::Project,
            json!({}),
            validate_visibility,
        )
}

fn log_groups_available(project: Option<&Project>, application: Option<&Application>) -> bool {
    let (Some(project), Some(application)) = (project, application) else {
        return false;
    };
    let Some(root) = project.root() else {
        return false;
    };
    vcs::detect(application, root).is_some_and(|provider| provider.capabilities().history)
}

fn columns() -> Vec<ColumnSpec> {
    vec![
        ColumnSpec {
            id: "Default.Author",
            key: "author",
            label: "作者",
        },
        ColumnSpec {
            id: "Default.Hash",
            key: "hash",
            label: "哈希",
        },
        ColumnSpec {
            id: "Default.Date",
            key: "date",
            label: "日期",
        },
        ColumnSpec {
            id: "Git.GpgSignature",
            key: "gpg",
            label: "GPG 签名",
        },
    ]
}

fn build_spec(project: Option<Project>, application: Option<Application>) -> FormPageSpec {
    let groups: Rc<dyn Fn() -> bool> =
        Rc::new(move || log_groups_available(project.as_ref(), application.as_ref()));
    let visible = |groups: &Rc<dyn Fn() -> bool>| {
        let groups = Rc::clone(groups);
        move || groups()
    };
    let height_flag = Rc::clone(&groups);

    FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT_FULL)
        .with_keys(keys())
        .height_when(move || {
            if height_flag() {
                PAGE_HEIGHT_FULL
            } else {
                PAGE_HEIGHT_MIN
            }
        })
        .row(FormRow::group_title(
            "view-options-title",
            "视图选项",
            0.,
            0.,
        ))
        .row(FormRow::separator("view-options-line", 83., 9., 499.))
        .row(FormRow::checkbox(
            APP_COMPACT,
            "仅在表中显示提交的第一个引用",
            24.,
            29.,
        ))
        .row(FormRow::checkbox(APP_TAG, "在表中显示标签名称", 24., 58.))
        .row(FormRow::checkbox(
            APP_PREFER,
            "显示提交更改的时间，而不是创建时间",
            24.,
            87.,
        ))
        .row(FormRow::checkbox(
            APP_LABELS_LEFT,
            "在提交消息左侧显示引用",
            24.,
            116.,
        ))
        .row(FormRow::checkbox(
            APP_PARENTS,
            "分别显示对每个合并提交所做的更改",
            24.,
            145.,
        ))
        .row(FormRow::checkbox(
            APP_ISSUE,
            "将鼠标悬停在问题 ID 上时显示问题预览",
            24.,
            179.,
        ))
        .row(FormRow::control(
            ControlSpec::int_input(APP_DELAY, 0, 2500, 250, Some("毫秒"), 365., 174., 66.)
                .unit_at(445., 180., 50., 16.),
        ))
        .row(FormRow::checkbox(APP_DIFF, "显示差异预览面板", 24., 214.))
        .row(FormRow::label(
            "app-diff-location-label",
            "位置:",
            48.,
            243.,
            60.,
        ))
        .row(
            FormRow::radio(
                "app-diff-location-bottom",
                APP_SPLIT,
                true,
                "底部",
                116.,
                243.,
            )
            .enabled_if(Cond::bool_is(APP_DIFF, true)),
        )
        .row(
            FormRow::radio(
                "app-diff-location-right",
                APP_SPLIT,
                false,
                "右侧",
                199.,
                243.,
            )
            .enabled_if(Cond::bool_is(APP_DIFF, true)),
        )
        .row(FormRow::group_title(
            "app-columns-title",
            "可见列",
            24.,
            292.,
        ))
        .row(FormRow::separator("app-columns-line", 122., 301., 460.))
        .row(FormRow::column_set(
            "app-column",
            APP_ORDER,
            APP_VIS,
            columns(),
            48.,
            321.,
        ))
        .row(
            FormRow::group_title("indexing-title", "正在编制索引", 0., 457.)
                .visible_when(visible(&groups)),
        )
        .row(FormRow::separator("indexing-line", 56., 466., 526.).visible_when(visible(&groups)))
        .row(
            FormRow::checkbox(INDEXING, "为项目启用索引编制", 24., 486.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::comment_block(
                "indexing-comment",
                "改进 IDE 中对变更历史记录的处理",
                48.,
                509.,
                420.,
                15.,
            )
            .visible_when(visible(&groups)),
        )
        .row(
            FormRow::group_title("file-history-title", "文件历史记录", 0., 557.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::separator("file-history-line", 86., 566., 496.).visible_when(visible(&groups)),
        )
        .row(
            FormRow::checkbox(FH_DETAILS, "显示详细信息面板", 24., 586.)
                .visible_when(visible(&groups)),
        )
        .row(FormRow::checkbox(FH_NAMES, "显示文件名", 24., 615.).visible_when(visible(&groups)))
        .row(
            FormRow::checkbox(FH_DIFF, "显示差异预览面板", 24., 644.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::label("file-history-diff-location-label", "位置:", 48., 673., 60.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::radio(
                "file-history-diff-location-bottom",
                FH_SPLIT,
                true,
                "底部",
                116.,
                673.,
            )
            .enabled_if(Cond::bool_is(FH_DIFF, true))
            .visible_when(visible(&groups)),
        )
        .row(
            FormRow::radio(
                "file-history-diff-location-right",
                FH_SPLIT,
                false,
                "右侧",
                199.,
                673.,
            )
            .enabled_if(Cond::bool_is(FH_DIFF, true))
            .visible_when(visible(&groups)),
        )
        .row(
            FormRow::group_title("file-history-columns-title", "可见列", 24., 722.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::separator("file-history-columns-line", 122., 731., 460.)
                .visible_when(visible(&groups)),
        )
        .row(
            FormRow::column_set(
                "file-history-column",
                FH_ORDER,
                FH_VIS,
                columns(),
                48.,
                751.,
            )
            .visible_when(visible(&groups)),
        )
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let spec = build_spec(init.project.clone(), init.application.clone());
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_groups_require_real_project_and_vcs_capability() {
        assert!(!log_groups_available(None, None));
        let spec = build_spec(None, None);
        assert_eq!(spec.keys.specs().count(), 18);
        assert_eq!(spec.page_id, PAGE_ID);
    }
}
