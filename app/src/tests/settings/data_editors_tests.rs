use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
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

fn add_data_editors_window(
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
        view.update(cx, |view, cx| view.select_page("data-editors", true, cx));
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

fn open_data_editors_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-data-editors-{}-{tag}",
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
    add_data_editors_window(cx, width, height)
}

#[gpui_kit::test]
fn data_editors_page_controls_live_preview_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_data_editors_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-data-editors-page").is_some());
        for id in [
            "settings-data-editors-use-custom-font",
            "settings-data-editors-font-family",
            "settings-data-editors-size-label",
            "settings-data-editors-font-size",
            "settings-data-editors-line-height-label",
            "settings-data-editors-line-height",
            "settings-data-editors-alternate-row-colors",
            "settings-data-editors-boolean-label",
            "settings-data-editors-show-boolean-as",
            "settings-data-editors-preview",
            "settings-data-editors-preview-row-0",
            "settings-data-editors-preview-active-0",
        ] {
            assert!(window.try_find(id).is_some(), "缺少数据编辑器页控件 {id}");
        }
        assert!(
            window
                .try_find("settings-data-editors-preview-checkbox-0")
                .is_none()
        );

        // 源码默认值：未勾选自定义字体（显示全局 JetBrains Mono / 13.0 / 1.2）、
        // 不交替行颜色、布尔值显示为文本。
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.data_editors_use_custom_font(cx));
            assert!(!pages.data_editors_alternate_row_colors(cx));
            assert_eq!(pages.data_editors_show_boolean_as(cx), "text");
            assert_eq!(pages.data_editors_font_family(cx), "JetBrains Mono");
            assert_eq!(pages.data_editors_font_size(cx), "13.0");
            assert_eq!(pages.data_editors_line_height(cx), "1.2");
            assert!(!pages.data_editors_is_dirty(cx));
        }
        let initial_row_height = f32::from(
            window
                .try_find("settings-data-editors-preview-row-0")
                .expect("预览第 1 行")
                .bounds()
                .size
                .height,
        );

        // 未勾选时字体族下拉禁用，不打开菜单。
        window.click("settings-data-editors-font-family", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-data-editors-font-family-menu")
                .is_none()
        );

        // 勾选自定义字体后启用字体族/字号/行高，并进入脏态。
        window.click("settings-data-editors-use-custom-font", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).data_editors_use_custom_font(cx));
        window.click("settings-data-editors-font-family", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-data-editors-font-family-menu")
                .is_some()
        );
        for id in [
            "settings-data-editors-font-family-menu-jetbrains-mono",
            "settings-data-editors-font-family-menu-consolas",
            "settings-data-editors-font-family-menu-segoe-ui",
            "settings-data-editors-font-family-menu-microsoft-yahei-ui",
        ] {
            assert!(window.try_find(id).is_some(), "缺少字体选项 {id}");
        }
        window.click("settings-data-editors-font-family-menu-consolas", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-data-editors-font-family-menu")
                .is_none()
        );
        assert_eq!(
            pages_entity.read(cx).data_editors_font_family(cx),
            "Consolas"
        );

        // 字号/行高输入实时影响预览行高（13*1.2+10=26→27 行距；20*2+10=50→51 行距）。
        let font_size = pages_entity
            .read(cx)
            .data_editors_input("font_size", cx)
            .expect("字号输入框");
        let line_height = pages_entity
            .read(cx)
            .data_editors_input("line_height", cx)
            .expect("行高输入框");
        font_size.update(cx, |input, cx| input.set_value("20", window, cx));
        line_height.update(cx, |input, cx| input.set_value("2.0", window, cx));
        window.render_frame(cx);
        let changed_row_height = f32::from(
            window
                .try_find("settings-data-editors-preview-row-0")
                .expect("预览第 1 行")
                .bounds()
                .size
                .height,
        );
        assert_eq!(initial_row_height, 27.0);
        assert_eq!(changed_row_height, 51.0);

        // 交替行颜色 + 布尔值显示为复选框。
        window.click("settings-data-editors-alternate-row-colors", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).data_editors_alternate_row_colors(cx));
        window.click("settings-data-editors-show-boolean-as", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-data-editors-show-boolean-as-menu")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-data-editors-show-boolean-as-menu-text")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-data-editors-show-boolean-as-menu-checkboxes")
                .is_some()
        );
        window.click("settings-data-editors-show-boolean-as-menu-checkboxes", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).data_editors_show_boolean_as(cx),
            "checkboxes"
        );
        assert!(
            window
                .try_find("settings-data-editors-preview-checkbox-0")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-data-editors-preview-active-0")
                .is_none()
        );

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).data_editors_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.use_custom_font")
            .unwrap(),
        json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.alternate_row_colors")
            .unwrap(),
        json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.show_boolean_as")
            .unwrap(),
        json!("checkboxes")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.font_family")
            .unwrap(),
        json!("Consolas")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.font_size")
            .unwrap(),
        json!(20.0)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.line_height")
            .unwrap(),
        json!(2.0)
    );

    // 放弃草稿恢复已保存值（含输入框文本）。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-data-editors-alternate-row-colors", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).data_editors_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("data-editors", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let pages = pages_entity.read(cx);
        assert!(!pages.data_editors_is_dirty(cx));
        assert!(pages.data_editors_use_custom_font(cx));
        assert!(pages.data_editors_alternate_row_colors(cx));
        assert_eq!(pages.data_editors_show_boolean_as(cx), "checkboxes");
        assert_eq!(pages.data_editors_font_family(cx), "Consolas");
        assert_eq!(pages.data_editors_font_size(cx), "20.0");
        assert_eq!(pages.data_editors_line_height(cx), "2.0");
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_data_editors_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let pages = pages2.read(cx);
        assert!(pages.data_editors_use_custom_font(cx));
        assert!(pages.data_editors_alternate_row_colors(cx));
        assert_eq!(pages.data_editors_show_boolean_as(cx), "checkboxes");
        assert_eq!(pages.data_editors_font_family(cx), "Consolas");
        assert_eq!(pages.data_editors_font_size(cx), "20.0");
        assert_eq!(pages.data_editors_line_height(cx), "2.0");
    });
}

