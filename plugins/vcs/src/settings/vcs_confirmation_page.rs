//! 设置窗口「确认 / Confirmation」页（`vcs.confirmation`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`VcsGeneralSettingsConfigurable.kt`、
//! `VcsGeneralEditorOptionsExtension.kt`、`OptionsAndConfirmations.java`、
//! `VcsConfiguration.java`、`VcsContentAnnotationSettings.java`、
//! `ReadonlyStatusHandlerImpl.java`、`VcsApplicationSettings.java` 与
//! `.scratch/specs/vcs-confirmation.md`；几何对照 `.scratch/idea-ref/settings/vcs.confirmation.png`
//! （884×692 真实参考，内容宽 582、首屏纵向滚动）。
//!
//! 页面仅保留本页 key schema、布局坐标、文案与真实 provider/插件可见性数据；状态、输入同步、
//! 校验、稀疏 Apply、discard/reopen、标准控件与弹层由 `form` 公共框架承载。
//!
//! 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.confirmation`，共 18 键）：
//! - Project：`add_confirmation` / `remove_confirmation`（三态枚举，默认 ask）、
//!   `add_external_files_silently`（false）、`options_before`（仅 false 项的 JSON object，
//!   缺省 true）、`readonly_show_dialog`（true）、`check_locally_changed_conflicts_in_background`
//!   （false）、`changed_on_server_interval`（60，5..=28800，step 5）、`show_changed_in_last`
//!   （false）、`changed_in_last_days`（31，1..=31）、`show_dirty_recursively`（false）、
//!   `show_patch_in_explorer`（ask/no/yes）、`reload_context`（true）、`limit_history`（true）、
//!   `maximum_history_rows`（1000，10..=1_000_000，step 10）；
//! - Application：`show_drop_commit_dialog`（true）、`show_lst_gutter_markers` /
//!   `show_lst_error_stripe_markers` / `show_whitespaces_in_lst`（均 true）。
//!
//! 真实数据源：`Show options before` 只渲染已启用 `VcsProvider::settings_support()` 声明的标准
//! 选项（当前 Git 仅 `Update`）；Git drop commits 行仅在 Git 插件启用且 provider 已注册时显示。
//! 运行时未接线：确认弹窗、只读解锁、冲突检查、内容标注、dirty 递归高亮、补丁揭示、历史行数、
//! Git drop 确认与 Line Status Tracker gutter 刷新均只持久化，不伪造消费端行为。

use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_platform::vcs::{VCS_STANDARD_OPTIONS, providers};
use keyide_ui::api::kit::{Context, Window};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{
    ChoiceOption, Cond, ControlSpec, FormPageModule, FormPageSpec, FormRow, MapOptionItem,
    MapOptionsResolver,
};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.confirmation";
const PREFIX: &str = "idea.settings.vcs.confirmation";
const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT: f32 = 720.;

const KEY_ADD: &str = "add_confirmation";
const KEY_REMOVE: &str = "remove_confirmation";
const KEY_ADD_EXTERNAL: &str = "add_external_files_silently";
const KEY_OPTIONS: &str = "options_before";
const KEY_READONLY: &str = "readonly_show_dialog";
const KEY_CONFLICTS: &str = "check_locally_changed_conflicts_in_background";
const KEY_INTERVAL: &str = "changed_on_server_interval";
const KEY_CHANGED_LAST: &str = "show_changed_in_last";
const KEY_DAYS: &str = "changed_in_last_days";
const KEY_DIRTY: &str = "show_dirty_recursively";
const KEY_PATCH: &str = "show_patch_in_explorer";
const KEY_RELOAD: &str = "reload_context";
const KEY_LIMIT_HISTORY: &str = "limit_history";
const KEY_MAX_ROWS: &str = "maximum_history_rows";
const KEY_DROP_COMMIT: &str = "show_drop_commit_dialog";
const KEY_LST_GUTTER: &str = "show_lst_gutter_markers";
const KEY_LST_ERROR: &str = "show_lst_error_stripe_markers";
const KEY_LST_WS: &str = "show_whitespaces_in_lst";

const CONFIRM_VALUES: &[&str] = &["ask", "do_nothing_silently", "do_action_silently"];
const PATCH_VALUES: &[&str] = &["ask", "no", "yes"];

fn validate_range(value: &Value, min: i64, max: i64) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (min..=max).contains(&number) => Ok(()),
        Some(number) => Err(format!("取值 {number} 超出范围 {min}..={max}")),
        None => Err("需要整数".to_string()),
    }
}

