use gpui_kit::component::TitleBar;
use gpui_kit::component::dock::{ClosePanel, ToggleZoom};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, KeyBinding, Size, WindowOptions, px};

use crate::dock::{self, panels};

const MIN_WIDTH: f32 = 900.;
const MIN_HEIGHT: f32 = 560.;

/// 应用级装配：组件库初始化、面板注册、快捷键绑定。
///
/// 窗口内容属于 `Workspace`，这里只管"打开窗口之前必须先存在的东西"。
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    // 参照对象用的是深色主题（ManyIslandsDark），而 `gpui_kit::init` 固定落在 Light。
    // 不翻这一层，整窗是白底，`theme::rail` 的深色令牌就成了画面里唯一的深色块。
    // 这里只钉明暗；逐色对齐属于 M4 的令牌整表落地。
    Theme::change(ThemeMode::Dark, None, cx);
    panels::register(cx);

    cx.bind_keys(vec![
        KeyBinding::new("ctrl-w", ClosePanel, None),
        KeyBinding::new("shift-escape", ToggleZoom, None),
        // 出处：`platform/platform-resources/src/keymaps/$default.xml` 的
        // `ActivateProjectToolWindow` = alt 1、`ActivateStructureToolWindow` = alt 7、
        // `ActivateTerminalToolWindow` = alt F12。快捷键与竖条按钮发同一个动作（CONVENTIONS §2）。
        // 右栏与构建面板的键位对应关系还没钉死，先不绑，见 PLAN §2.5 的缺口登记。
        KeyBinding::new(
            "alt-1",
            dock::FocusToolWindow(panels::PanelKind::Project),
            None,
        ),
        KeyBinding::new(
            "alt-7",
            dock::FocusToolWindow(panels::PanelKind::Structure),
            None,
        ),
        KeyBinding::new(
            "alt-f12",
            dock::FocusToolWindow(panels::PanelKind::Terminal),
            None,
        ),
    ]);
    cx.activate(true);
}

pub fn window_options() -> WindowOptions {
    let mut options = TitleBar::window_options();
    options.window_min_size = Some(Size {
        width: px(MIN_WIDTH),
        height: px(MIN_HEIGHT),
    });
    options
}