#[gpui_kit::test]
fn data_editors_font_dirty_semantics_and_fallback_clamp_persist(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_data_editors_window(cx, 1040., 800., "fallback");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 勾选自定义字体并输入字号 16，再取消勾选：字体改动在未勾选时不计入修改，
        // 输入框回到全局字体值（对应 IDEA isModified / setDelegatingPreferencesImpl）。
        window.click("settings-data-editors-use-custom-font", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).data_editors_is_dirty(cx));
        let font_size = pages_entity
            .read(cx)
            .data_editors_input("font_size", cx)
            .expect("字号输入框");
        font_size.update(cx, |input, cx| input.set_value("16", window, cx));
        window.render_frame(cx);
        window.click("settings-data-editors-use-custom-font", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.data_editors_use_custom_font(cx));
            assert_eq!(pages.data_editors_font_size(cx), "13.0");
            assert_eq!(pages.data_editors_line_height(cx), "1.2");
            assert!(!pages.data_editors_is_dirty(cx));
        }

        // 非法字号回退 12.0、越界行高夹取到 3.0（EditorFontsConstants）。
        window.click("settings-data-editors-use-custom-font", cx);
        window.render_frame(cx);
        let font_size = pages_entity
            .read(cx)
            .data_editors_input("font_size", cx)
            .expect("字号输入框");
        let line_height = pages_entity
            .read(cx)
            .data_editors_input("line_height", cx)
            .expect("行高输入框");
        font_size.update(cx, |input, cx| input.set_value("abc", window, cx));
        line_height.update(cx, |input, cx| input.set_value("9", window, cx));
        window.render_frame(cx);
        window.click("settings-data-editors-alternate-row-colors", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.use_custom_font")
            .unwrap(),
        json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.font_size")
            .unwrap(),
        json!(12.0)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.line_height")
            .unwrap(),
        json!(3.0)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.alternate_row_colors")
            .unwrap(),
        json!(true)
    );

    // 重开窗口读回持久化值，并验证字号下界（4）与行高下界（0.6）夹取。
    let (handle2, view2, pages2) = add_data_editors_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(pages.data_editors_use_custom_font(cx));
            assert_eq!(pages.data_editors_font_family(cx), "JetBrains Mono");
            assert_eq!(pages.data_editors_font_size(cx), "12.0");
            assert_eq!(pages.data_editors_line_height(cx), "3.0");
            assert!(pages.data_editors_alternate_row_colors(cx));
        }
        let font_size = pages2
            .read(cx)
            .data_editors_input("font_size", cx)
            .expect("字号输入框");
        let line_height = pages2
            .read(cx)
            .data_editors_input("line_height", cx)
            .expect("行高输入框");
        font_size.update(cx, |input, cx| input.set_value("1", window, cx));
        line_height.update(cx, |input, cx| input.set_value("0.1", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view2.read(cx).message(), Some("设置已应用"));
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.data-editors.font_size")
            .unwrap(),
        json!(4.0)
    );
    let persisted_line_height = settings
        .get_raw("idea.settings.data-editors.line_height")
        .unwrap()
        .as_f64()
        .expect("行高为数字");
    assert!((persisted_line_height - 0.6).abs() < 1e-4);
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

