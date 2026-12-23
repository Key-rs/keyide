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

fn add_certificates_window(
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
        view.update(cx, |view, cx| {
            view.select_page("system-settings.certificates", true, cx)
        });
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

fn base_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "keyide-settings-certificates-{}-{tag}",
        std::process::id()
    ))
}

fn open_certificates_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let base = base_dir(tag);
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
    add_certificates_window(cx, width, height)
}

fn set_add_input(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    text: &str,
) {
    let input = pages_entity.read_with(cx, |pages, cx| pages.certificates_add_input(cx));
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn certificates_page_controls_dialog_add_remove_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_certificates_window(cx, 1040., 760., "behavior");
    let base = base_dir("behavior");
    let project = base.join("project");
    let valid_cert = project.join("test-cert.pem");
    std::fs::write(
        &valid_cert,
        "-----BEGIN CERTIFICATE-----\nTEST\n-----END CERTIFICATE-----\n",
    )
    .unwrap();
    let bad_ext = project.join("certificate.txt");
    std::fs::write(&bad_ext, "not a cert").unwrap();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-certificates-page").is_some());
        for id in [
            "settings-certificates-accept",
            "settings-certificates-box",
            "settings-certificates-add",
            "settings-certificates-remove",
            "settings-certificates-empty",
            "settings-certificates-details",
        ] {
            assert!(window.try_find(id).is_some(), "缺少服务器证书页控件 {id}");
        }
        assert!(pages_entity.read_with(cx, |pages, cx| {
            !pages.certificates_accept_non_trusted(cx)
                && pages.certificates_count(cx) == 0
                && pages.certificates_selected(cx).is_none()
                && !pages.certificates_is_dirty(cx)
        }));
        let empty_label = window
            .find("settings-certificates-empty")
            .label()
            .unwrap_or_default()
            .to_string();
        let _ = empty_label;

        // 勾选自动接受非可信证书 → 脏状态。
        window.click("settings-certificates-accept", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).certificates_accept_non_trusted(cx));
        assert!(pages_entity.read(cx).certificates_is_dirty(cx));

        // 打开添加对话框；取消不改状态。
        window.click("settings-certificates-add", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).certificates_add_dialog_open(cx));
        assert!(window.try_find("settings-certificates-dialog").is_some());
        window.click("settings-certificates-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).certificates_add_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).certificates_count(cx), 0);
    })
    .unwrap();

    // 空路径 / 不支持扩展名 / 不存在路径 / 有效文件。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-add", cx);
        window.render_frame(cx);
        window.click("settings-certificates-confirm", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let error = cx
        .update_window(handle, |_, window, _| {
            window
                .find("settings-certificates-error")
                .label()
                .unwrap_or_default()
                .to_string()
        })
        .unwrap();
    assert!(error.contains("请选择证书文件"), "空路径错误：{error}");

    set_add_input(cx, handle, &pages_entity, bad_ext.to_str().unwrap());
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-certificates-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("仅支持"), "扩展名校验错误：{error}");
    })
    .unwrap();

    set_add_input(
        cx,
        handle,
        &pages_entity,
        project.join("missing.cer").to_str().unwrap(),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-certificates-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("无法读取"), "缺失文件错误：{error}");
    })
    .unwrap();

    set_add_input(cx, handle, &pages_entity, valid_cert.to_str().unwrap());
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-confirm", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).certificates_add_dialog_open(cx));
        assert!(window.try_find("settings-certificates-item-0").is_some());
        assert_eq!(pages_entity.read(cx).certificates_count(cx), 1);
        assert_eq!(pages_entity.read(cx).certificates_selected(cx), Some(0));
        assert!(window.try_find("settings-certificates-empty").is_none());
        let name = window
            .find("settings-certificates-detail-name")
            .label()
            .unwrap_or_default()
            .to_string();
        let path = window
            .find("settings-certificates-detail-path")
            .label()
            .unwrap_or_default()
            .to_string();
        let size = window
            .find("settings-certificates-detail-size")
            .label()
            .unwrap_or_default()
            .to_string();
        assert_eq!(name, "test-cert.pem");
        assert_eq!(path, valid_cert.to_str().unwrap());
        assert!(size.contains("字节"), "详情应显示文件大小：{size}");

        // 移除再重新添加后 Apply 持久化。
        window.click("settings-certificates-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).certificates_count(cx), 0);
        assert!(window.try_find("settings-certificates-empty").is_some());
        window.click("settings-certificates-add", cx);
        window.render_frame(cx);
    })
    .unwrap();
    set_add_input(cx, handle, &pages_entity, valid_cert.to_str().unwrap());
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-confirm", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).certificates_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.certificates.accept_non_trusted")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.certificates.accepted")
            .unwrap(),
        keyide_platform::serde_json::json!([valid_cert.to_str().unwrap()])
    );

    // 放弃草稿恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-certificates-accept", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).certificates_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.certificates",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).certificates_is_dirty(cx));
        assert!(pages_entity.read(cx).certificates_accept_non_trusted(cx));
        assert_eq!(pages_entity.read(cx).certificates_count(cx), 1);
        assert_eq!(pages_entity.read(cx).certificates_selected(cx), Some(0));
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_certificates_window(cx, 1040., 760.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(pages2.read(cx).certificates_accept_non_trusted(cx));
        assert_eq!(pages2.read(cx).certificates_count(cx), 1);
        assert_eq!(
            pages2.read(cx).certificates_paths(cx),
            vec![valid_cert.to_str().unwrap().to_string()]
        );
    });
}

#[gpui_kit::test]
fn certificates_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.certificates.png`（客户区 884×692）。
    let (handle, _view, _pages) = open_certificates_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-certificates-page")
            .expect("服务器证书页")
            .bounds();
        let bounds = |id: &'static str| {
            window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds()
        };
        let rel = |id: &'static str| {
            let b = bounds(id);
            (
                f32::from(b.origin.x - page.origin.x),
                f32::from(b.origin.y - page.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        assert_eq!(f32::from(page.size.width), 596.0);
        assert_eq!(rel("settings-certificates-accept"), (0., 0., 16., 16.));
        assert_eq!(rel("settings-certificates-box"), (0., 52., 596., 120.));
        assert_eq!(rel("settings-certificates-add"), (1., 53., 24., 24.));
        assert_eq!(rel("settings-certificates-remove"), (27., 53., 24., 24.));
        let details = bounds("settings-certificates-details");
        assert_eq!(
            (
                f32::from(details.origin.x - page.origin.x),
                f32::from(details.origin.y - page.origin.y),
                f32::from(details.size.width)
            ),
            (0., 358., 596.)
        );
    })
    .unwrap();
}
