//! Build, Execution, Deployment > Debugger (XDebugger general settings).

use crate::api::kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::design::Settings;
use crate::runtime::debug::preferences::{self, BreakpointRemoval, DebuggerPreferences};
use keyide_platform::Application;
use keyide_platform::serde_json::{Value, to_value};
use keyide_platform::settings::SettingScope;

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, widgets};

const WIDTH: f32 = 596.;
type Checkbox = (
    &'static str,
    &'static str,
    f32,
    f32,
    bool,
    fn(&mut DebuggerPreferences) -> &mut bool,
);

struct BuildDebuggerPage {
    application: Option<Application>,
    saved: DebuggerPreferences,
    draft: DebuggerPreferences,
}

fn load(application: Option<&Application>) -> DebuggerPreferences {
    application.map_or_else(DebuggerPreferences::default, |application| {
        preferences::load(application.settings_service())
    })
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    let application = init.application.clone();
    if let Some(application) = &application
        && let Err(error) = preferences::register(application.settings_service())
    {
        crate::host::log_warn(cx, format!("无法注册调试器设置：{error}"));
    }
    let saved = load(application.as_ref());
    OwnedPage::new(cx, |_| BuildDebuggerPage {
        application,
        saved,
        draft: saved,
    })
}

impl OwnedPageState for BuildDebuggerPage {
    const PAGE_ID: &'static str = "build.debugger";
    const KEY_PREFIX: &'static str = preferences::KEY;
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
            preferences::KEY.to_owned(),
            SettingScope::Application,
            to_value(self.draft).expect("serializable debugger preferences"),
        )]
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved = self.draft;
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = load(self.application.as_ref());
        self.draft = self.saved;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let chinese = self
            .application
            .as_ref()
            .is_none_or(|application| application.i18n().locale().starts_with("zh"));
        let text = |en, zh| if chinese { zh } else { en };
        let mut page = div()
            .id("settings-build-debugger-page")
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(252.));
        let checkboxes: [Checkbox; 6] = [
            (
                "show-on-breakpoint",
                text("Show debug window on breakpoint", "在断点处显示调试窗口"),
                4.,
                4.,
                true,
                |draft| &mut draft.show_on_breakpoint,
            ),
            (
                "focus-on-breakpoint",
                text("Focus application on breakpoint", "在断点处聚焦应用程序"),
                28.,
                32.,
                self.draft.show_on_breakpoint,
                |draft| &mut draft.focus_on_breakpoint,
            ),
            (
                "hide-on-termination",
                text(
                    "Hide debug window on process termination",
                    "进程终止时隐藏调试窗口",
                ),
                4.,
                60.,
                true,
                |draft| &mut draft.hide_on_termination,
            ),
            (
                "center-execution-point",
                text("Scroll execution point to center", "将执行点滚动到中心"),
                4.,
                88.,
                true,
                |draft| &mut draft.center_execution_point,
            ),
            (
                "run-to-cursor-gesture",
                text(
                    "Click line number to perform run to cursor",
                    "点击行号以运行到光标处",
                ),
                4.,
                116.,
                true,
                |draft| &mut draft.run_to_cursor_gesture,
            ),
            (
                "confirm-breakpoint-removal",
                text(
                    "Confirm removal of conditional or logging breakpoints",
                    "移除条件断点或日志断点前确认",
                ),
                28.,
                224.,
                true,
                |draft| &mut draft.confirm_breakpoint_removal,
            ),
        ];
        let mut draft = self.draft;
        for (id, label, x, y, enabled, field) in checkboxes {
            page = page.child(widgets::checkbox_row(
                format!("settings-build-debugger-{id}"),
                label,
                x,
                y,
                *field(&mut draft),
                enabled,
                s,
                cx.listener(move |page, _, _, cx| {
                    let value = field(&mut page.draft);
                    *value = !*value;
                    cx.notify();
                }),
            ));
        }
        page = page.child(widgets::label_box(
            "settings-build-debugger-remove-label",
            text("Remove breakpoint:", "移除断点："),
            4.,
            144.,
            WIDTH,
            20.,
            s,
            s.text,
            widgets::TEXT_SIZE,
        ));
        for (mode, id, label, y) in [
            (
                BreakpointRemoval::LeftClick,
                "remove-left-click",
                text("Click with left mouse button", "单击鼠标左键"),
                168.,
            ),
            (
                BreakpointRemoval::DragOrMiddleClick,
                "remove-drag-or-middle-click",
                text(
                    "Drag to the editor or click with middle mouse button",
                    "拖到编辑器或单击鼠标中键",
                ),
                196.,
            ),
        ] {
            page = page.child(widgets::radio_row(
                format!("settings-build-debugger-{id}"),
                label,
                28.,
                y,
                self.draft.breakpoint_removal == mode,
                true,
                s,
                cx.listener(move |page, _, _, cx| {
                    page.draft.breakpoint_removal = mode;
                    cx.notify();
                }),
            ));
        }
        page.into_any_element()
    }
}
