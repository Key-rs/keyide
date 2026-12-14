mod app;
mod assets;
mod chrome;
mod dock;
mod theme;
mod workspace;

use gpui_kit::{AppContext as _, TaskExt as _, application, open_window};

fn main() {
    application().with_assets(assets::AppAssets).run(|cx| {
        app::init(cx);
        open_window(app::window_options(), cx, |window, cx| {
            cx.new(|cx| workspace::Workspace::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
