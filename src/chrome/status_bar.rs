//! 状态栏：槽位按 CLion 摆，内容等有真数据再填。
//!
//! CLion 状态栏左侧是导航路径，右侧是 `Cargo Check`、行:列、`LF`、`UTF-8`、缩进、目标三元组、
//! 状态点（PLAN §2.1）——每一项都要有工程或编辑器才有值，所以这里先只把高度拿到令牌里。
//! 上一版这块放的是三个侧栏开关按钮，CLion 没有这个东西，开关已经归竖条。

use gpui_kit::App;
use gpui_kit::IntoElement;
use gpui_kit::Styled as _;
use gpui_kit::component::status_bar::StatusBar;

use crate::theme;

pub fn status_bar(window_active: bool, cx: &App) -> impl IntoElement {
    // `StatusBar` 没有固定高度，全靠 item 的 `py_1` 撑，空栏会塌成 8 像素；它同样在
    // `render` 末尾调 `refine_style`，所以这个 `.h()` 说多少就是多少。
    StatusBar::new().h(theme::chrome(cx, window_active).status_bar_height)
}
