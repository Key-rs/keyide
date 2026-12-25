use crate::api::kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::design::Settings;
use crate::runtime::run::widget::{RunWidgetOption, RunWidgetPreferences};
use keyide_platform::Project;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, widgets};

const WIDTH: f32 = 596.;

struct RunWidgetPage {
    project: Option<Project>,
    saved: RunWidgetPreferences,
    draft: RunWidgetPreferences,
}

fn load(project: Option<&Project>) -> RunWidgetPreferences {
    project
        .map(|project| RunWidgetPreferences::load(project.settings_service()))
        .unwrap_or_default()
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    let project = init.project.clone();
    let saved = load(project.as_ref());
    OwnedPage::new(cx, |_| RunWidgetPage {
        project,
        saved,
        draft: saved,
    })
}

impl OwnedPageState for RunWidgetPage {
    const PAGE_ID: &'static str = "build.run-widget";
    const KEY_PREFIX: &'static str =
        keyide_platform::product_settings_key_prefix!("build.run-widget");
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn is_dirty(&self, _: &App) -> bool {
        self.saved != self.draft
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        RunWidgetOption::ALL
            .into_iter()
            .filter(|&option| self.saved.get(option) != self.draft.get(option))
            .map(|option| {
                (
                    option.key().into(),
                    SettingScope::Project,
                    Value::Bool(self.draft.get(option)),
                )
            })
            .collect()
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved = self.draft;
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = load(self.project.as_ref());
        self.draft = self.saved;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut page = div()
            .id("settings-build-run-widget-page")
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(58.));
        let Some(project) = self.project.as_ref() else {
            return page.into_any_element();
        };
        let i18n = project.application().i18n();
        let locale = i18n.locale();
        for (option, id, y, key, en, zh, ja, ko) in [
            (
                RunWidgetOption::MoveNewOnTop,
                "settings-build-run-widget-move-new-on-top",
                4.,
                "run.toolbar.move.new.on.top",
                "Add new process to top",
                "将新进程添加到顶部",
                "一番上に新しいプロセスを追加",
                "새 프로세스를 맨 위에 추가",
            ),
            (
                RunWidgetOption::UpdateMainBySelected,
                "settings-build-run-widget-update-main-by-selected",
                30.,
                "run.toolbar.update.main.by.selected",
                "Update main by selected configuration",
                "通过所选配置更新 main",
                "選択した構成でメインを更新",
                "선택한 구성으로 메인 업데이트",
            ),
        ] {
            let label = i18n
                .text_in_bundle(Some("messages.LangBundle"), key)
                .unwrap_or_else(|| {
                    if locale.starts_with("zh") {
                        zh
                    } else if locale.starts_with("ja") {
                        ja
                    } else if locale.starts_with("ko") {
                        ko
                    } else {
                        en
                    }
                    .to_string()
                });
            page = page.child(widgets::checkbox_row(
                id,
                label,
                4.,
                y,
                self.draft.get(option),
                true,
                s,
                cx.listener(move |page, _, _, cx| {
                    page.draft.toggle(option);
                    cx.notify();
                }),
            ));
        }
        page.into_any_element()
    }
}
