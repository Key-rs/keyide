//! Build, Execution, Deployment > Build Tools (ExternalSystemGroupConfigurable).

use crate::api::kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::design::Settings;
use crate::settings::schema::{
    BUILD_SCRIPT_SYNC_KEY, BuildScriptSync, BuildScriptSyncMode, load_build_script_sync,
};
use keyide_platform::Project;
use keyide_platform::external_system;
use keyide_platform::serde_json::{Value, to_value};
use keyide_platform::settings::SettingScope;

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, widgets};

const PAGE: &str = "build.tools";
const WIDTH: f32 = 596.;

struct BuildToolsPage {
    project: Option<Project>,
    linked: bool,
    saved: BuildScriptSync,
    draft: BuildScriptSync,
}

fn has_sync_provider(project: &Project) -> bool {
    project
        .root()
        .and_then(|root| external_system::detect(project.application(), root))
        .is_some_and(|system| system.build_script_filter().is_some())
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    let project = init.project.clone();
    let linked = project.as_ref().is_some_and(has_sync_provider);
    let saved = project
        .as_ref()
        .map(load_build_script_sync)
        .unwrap_or_default();
    OwnedPage::new(cx, |_| BuildToolsPage {
        project,
        linked,
        saved,
        draft: saved,
    })
}

impl OwnedPageState for BuildToolsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = keyide_platform::product_settings_key_prefix!("build.tools");
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn is_dirty(&self, _: &App) -> bool {
        self.draft != self.saved
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        if self.draft == self.saved {
            return Vec::new();
        }
        vec![(
            BUILD_SCRIPT_SYNC_KEY.to_owned(),
            SettingScope::Project,
            to_value(self.draft).expect("serializable build script sync preferences"),
        )]
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved = self.draft;
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.linked = self.project.as_ref().is_some_and(has_sync_provider);
        self.saved = self
            .project
            .as_ref()
            .map(load_build_script_sync)
            .unwrap_or_default();
        self.draft = self.saved;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let chinese = self
            .project
            .as_ref()
            .is_none_or(|project| project.application().i18n().locale().starts_with("zh"));
        let text = |en, zh| if chinese { zh } else { en };
        let mut page = div()
            .id("settings-build-tools-page")
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(112.));
        if !self.linked {
            return page
                .child(widgets::comment_block(
                    "settings-build-tools-unlinked",
                    text(
                        "Sync settings appear here when the project has a linked build tool.",
                        "项目关联构建工具后，此处将显示同步设置。",
                    ),
                    0.,
                    0.,
                    WIDTH,
                    30.,
                    s,
                ))
                .into_any_element();
        }
        page = page.child(widgets::checkbox_row(
            "settings-build-tools-auto-reload",
            text(
                "Sync project after changes in the build scripts:",
                "构建脚本更改后同步项目:",
            ),
            4.,
            4.,
            self.draft.enabled,
            true,
            s,
            cx.listener(|page, _, _, cx| {
                page.draft.enabled = !page.draft.enabled;
                cx.notify();
            }),
        ));
        for (mode, suffix, label, y) in [
            (
                BuildScriptSyncMode::All,
                "all",
                text("Any changes", "任何更改"),
                32.,
            ),
            (
                BuildScriptSyncMode::Selective,
                "selective",
                text("External changes", "外部更改"),
                60.,
            ),
        ] {
            page = page.child(widgets::radio_row(
                format!("settings-build-tools-{suffix}"),
                label,
                28.,
                y,
                self.draft.mode == mode,
                self.draft.enabled,
                s,
                cx.listener(move |page, _, _, cx| {
                    page.draft.mode = mode;
                    cx.notify();
                }),
            ));
        }
        page.child(
            div()
                .absolute()
                .left(px(52.))
                .top(px(81.))
                .text_size(px(widgets::SMALL_TEXT_SIZE))
                .line_height(px(widgets::SMALL_LINE_HEIGHT))
                .text_color(if self.draft.enabled {
                    s.text_secondary
                } else {
                    s.text_disabled
                })
                .child(text(
                    "Changes outside the IDE or from version control.",
                    "IDE 以外或来自版本控制的更改。",
                )),
        )
        .into_any_element()
    }
}