fn validate_options(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("需要对象".to_string());
    };
    for (key, item) in object {
        if key.trim().is_empty() {
            return Err("选项 id 不能为空".to_string());
        }
        if !item.is_boolean() {
            return Err(format!("选项 {key} 需要布尔值"));
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .choice(KEY_ADD, SettingScope::Project, "ask", CONFIRM_VALUES)
        .choice(KEY_REMOVE, SettingScope::Project, "ask", CONFIRM_VALUES)
        .bool(KEY_ADD_EXTERNAL, SettingScope::Project, false)
        .value(
            KEY_OPTIONS,
            SettingScope::Project,
            json!({}),
            validate_options,
        )
        .bool(KEY_READONLY, SettingScope::Project, true)
        .bool(KEY_CONFLICTS, SettingScope::Project, false)
        .value(
            KEY_INTERVAL,
            SettingScope::Project,
            json!(60),
            move |value| validate_range(value, 5, 28_800),
        )
        .bool(KEY_CHANGED_LAST, SettingScope::Project, false)
        .value(KEY_DAYS, SettingScope::Project, json!(31), move |value| {
            validate_range(value, 1, 31)
        })
        .bool(KEY_DIRTY, SettingScope::Project, false)
        .choice(KEY_PATCH, SettingScope::Project, "ask", PATCH_VALUES)
        .bool(KEY_RELOAD, SettingScope::Project, true)
        .bool(KEY_LIMIT_HISTORY, SettingScope::Project, true)
        .value(
            KEY_MAX_ROWS,
            SettingScope::Project,
            json!(1000),
            move |value| validate_range(value, 10, 1_000_000),
        )
        .bool(KEY_DROP_COMMIT, SettingScope::Application, true)
        .bool(KEY_LST_GUTTER, SettingScope::Application, true)
        .bool(KEY_LST_ERROR, SettingScope::Application, true)
        .bool(KEY_LST_WS, SettingScope::Application, true)
}

fn confirm_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::string("ask", "询问", "ask"),
        ChoiceOption::string("do_nothing_silently", "不添加", "do_nothing_silently"),
        ChoiceOption::string("do_action_silently", "无提示添加", "do_action_silently"),
    ]
}

fn remove_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::string("ask", "询问", "ask"),
        ChoiceOption::string("do_nothing_silently", "不移除", "do_nothing_silently"),
        ChoiceOption::string("do_action_silently", "无提示移除", "do_action_silently"),
    ]
}

fn patch_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::string("ask", "询问", "ask"),
        ChoiceOption::string("no", "不执行任何操作", "no"),
        ChoiceOption::string("yes", "在 资源管理器 中显示", "yes"),
    ]
}