#[gpui_kit::test]
fn data_editors_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/data-editors.png`（客户区 884×692）实测坐标。
    let (handle, view, _pages) = open_data_editors_window(cx, 884., 692., "geometry");
    // 页面内容宽 692 > 视口内容宽（884 − 256 − 32），设置壳据此启用横向滚动条。
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("data-editors")
        }),
        Some(692.)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-data-editors-page")
            .expect("数据编辑器页")
            .bounds();
        // 设置壳：256 侧栏 + 16 滚动区内边距；40 标题栏 + 36 页头 + 9 上内边距。
        assert_eq!(
            (f32::from(page.origin.x), f32::from(page.origin.y)),
            (272., 85.)
        );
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
        assert_eq!(f32::from(page.size.width), 692.0);
        assert_eq!(
            rel("settings-data-editors-use-custom-font"),
            (0., 0., 16., 16.)
        );
        assert_eq!(
            rel("settings-data-editors-font-family"),
            (24., 29., 266., 28.)
        );
        assert_eq!(
            rel("settings-data-editors-font-size"),
            (338., 30., 44., 28.)
        );
        assert_eq!(
            rel("settings-data-editors-line-height"),
            (470., 30., 44., 28.)
        );
        assert_eq!(
            rel("settings-data-editors-alternate-row-colors"),
            (0., 78., 16., 16.)
        );
        assert_eq!(
            rel("settings-data-editors-show-boolean-as"),
            (149., 107., 116., 28.)
        );
        let size_label = window
            .try_find("settings-data-editors-size-label")
            .expect("大小标签")
            .bounds();
        assert_eq!(
            (
                f32::from(size_label.origin.x - page.origin.x),
                f32::from(size_label.origin.y - page.origin.y),
                f32::from(size_label.size.height)
            ),
            (306., 29., 28.)
        );
        let line_label = window
            .try_find("settings-data-editors-line-height-label")
            .expect("行高标签")
            .bounds();
        assert_eq!(
            (
                f32::from(line_label.origin.x - page.origin.x),
                f32::from(line_label.origin.y - page.origin.y),
                f32::from(line_label.size.height)
            ),
            (398., 29., 28.)
        );
        let boolean_label = window
            .try_find("settings-data-editors-boolean-label")
            .expect("布尔值标签")
            .bounds();
        assert_eq!(
            (
                f32::from(boolean_label.origin.x - page.origin.x),
                f32::from(boolean_label.origin.y - page.origin.y),
                f32::from(boolean_label.size.height)
            ),
            (0., 107., 28.)
        );
        assert_eq!(rel("settings-data-editors-preview"), (0., 167., 692., 569.));
        assert_eq!(
            rel("settings-data-editors-preview-row-0"),
            (1., 195., 690., 27.)
        );
    })
    .unwrap();
}
