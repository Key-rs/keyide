use gpui_kit::component::TitleBar;
use gpui_kit::component::dock::{ClosePanel, ToggleZoom};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, KeyBinding, Pixels, Size, WindowOptions, px};

use crate::action;
use crate::dock::{self, panels};
use crate::plugin::{self, PanelName};
use crate::plugins;
use std::path::PathBuf;

/// 窗口最小尺寸。CLion 这边**没有可抄的常量**：整层 `openapi/wm` 里找不到任何
/// `setMinimumSize`/`MINIMUM_*`，IDE 窗口的下限是各组件最小尺寸算出来的自然结果，不是声明值。
/// 所以取宿主框架自家同类窗口的数——Zed 的主项目窗口（同样是自绘标题栏的 gpui 窗口）
/// 用的就是 360×240（`Zed/crates/zed/src/zed.rs:412-415`），比"看着差不多"的 900×560 有出处。
const MIN_WIDTH: f32 = 360.;
const MIN_HEIGHT: f32 = 240.;

/// 默认窗口尺寸，取用户当下那个 CLion 窗口的**客户区**实测值。
///
/// 为什么不是 `WindowOptions` 里的字段：Windows 侧建窗走的是
/// `CreateWindowExW(..., CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, ...)`
/// （`gpui_platform_windows-0.3.0/src/window.rs:558-566`），`window_bounds` 只在往外**报**尺寸时被读，
/// 传进去不影响初值；给了也是死配置。所以这个尺寸只能在窗口建好之后用 `Window::resize` 落，
/// 调用点在 `Workspace::new`。
const DEFAULT_WIDTH: f32 = 1384.;
const DEFAULT_HEIGHT: f32 = 992.;

/// 首帧该把窗口设成多大，同时是停靠区算尺寸时用的那份内容尺寸。
pub fn default_size() -> Size<Pixels> {
    Size {
        width: px(DEFAULT_WIDTH),
        height: px(DEFAULT_HEIGHT),
    }
}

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
    let delta = f32::from(crate::theme::chrome(cx).title_bar_height)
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
    // 编辑区实测色注入高亮主题：同样要在 Theme::change 之后（切片 8c）。
    crate::theme::apply_editor_surface(cx);
    // 插件先装、核心贡献后写：注册表必须在 `panels::register` 之前成形。
    // 失败只记账并出声，不打断启动——但不许静默吞掉（CONVENTIONS §4）。
    for failure in plugin::install(plugins::BUILTIN_PLUGINS, cx) {
        eprintln!("keyide: 插件注册失败，该面板未加入: {failure}");
    }
    if let Some(failure) = plugin::contribute(panels::editor_contribution(), cx) {
        eprintln!("keyide: 核心面板注册失败: {failure}");
    }
    panels::register(cx);

    // 动作表在注册表成形之后灌：窗口组那格的成员从切片 11·4 起由面板注册表现算（spec §5.1）。
    // 这一片只建表、还没有载体读它——`present()` 的读点在 11·5，故表错了只出声、不改画面。
    action::install(cx);

    cx.bind_keys(vec![
        KeyBinding::new("ctrl-w", ClosePanel, None),
        KeyBinding::new("shift-escape", ToggleZoom, None),
        // 出处：`platform/platform-resources/src/keymaps/$default.xml` 的
        // `ActivateProjectToolWindow` = alt 1、`ActivateStructureToolWindow` = alt 7、
        // `ActivateTerminalToolWindow` = alt F12。快捷键与竖条按钮发同一个动作（CONVENTIONS §2）。
        // 右栏与构建面板的键位对应关系还没钉死，先不绑，见 PLAN §2.5 的缺口登记。
        KeyBinding::new("alt-1", dock::FocusToolWindow(PanelName("project")), None),
        KeyBinding::new("alt-7", dock::FocusToolWindow(PanelName("structure")), None),
        KeyBinding::new(
            "alt-f12",
            dock::FocusToolWindow(PanelName("terminal")),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_window_size_is_the_measured_clion_client_area() {
        // 出处：2026-12-14 用只读枚举量到的、用户当下开着的 CLion 窗口（hwnd 1114236，
        // 标题 `keyide – main.rs`）：外框 1400×1000，**客户区 1384×992**，`GetDpiForWindow` = 96
        // 即 scale 1.0，`IsZoomed` 为假（不是最大化态，量到的就是用户说的那个尺寸）。
        // 取客户区而不是外框：gpui 的 `Window::resize` 设的是内容尺寸，Windows 侧
        // `logical_size` 来自 `WM_SIZE` 的客户区宽高，两边同口径；外框含各家自绘边框，不可比。
        let size = default_size();
        assert_eq!(f32::from(size.width), 1384.);
        assert_eq!(f32::from(size.height), 992.);
    }

    #[test]
    fn the_default_window_size_clears_the_minimum() {
        // 默认尺寸落在最小值之内，等于给窗口设了个"打开就违规"的初值。
        let size = default_size();
        assert!(f32::from(size.width) > MIN_WIDTH);
        assert!(f32::from(size.height) > MIN_HEIGHT);
    }
}
