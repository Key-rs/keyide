//! R3-05 BHV 复验 + R3-02 范围图标/关键词/选项模型消费者测试。

use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, Window};
use keyide_ui::api::settings::ui::SettingsView;
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("keyide-settings-r305-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn set_input(window: &mut Window, cx: &mut gpui_kit::App, input: &Entity<InputState>, text: &str) {
    input.update(cx, |input, cx| input.set_value(text, window, cx));
}

#[gpui_kit::test]
fn r3_05_scope_icons_keywords_dirty_markers_option_model_and_leave_confirm(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("bhv");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    let tree = view.read_with(cx, |view, _| view.tree().to_vec());
    // 目录已补齐：新 Community 页面可检索且带关键词
    let hits = keyide_ui::api::settings::ui::search_tree(&tree, "嵌入提示", 16);
    assert!(hits.iter().any(|hit| hit.page_id == "editor.inlay-hints"));
    let hits = keyide_ui::api::settings::ui::search_tree(&tree, "MCP 服务器", 16);
    assert!(hits.iter().any(|hit| hit.page_id == "ai.mcp-server"));
    let hits = keyide_ui::api::settings::ui::search_tree(&tree, "后缀补全", 16);
    assert!(hits.iter().any(|hit| hit.page_id == "editor.code.postfix"));
    let hits = keyide_ui::api::settings::ui::search_tree(&tree, "智能键", 16);
    assert!(
        hits.iter()
            .any(|hit| hit.page_id == "editor.code.smart-keys")
    );
    let hits = keyide_ui::api::settings::ui::search_tree(&tree, "XML 目录", 16);
    assert!(hits.iter().any(|hit| hit.page_id == "language.xml.catalog"));

    // 选项模型真实消费者：注册 schema、可查询、可搜索
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages_entity = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<keyide_ui::api::settings::pages::SettingsPagesHostController>()
            .expect("IDEA 设置页控制器");
        idea.pages_entity()
    };
    pages_entity.read_with(cx, |pages, _| {
        let generic = pages.generic_pages();
        let model = generic
            .option_model("language.mermaid")
            .expect("Mermaid 页选项模型");
        assert!(model.options().len() >= 3);
        assert!(model.storage_key("max_width").is_some());
        let hits = generic.option_search("最大宽度");
        assert!(hits.iter().any(|hit| hit.page_id == "language.mermaid"));
    });

    // BHV-05/08：导航到项目级页面显示行右范围图标，应用级页面不显示
    view.update(cx, |view, cx| view.select_page("file-colors", true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        let marker = window
            .try_find("settings-scope-file-colors")
            .expect("文件颜色为工程级页面应显示范围图标");
        // IDEA `expui/general/projectConfigurable_dark.svg` 实拍 9×8 像素（9×9 盒）。
        assert_eq!(f32::from(marker.bounds().size.width), 9.0);
        assert_eq!(f32::from(marker.bounds().size.height), 9.0);
    });
    view.update(cx, |view, cx| view.select_page("look-feel", true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-scope-look-feel").is_none());
    });
    view.update(cx, |view, cx| view.select_page("notifications", true, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-scope-notifications").is_none());
    });

    // BHV-02：搜索新关键词并定位到页面、清搜索恢复
    let search = view.read_with(cx, |view, _| view.search_input());
    cx.update(|window, cx| set_input(window, cx, &search, "XML 目录"));
    view.update(cx, |view, cx| view.sync_selection_to_search(cx));
    assert_eq!(
        view.read_with(cx, |view, _| view.selected_page().to_string()),
        "language.xml.catalog"
    );
    cx.update(|window, cx| set_input(window, cx, &search, ""));
    view.update(cx, |view, cx| view.sync_selection_to_search(cx));

    // BHV-03/07：脏标记与重置恢复
    view.update(cx, |view, cx| {
        view.select_page("language.mermaid", false, cx)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-generic-language.mermaid-bool-enabled", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-modified-language.mermaid")
                .is_some()
        );
        window.click("settings-generic-reset-language.mermaid", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-modified-language.mermaid")
                .is_none()
        );
    });
    assert!(!view.read_with(cx, |view, cx| view.is_dirty(cx)));

    // BHV-06：未保存修改离开页面需确认，取消留在当前页
    cx.update(|window, cx| {
        window.click("settings-generic-language.mermaid-bool-enabled", cx);
        window.render_frame(cx);
    });
    view.update(cx, |view, cx| view.select_page("notifications", false, cx));
    assert_eq!(
        view.read_with(cx, |view, _| view.selected_page().to_string()),
        "language.mermaid"
    );
    assert_eq!(
        view.read_with(cx, |view, _| view
            .pending_switch_target()
            .map(str::to_string)),
        Some("notifications".to_string())
    );
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.resolve_pending_switch(false, window, cx);
        });
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.selected_page().to_string()),
        "language.mermaid"
    );
    assert_eq!(
        view.read_with(cx, |view, _| view
            .pending_switch_target()
            .map(str::to_string)),
        None
    );
    // 取消后再次尝试离开并选择放弃草稿
    view.update(cx, |view, cx| view.select_page("notifications", false, cx));
    assert_eq!(
        view.read_with(cx, |view, _| view
            .pending_switch_target()
            .map(str::to_string)),
        Some("notifications".to_string())
    );
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.resolve_pending_switch(true, window, cx);
        });
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.selected_page().to_string()),
        "notifications"
    );
    assert!(!view.read_with(cx, |view, cx| view.is_dirty(cx)));

    // 清除临时目录
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