fn standard_option_label(id: &'static str) -> &'static str {
    match id {
        "Add" => "添加",
        "Remove" => "移除",
        "Checkout" => "签出",
        "Update" => "更新",
        "Status" => "状态",
        "Edit" => "编辑",
        other => other,
    }
}

fn visible_option_items(application: Option<&Application>) -> Vec<MapOptionItem> {
    let Some(application) = application else {
        return Vec::new();
    };
    let active_providers: Vec<_> = providers(application)
        .into_iter()
        .filter(|provider| application.is_plugin_enabled(provider.id()).unwrap_or(true))
        .collect();
    let mut items = Vec::new();
    for id in VCS_STANDARD_OPTIONS {
        let mut applicable: Vec<String> = Vec::new();
        for provider in &active_providers {
            let support = provider.settings_support();
            if support.standard_options.contains(id)
                && !support.display_name.is_empty()
                && !applicable.iter().any(|name| name == support.display_name)
            {
                applicable.push(support.display_name.to_string());
            }
        }
        if !applicable.is_empty() {
            items.push(MapOptionItem {
                key: (*id).to_string(),
                label: standard_option_label(id).to_string(),
            });
        }
    }
    items
}

fn git_extension_visible(application: Option<&Application>) -> bool {
    let Some(application) = application else {
        return false;
    };
    if !application.is_plugin_enabled("git").unwrap_or(true) {
        return false;
    }
    providers(application)
        .iter()
        .any(|provider| provider.id() == "git")
}

fn build_spec(application: Option<Application>) -> FormPageSpec {
    let options_application = application.clone();
    let options_resolver: MapOptionsResolver =
        Rc::new(move || visible_option_items(options_application.as_ref()));
    let drop_visible = Rc::new(move || git_extension_visible(application.as_ref()));

    let mut spec = FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT).with_keys(keys());
    spec = spec
        .row(FormRow::group_title("confirmation-title", "确认", 7., 0.))
        .row(FormRow::separator("confirmation-line", 88., 9., 494.))
        .row(FormRow::label(
            "when-created-label",
            "当文件被创建时:",
            31.,
            35.,
            140.,
        ))
        .row(FormRow::control(
            ControlSpec::combo(KEY_ADD, confirm_options(), 172., 29., 113.).compact_combo(),
        ))
        .row(
            FormRow::checkbox(
                KEY_ADD_EXTERNAL,
                "应用于在 IntelliJ IDEA 外部创建的文件",
                301.,
                35.,
            )
            .enabled_if(Cond::value_eq(KEY_ADD, json!("do_action_silently"))),
        )
        .row(FormRow::label(
            "when-deleted-label",
            "当文件被删除时:",
            31.,
            75.,
            140.,
        ))
        .row(FormRow::control(
            ControlSpec::combo(KEY_REMOVE, remove_options(), 172., 69., 136.).compact_combo(),
        ))
        .row(FormRow::label(
            "show-options-label",
            "进行以下操作之前显示选项:",
            31.,
            109.,
            172.,
        ))
        .row(FormRow::map_options(
            KEY_OPTIONS,
            options_resolver,
            208.,
            109.,
        ))
        .row(FormRow::checkbox(
            KEY_READONLY,
            "如果尝试编辑只读文件，则要求将其解锁",
            31.,
            138.,
        ))
        .row(
            FormRow::checkbox(KEY_DROP_COMMIT, "要求确认删除提交", 31., 167.).visible_when({
                let visible = Rc::clone(&drop_visible);
                move || visible()
            }),
        )
        .row(
            FormRow::comment_block("drop-comment", "适用于 Git", 55., 190., 200., 15.)
                .visible_when({
                    let visible = Rc::clone(&drop_visible);
                    move || visible()
                }),
        )
        .row(FormRow::group_title("changes-title", "更改", 7., 239.))
        .row(FormRow::separator("changes-line", 63., 248., 519.))
        .row(FormRow::checkbox(
            KEY_CONFLICTS,
            "检查与服务器冲突的时间间隔",
            31.,
            273.,
        ))
        .row(FormRow::control(
            ControlSpec::spinner(KEY_INTERVAL, 5, 28_800, 5, Some("分钟"), 292., 268., 93.)
                .unit_at(391., 274., 60., 16.)
                .enabled_if(Cond::bool_is(KEY_CONFLICTS, true)),
        ))
        .row(FormRow::checkbox(
            KEY_CHANGED_LAST,
            "高亮显示以下时间内更改的文件:",
            31.,
            313.,
        ))
        .row(FormRow::control(
            ControlSpec::spinner(KEY_DAYS, 1, 31, 1, Some("天"), 254., 308., 82.)
                .unit_at(342., 314., 40., 16.)
                .enabled_if(Cond::bool_is(KEY_CHANGED_LAST, true)),
        ))
        .row(FormRow::comment_block(
            "changed-comment",
            "修改的文件将在外部堆栈跟踪和调试时高亮显示。",
            55.,
            342.,
            380.,
            30.,
        ))
        .row(FormRow::checkbox(
            KEY_DIRTY,
            "在项目树中高亮显示包含已修改文件的目录",
            31.,
            386.,
        ))
        .row(FormRow::label("patch-label", "创建补丁时:", 7., 441., 140.))
        .row(FormRow::control(
            ControlSpec::combo(KEY_PATCH, patch_options(), 146., 435., 141.)
                .compact_combo()
                .menu_min_width(160.),
        ))
        .row(FormRow::checkbox(
            KEY_RELOAD,
            "切换分支时还原工作区(&B)",
            7.,
            475.,
        ))
        .row(FormRow::comment_block(
            "reload-comment",
            "工作区是一组打开的文件、当前运行配置以及与分支关联的断点。",
            31.,
            498.,
            380.,
            30.,
        ))
        .row(FormRow::checkbox(
            KEY_LIMIT_HISTORY,
            "将历史记录限制为",
            7.,
            547.,
        ))
        .row(FormRow::control(
            ControlSpec::spinner(
                KEY_MAX_ROWS,
                10,
                1_000_000,
                10,
                Some("行"),
                123.,
                542.,
                115.,
            )
            .unit_at(244., 548., 40., 16.)
            .enabled_if(Cond::bool_is(KEY_LIMIT_HISTORY, true)),
        ))
        .row(FormRow::group_title("gutter-title", "装订区域", 7., 590.))
        .row(FormRow::separator("gutter-line", 50., 599., 532.))
        .row(FormRow::checkbox(
            KEY_LST_GUTTER,
            "在装订区域中高亮显示修改的行",
            31.,
            625.,
        ))
        .row(
            FormRow::checkbox(
                KEY_LST_ERROR,
                "在滚动条上的错误条纹中高亮显示修改的行",
                55.,
                654.,
            )
            .enabled_if(Cond::bool_is(KEY_LST_GUTTER, true)),
        )
        .row(
            FormRow::checkbox(
                KEY_LST_WS,
                "使用不同颜色高亮显示具有仅空格修改的行",
                55.,
                683.,
            )
            .enabled_if(Cond::bool_is(KEY_LST_GUTTER, true)),
        );
    spec
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let spec = build_spec(init.application.clone());
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_vcs_provider_hides_options_and_git_extension() {
        assert!(visible_option_items(None).is_empty());
        assert!(!git_extension_visible(None));
    }

    #[test]
    fn spec_declares_all_keys_and_real_geometry_entries() {
        let spec = build_spec(None);
        assert_eq!(spec.page_id, PAGE_ID);
        assert_eq!(spec.keys.specs().count(), 18);
        assert_eq!(spec.width, PAGE_WIDTH);
        assert_eq!(spec.height, PAGE_HEIGHT);
    }
}
