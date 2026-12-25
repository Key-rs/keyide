//! IDEA LivePreviewAndBuiltInServerSettings: the reload behavior section is independent of server providers.

use gpui_kit::{Context, Window};
use keyide_platform::preview::{PREFIX, PreviewSurface, ReloadMode};
use keyide_platform::settings::SettingScope;

use super::form::{ChoiceOption, ControlSpec, FormPageModule, FormPageSpec, FormRow};
use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPagesHost};

const PAGE: &str = "tools.web-browsers.live-preview";

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> FormPageModule {
    let chinese = init
        .application
        .as_ref()
        .is_none_or(|app| app.i18n().locale().starts_with("zh"));
    let text = |zh, en| if chinese { zh } else { en };
    let surfaces = [
        (
            PreviewSurface::Browser,
            text("在浏览器中重新加载页面：", "Reload page in browser:"),
            28.,
        ),
        (
            PreviewSurface::Embedded,
            text(
                "在内置预览中重新加载页面：",
                "Reload page in built-in preview:",
            ),
            67.,
        ),
    ];
    let mut keys = RawKeySet::new(PREFIX);
    for (surface, _, _) in surfaces {
        keys = keys.choice(
            surface.field(),
            SettingScope::Application,
            ReloadMode::DEFAULT_ID,
            ReloadMode::IDS,
        );
    }
    let mut spec = FormPageSpec::new(PAGE, PREFIX, 596., 206.)
        .with_keys(keys)
        .row(FormRow::group_title(
            "reload-behavior",
            text("重新加载行为", "Reload Behavior"),
            0.,
            0.,
        ))
        .row(FormRow::separator(
            "reload-divider",
            if chinese { 83. } else { 106. },
            10.,
            if chinese { 513. } else { 490. },
        ))
        .row(FormRow::comment(
            "provider-note",
            text(
                "重新加载由预览提供者执行；KeyIDE 当前不包含内置 Web 服务器。",
                "Preview providers handle reloads. KeyIDE does not ship a built-in web server.",
            ),
            24.,
            111.,
            548.,
            18.,
        ));
    for (surface, label, y) in surfaces {
        let options = ReloadMode::IDS
            .iter()
            .zip([
                text("已禁用", "Disabled"),
                text("保存时", "On Save"),
                text("更改时", "On Change"),
            ])
            .map(|(id, label)| ChoiceOption::string(id, label, id))
            .collect();
        spec = spec.row(FormRow::labeled_control(
            label,
            24.,
            y + 4.,
            ControlSpec::combo(
                surface.field(),
                options,
                if chinese { 213. } else { 243. },
                y,
                110.,
            ),
        ));
    }
    FormPageModule::new(window, cx, init.clone(), spec)
}
