//! 设置窗口「阅读器模式」页（`editor.reader-mode`，IDE 自有非 VCS 页）。
//!
//! 规格依据 `.scratch/specs/editor-reader-mode.md`（`ReaderModeConfigurable.kt` /
//! `ReaderModeSettings.kt` / `VisualFormattingSchemesCombo.kt` 与本机中文语言包）：
//! - 页面为 `projectConfigurable`，全部字段写 Project 作用域 raw key（前缀
//!   `idea.settings.reader-mode`，与旧通用伪键 `idea.settings.editor.reader-mode.*` 隔离）；
//! - 控件：顶部 `进入阅读器模式` 复选框 + 两行高度说明、`在阅读器模式中显示:` 分组标题、
//!   缩进子项 6 个复选框（其中一个带右侧说明 `增大 1.2`）、`按照首选样式设置代码格式`
//!   复选框、两个单选项（第二项带考样式方案下拉）、参考图坐标全部按 884×692 实测取得；
//! - 联动：`enabled=false` 时除顶部复选框外整页禁用；`enable_visual_formatting=false` 时
//!   两个单选项与下拉禁用；`use_active_scheme_for_visual_formatting=true` 时下拉禁用；
//!   禁用控件保留草稿值并按源码在 Apply 时写出（与源码禁用不丢值一致）；
//! - 方案列表只包含 keyide 真实内置的 `Default`（显示 `默认 IDE`），不伪造其他方案；
//! - keyide 无 reader mode 编辑器运行时/全局文档渲染/字体连字服务，Apply 只持久化并刷新
//!   页面；全局禁用与跳转分支按规格当前不显示（不伪造链接）。
//!
//! 本页是「新页面公共框架」首个真实页面：使用 `widgets.rs` 组件层、`RawKeySet` +
//! `FormPageSpec`/`FormState` 声明式绑定、`SettingsPageModule` 注册表与统一测试底座。

use keyide_platform::serde_json::{Value, json};

use super::SettingsPagesHost;
use super::form::{ChoiceOption, Cond, ControlSpec, FormPageModule, FormPageSpec, FormRow};
use super::raw_keys::RawKeySet;
use super::registry::PageInitContext;

const PAGE_ID: &str = "editor.reader-mode";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("reader-mode");

fn validate_scheme(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("阅读器模式方案需要对象".to_string());
    };
    match object.get("name") {
        Some(Value::String(_)) | Some(Value::Null) => {}
        Some(_) => return Err("阅读器模式方案名需要字符串或 null".to_string()),
        None => return Err("阅读器模式方案缺少 name".to_string()),
    }
    match object.get("is_project_level") {
        Some(Value::Bool(_)) => {}
        Some(_) => return Err("阅读器模式方案 is_project_level 需要布尔值".to_string()),
        None => return Err("阅读器模式方案缺少 is_project_level".to_string()),
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool(
            "enabled",
            keyide_platform::settings::SettingScope::Project,
            true,
        )
        .bool(
            "show_rendered_docs",
            keyide_platform::settings::SettingScope::Project,
            true,
        )
        .bool(
            "show_warnings",
            keyide_platform::settings::SettingScope::Project,
            false,
        )
        .bool(
            "show_ligatures",
            keyide_platform::settings::SettingScope::Project,
            false,
        )
        .bool(
            "increase_line_spacing",
            keyide_platform::settings::SettingScope::Project,
            false,
        )
        .bool(
            "show_inlay_hints",
            keyide_platform::settings::SettingScope::Project,
            true,
        )
        .bool(
            "enable_visual_formatting",
            keyide_platform::settings::SettingScope::Project,
            true,
        )
        .bool(
            "use_active_scheme_for_visual_formatting",
            keyide_platform::settings::SettingScope::Project,
            true,
        )
        .value(
            "visual_formatting_chosen_scheme",
            keyide_platform::settings::SettingScope::Project,
            json!({"name": "Default", "is_project_level": false}),
            validate_scheme,
        )
}

