use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_file_colors_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.select_page("file-colors", true, cx));
        window.render_frame(cx);
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages_entity = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<IdeaSettingsPagesController>()
            .expect("IDEA 设置页控制器");
        idea.pages_entity()
    };
    (handle, view, pages_entity)
}

fn open_file_colors_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    std::path::PathBuf,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-file-colors-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
    });
    cx.run_until_parked();
    let (handle, view, pages) = add_file_colors_window(cx, width, height);
    (handle, view, pages, base)
}

fn set_custom_input(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    text: &str,
) {
    let input = pages_entity.read_with(cx, |pages, cx| pages.file_colors_custom_input(cx));
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn file_colors_page_controls_colors_order_vcs_custom_apply_persist_and_reset(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity, base) = open_file_colors_window(cx, 1040., 800., "behavior");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-file-colors-page").is_some());
        for id in [
            "settings-file-colors-enabled",
            "settings-file-colors-use-tabs",
            "settings-file-colors-use-project-view",
            "settings-file-colors-table",
            "settings-file-colors-add",
            "settings-file-colors-remove",
            "settings-file-colors-up",
            "settings-file-colors-down",
            "settings-file-colors-scope-0",
            "settings-file-colors-color-0",
            "settings-file-colors-vcs-0",
            "settings-file-colors-scope-1",
            "settings-file-colors-color-1",
            "settings-file-colors-vcs-1",
            "settings-file-colors-description",
            "settings-file-colors-manage-scopes",
            "settings-file-colors-vcs-help",
        ] {
            assert!(window.try_find(id).is_some(), "缺少文件颜色页控件 {id}");
        }
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.file_colors_value("enabled", cx).as_deref() == Some("false")
                && pages.file_colors_value("use_in_editor_tabs", cx).as_deref() == Some("true")
                && pages
                    .file_colors_value("use_in_project_view", cx)
                    .as_deref()
                    == Some("true")
                && pages.file_colors_value("local", cx).as_deref()
                    == Some("Non-Project Files=Yellow;Tests=Green")
                && pages.file_colors_value("shared", cx).as_deref() == Some("")
                && !pages.file_colors_is_dirty(cx)
        }));
        assert_eq!(pages_entity.read(cx).file_colors_selected(cx), None);

        // 启用文件颜色未勾选时，后两项禁用：点击不改变值。
        window.click("settings-file-colors-use-tabs", cx);
        window.click("settings-file-colors-use-project-view", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("use_in_editor_tabs", cx)),
            Some("true".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("use_in_project_view", cx)),
            Some("true".to_string())
        );
        // 勾选启用后两项可切换。
        window.click("settings-file-colors-enabled", cx);
        window.render_frame(cx);
        window.click("settings-file-colors-use-tabs", cx);
        window.click("settings-file-colors-use-project-view", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("use_in_editor_tabs", cx)),
            Some("false".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("use_in_project_view", cx)),
            Some("false".to_string())
        );

        // 选中行后移除，再通过「+ → 作用域 → 颜色」加回。
        window.click("settings-file-colors-scope-0", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_selected(cx), Some(0));
        window.click("settings-file-colors-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Tests=Green".to_string())
        );
        window.click("settings-file-colors-add", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "add_scope");
        assert!(window.try_find("settings-file-colors-scope-menu").is_some());
        window.click("settings-file-colors-scope-option-Non-Project Files", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "add_color");
        assert!(window.try_find("settings-file-colors-color-menu").is_some());
        window.click("settings-file-colors-color-option-Yellow", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "none");
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=Yellow;Tests=Green".to_string())
        );
        assert_eq!(pages_entity.read(cx).file_colors_selected(cx), Some(0));

        // 上移/下移同组行。
        window.click("settings-file-colors-scope-1", cx);
        window.render_frame(cx);
        window.click("settings-file-colors-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Tests=Green;Non-Project Files=Yellow".to_string())
        );
        assert_eq!(pages_entity.read(cx).file_colors_selected(cx), Some(0));
        window.click("settings-file-colors-down", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=Yellow;Tests=Green".to_string())
        );

        // 行颜色下拉更换为内置颜色；再选自定义并校验十六进制。
        window.click("settings-file-colors-color-0", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "row_color");
        window.click("settings-file-colors-color-option-Rose", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=Rose;Tests=Green".to_string())
        );
        window.click("settings-file-colors-color-0", cx);
        window.render_frame(cx);
        window.click("settings-file-colors-color-option-custom", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "custom_color");
    })
    .unwrap();
    set_custom_input(cx, handle, &pages_entity, "zzz");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-file-colors-custom-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-file-colors-custom-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("十六进制颜色"), "自定义颜色校验：{error}");
        assert_eq!(pages_entity.read(cx).file_colors_popup(cx), "custom_color");
    })
    .unwrap();
    set_custom_input(cx, handle, &pages_entity, "#112233");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-file-colors-custom-confirm", cx);
        window.render_frame(cx);
        // VCS 勾选把本地行移到共享组；取消勾选移回本地末尾。
        window.click("settings-file-colors-vcs-1", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=#112233".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("shared", cx)),
            Some("Tests=Green".to_string())
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-file-colors-vcs-1", cx);
        window.render_frame(cx);
        window.click("settings-file-colors-vcs-help", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains(".idea"));
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).file_colors_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=#112233;Tests=Green".to_string())
        );
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.file-colors.enabled")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.file-colors.use_in_editor_tabs")
            .unwrap(),
        keyide_platform::serde_json::json!(false)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.file-colors.local_scopes")
            .unwrap(),
        keyide_platform::serde_json::json!(["Non-Project Files", "Tests"])
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.file-colors.local_colors")
            .unwrap(),
        keyide_platform::serde_json::json!(["#112233", "Green"])
    );

    // 放弃草稿恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-file-colors-enabled", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).file_colors_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("file-colors", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).file_colors_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("enabled", cx)),
            Some("true".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=#112233;Tests=Green".to_string())
        );
    });

    // 重开窗口读回持久化值；「管理作用域」跳转到作用域设置页。
    let (handle2, view2, pages2) = add_file_colors_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            pages2.read_with(cx, |p, cx| p.file_colors_value("local", cx)),
            Some("Non-Project Files=#112233;Tests=Green".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |p, cx| p.file_colors_value("enabled", cx)),
            Some("true".to_string())
        );
        window.click("settings-file-colors-manage-scopes", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view2.read(cx).selected_page(), "scopes");
    })
    .unwrap();

    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn file_colors_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/file-colors.png`（客户区 884×692）。
    let (handle, _view, _pages, base) = open_file_colors_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-file-colors-page")
            .expect("文件颜色页")
            .bounds();
        let rel = |id: &'static str| {
            let b = window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds();
            (
                f32::from(b.origin.x - page.origin.x),
                f32::from(b.origin.y - page.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        assert_eq!(f32::from(page.size.width), 596.0);
        assert_eq!(rel("settings-file-colors-enabled"), (0., 0., 16., 16.));
        assert_eq!(rel("settings-file-colors-table"), (0., 29., 596., 444.));
        assert_eq!(rel("settings-file-colors-scope-0"), (1., 80., 198., 28.));
        assert_eq!(rel("settings-file-colors-color-0"), (199., 80., 198., 28.));
        assert_eq!(rel("settings-file-colors-vcs-0"), (402., 86., 16., 16.));
        assert_eq!(rel("settings-file-colors-scope-1"), (1., 108., 198., 28.));
        assert_eq!(rel("settings-file-colors-color-1"), (199., 108., 198., 28.));
        assert_eq!(rel("settings-file-colors-vcs-1"), (402., 114., 16., 16.));
        assert_eq!(rel("settings-file-colors-vcs-help"), (515., 60., 14., 14.));
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
