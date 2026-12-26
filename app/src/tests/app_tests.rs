//! 应用装配测试：默认窗口尺寸、启动候选目录顺序。

use super::*;
use gpui_kit::TestAppContext;

#[test]
fn the_default_window_size_is_the_measured_idea_client_area() {
    // 出处：2026-12-14 用只读枚举量到的、用户当下开着的 IDEA 窗口（hwnd 1114236，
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

#[gpui_kit::test]
fn startup_window_options_center_and_maximize_on_the_primary_display(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let options = window_options(cx);
        let Some(gpui_kit::WindowBounds::Maximized(restore)) = options.window_bounds else {
            panic!("启动窗口应以最大化状态打开");
        };
        let display = cx.primary_display().expect("测试显示器");
        let visible = display.visible_bounds();
        let expected_size = default_size();
        let expected_origin = gpui_kit::point(
            px(f32::from(visible.center().x) - f32::from(expected_size.width) / 2.),
            px(f32::from(visible.center().y) - f32::from(expected_size.height) / 2.),
        );
        assert_eq!(restore.size, expected_size, "还原尺寸取默认客户区");
        assert_eq!(restore.origin, expected_origin, "还原位置居中");
        assert_eq!(
            options.window_min_size,
            Some(Size {
                width: px(MIN_WIDTH),
                height: px(MIN_HEIGHT),
            })
        );
        let titlebar = options.titlebar.expect("标题栏选项");
        assert!(titlebar.appears_transparent, "保留自绘标题栏");
    });
}

#[test]
fn startup_candidates_prefer_cli_then_env_then_session_then_last_folder() {
    let candidates = startup_candidates(
        Some(PathBuf::from(r"D:\cli")),
        Some(PathBuf::from(r"D:\env")),
        Some(PathBuf::from(r"D:\session")),
        Some(PathBuf::from(r"D:\last")),
    );
    assert_eq!(
        candidates,
        vec![
            PathBuf::from(r"D:\cli"),
            PathBuf::from(r"D:\env"),
            PathBuf::from(r"D:\session"),
            PathBuf::from(r"D:\last"),
        ]
    );
    // 缺失或空字符串的候选被跳过，回退链不断。
    let candidates = startup_candidates(
        None,
        Some(PathBuf::new()),
        None,
        Some(PathBuf::from(r"D:\last")),
    );
    assert_eq!(candidates, vec![PathBuf::from(r"D:\last")]);
}
