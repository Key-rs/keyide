use gpui_kit::component::TitleBar;
use gpui_kit::component::dock::{ClosePanel, ToggleZoom};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, KeyBinding, Size, WindowOptions, px};

use crate::dock::{self, panels};
use std::path::PathBuf;

const MIN_WIDTH: f32 = 900.;
const MIN_HEIGHT: f32 = 560.;

/// 主题目录：环境变量优先，没给就沿用 gpui-kit 自己的默认相对路径。
/// 不硬编码安装位置，这样开发态和打包态都能各自指一份（CONVENTIONS §1）。
fn themes_dir() -> PathBuf {
    std::env::var_os("KEYIDE_THEMES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("themes"))
}

/// 把库内浮层的顶部落点补到实测的标题栏高度。
///
/// gpui-kit 在四处按自己的 `TITLE_BAR_HEIGHT = 34` 算落点：通知气泡的顶部边距
/// （`notification.rs`）、抽屉的顶部留白（`sheet.rs`）、模态框点击关闭的 y 阈值
/// （`dialog.rs`）、inspector 的条高。前两个是 `Theme` 上的公开字段，补**差值**就能对齐——
/// 写死数值等于把库内部的 34 与 16 抄进本项目，换主题动高度时就得再来改一次。
/// 后两个在库内部，动不了；差 9 像素的实际影响是"点标题栏下沿会不会关掉模态框"，
/// 记进 PLAN §4，等真做模态框时再定。
fn sync_overlay_offsets(cx: &mut App) {
    // 只在启动期取常态那份：浮层落点跟着窗口激活态跳会很难看。
    let delta = f32::from(crate::theme::chrome(cx, true).title_bar_height)
        - f32::from(gpui_kit::component::TITLE_BAR_HEIGHT);
    let theme = Theme::global_mut(cx);
    theme.notification.margins.top = px(f32::from(theme.notification.margins.top) + delta);
    theme.sheet.margin_top = px(f32::from(theme.sheet.margin_top) + delta);
}

/// 应用级装配：组件库初始化、面板注册、快捷键绑定。
///
/// 窗口内容属于 `Workspace`，这里只管"打开窗口之前必须先存在的东西"。
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    // 参照对象用的是深色主题（ManyIslandsDark），而 `gpui_kit::init` 固定落在 Light。
    // 不翻这一层，整窗是白底，`theme::stripe` 的深色令牌就成了画面里唯一的深色块。
    Theme::change(ThemeMode::Dark, None, cx);
    // 必须在上面那句之后：挑哪份主题要看 gpui-kit 当前的明暗态。
    // 装载失败只记账并退回内置主题，不打断启动——但必须出声，不许静默吞掉（§4）。
    for failure in crate::theme::install(&themes_dir(), cx) {
        eprintln!("keyide: 主题装载失败，该项已退回内置主题: {failure}");
    }
    // 也要在 `Theme::change` 之后：那次切换会把浮层边距还原成库默认值。
    sync_overlay_offsets(cx);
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