/// 构建声明式表单规格（页面坐标均为相对设置页原点 596×540 的实测像素）。
pub(super) fn build_spec() -> FormPageSpec {
    let enabled = Cond::bool_is("enabled", true);
    let format_enabled = enabled
        .clone()
        .and(Cond::bool_is("enable_visual_formatting", true));
    let scheme_combo = ControlSpec::combo(
        "visual_formatting_chosen_scheme",
        vec![ChoiceOption::new(
            "default",
            "默认 IDE",
            json!({"name": "Default", "is_project_level": false}),
        )],
        173.,
        295.,
        132.,
    )
    .enabled_if(Cond::bool_is(
        "use_active_scheme_for_visual_formatting",
        false,
    ));

    FormPageSpec::new(PAGE_ID, PREFIX, 596., 540.)
        .with_keys(keys())
        .row(FormRow::checkbox("enabled", "进入阅读器模式", 0., 0.))
        .row(FormRow::comment(
            "enabled-comment",
            "可用于库和只读文件。使用下面的选项以便于读取代码。",
            24.,
            26.,
            560.,
            36.,
        ))
        .row(FormRow::group_title(
            "group-title",
            "在阅读器模式中显示:",
            24.,
            70.,
        ))
        .row(
            FormRow::checkbox("show_rendered_docs", "渲染的文档注释", 48., 92.)
                .enabled_if(enabled.clone()),
        )
        .row(
            FormRow::checkbox("show_warnings", "错误和警告高亮显示、检查微件", 48., 121.)
                .enabled_if(enabled.clone()),
        )
        .row(FormRow::checkbox("show_ligatures", "字体连写", 48., 150.).enabled_if(enabled.clone()))
        .row(
            FormRow::checkbox("increase_line_spacing", "增大行高", 48., 179.)
                .enabled_if(enabled.clone())
                .right_comment("增大 1.2", 205.),
        )
        .row(
            FormRow::checkbox(
                "show_inlay_hints",
                "用法、继承者和相关问题的代码视觉提示",
                48.,
                208.,
            )
            .enabled_if(enabled.clone()),
        )
        .row(
            FormRow::checkbox(
                "enable_visual_formatting",
                "按照首选样式设置代码格式",
                24.,
                237.,
            )
            .enabled_if(enabled.clone()),
        )
        .row(
            FormRow::radio(
                "use-active",
                "use_active_scheme_for_visual_formatting",
                true,
                "使用有效方案: 默认",
                48.,
                266.,
            )
            .enabled_if(format_enabled.clone()),
        )
        .row(
            FormRow::radio(
                "choose-scheme",
                "use_active_scheme_for_visual_formatting",
                false,
                "选择方案:",
                48.,
                301.,
            )
            .enabled_if(format_enabled)
            .trailing(scheme_combo),
        )
}

pub(super) fn init_page(
    window: &mut crate::api::kit::Window,
    cx: &mut crate::api::kit::Context<SettingsPagesHost>,
    init: PageInitContext,
) -> FormPageModule {
    FormPageModule::new(window, cx, init, build_spec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_has_real_keys_and_measured_geometry() {
        let spec = build_spec();
        assert_eq!(spec.page_id, PAGE_ID);
        assert_eq!(spec.root_id(), "settings-editor-reader-mode-page");
        assert_eq!(spec.keys.specs().count(), 9);
        let defaults = spec.keys.load_all(None);
        assert_eq!(defaults.get("enabled"), Some(&json!(true)));
        assert_eq!(defaults.get("show_warnings"), Some(&json!(false)));
        assert_eq!(
            defaults.get("visual_formatting_chosen_scheme"),
            Some(&json!({"name": "Default", "is_project_level": false}))
        );
        assert_eq!(spec.rows.len(), 11);
        // checkbox/radio 槽位坐标与参考测量一致。
        assert_eq!((spec.rows[0].x, spec.rows[0].y), (0., 0.));
        assert_eq!((spec.rows[3].x, spec.rows[3].y), (48., 92.));
        assert_eq!((spec.rows[10].x, spec.rows[10].y), (48., 301.));
    }
}
