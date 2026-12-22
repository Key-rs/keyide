use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_product_idea::settings_pages::IdeaSettingsPagesController;
use keyide_ui::api::settings::ui::SettingsView;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_passwords_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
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
            view.select_page("system-settings.passwords", true, cx)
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

fn open_passwords_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
    std::path::PathBuf,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-passwords-{}-{tag}",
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
    let (handle, view, pages) = add_passwords_window(cx, width, height);
    (handle, view, pages, base)
}

fn set_password_input(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
    field: &str,
    text: &str,
) {
    let input = pages_entity
        .read_with(cx, |pages, _| pages.passwords_input(field))
        .expect("密码页输入框");
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn passwords_page_controls_providers_linkage_validation_apply_persist_and_reset(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity, base) = open_passwords_window(cx, 1040., 800., "behavior");
    let dir = base.join("dbdir");
    std::fs::create_dir_all(&dir).unwrap();
    let custom_db = base.join("custom.kdbx").to_string_lossy().into_owned();
    let default_db = cx.update(|cx| {
        keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .config_dir()
            .join("c.kdbx")
            .to_string_lossy()
            .into_owned()
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-passwords-page").is_some());
        for id in [
            "settings-passwords-provider-keepass",
            "settings-passwords-provider-memory",
            "settings-passwords-db-field",
            "settings-passwords-db-browse",
            "settings-passwords-actions",
            "settings-passwords-pgp-checkbox",
            "settings-passwords-pgp-combo",
        ] {
            assert!(window.try_find(id).is_some(), "缺少密码页控件 {id}");
        }
        assert!(
            window
                .try_find("settings-passwords-browse-dialog")
                .is_none()
        );
        assert!(window.try_find("settings-passwords-actions-menu").is_none());

        // 默认：在 KeePass 中，数据库为配置目录 c.kdbx，PGP 未启用，未脏。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            let value = |key| pages.passwords_value(key, cx);
            value("provider").as_deref() == Some("keepass")
                && value("keepass_db").as_deref() == Some(default_db.as_str())
                && value("pgp_enabled").as_deref() == Some("false")
                && !pages.passwords_is_dirty(cx)
        }));

        // PGP 未勾选时下拉框禁用、点击无反馈；勾选后启用并可给出未配置密钥提示。
        window.click("settings-passwords-pgp-combo", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-message").is_none());
        window.click("settings-passwords-pgp-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("pgp_enabled", cx)),
            Some("true".to_string())
        );
        window.click("settings-passwords-pgp-combo", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("未配置 PGP 密钥"));
        window.click("settings-passwords-pgp-checkbox", cx);
        window.render_frame(cx);

        // 浏览对话框：目录自动追加 c.kdbx；非 .kdbx 报错且保持打开；取消不改值。
        window.click("settings-passwords-db-browse", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-passwords-browse-dialog")
                .is_some()
        );
    })
    .unwrap();
    set_password_input(cx, handle, &pages_entity, "browse", &dir.to_string_lossy());
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-browse-confirm", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let dir_db = dir.join("c.kdbx").to_string_lossy().into_owned();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).passwords_browse_dialog_open());
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("keepass_db", cx)),
            Some(dir_db.clone())
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-db-browse", cx);
        window.render_frame(cx);
    })
    .unwrap();
    set_password_input(cx, handle, &pages_entity, "browse", "bad.txt");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-browse-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-passwords-browse-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains(".kdbx"), "浏览校验错误：{error}");
        assert!(pages_entity.read(cx).passwords_browse_dialog_open());
        window.click("settings-passwords-browse-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).passwords_browse_dialog_open());
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("keepass_db", cx)),
            Some(dir_db)
        );
    });

    // 操作菜单：无文件时「清除」禁用，其余项点击提示后端不可用并关闭菜单。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-actions", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-passwords-actions-menu").is_some());
        window.click("settings-passwords-menu-import", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).passwords_actions_menu_open());
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("KeePass 数据库操作失败"));
        window.click("settings-passwords-actions", cx);
        window.render_frame(cx);
        window.click("settings-passwords-menu-master-password", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-passwords-actions-menu").is_none());
    })
    .unwrap();

    // 路径校验：为空 / 目录 / 非 .kdbx 阻止 Apply 并定位页。
    set_password_input(cx, handle, &pages_entity, "keepass_db", "   ");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("KeePass 数据库路径为空。"), "{message}");
        assert_eq!(
            view.read(cx).error_page(),
            Some("system-settings.passwords")
        );
        assert_eq!(view.read(cx).selected_page(), "system-settings.passwords");
    })
    .unwrap();
    set_password_input(
        cx,
        handle,
        &pages_entity,
        "keepass_db",
        &dir.to_string_lossy(),
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("KeePass 数据库文件为目录。"), "{message}");
    })
    .unwrap();
    set_password_input(cx, handle, &pages_entity, "keepass_db", "not-a-db.txt");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("KeePass 数据库文件应以“.kdbx”结尾。"),
            "{message}"
        );
    })
    .unwrap();

    // 有效路径 + PGP 开关 Apply 持久化。
    set_password_input(cx, handle, &pages_entity, "keepass_db", &custom_db);
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-pgp-checkbox", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).passwords_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.passwords.provider")
            .unwrap(),
        keyide_platform::serde_json::json!("keepass")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.passwords.keepass_db")
            .unwrap(),
        keyide_platform::serde_json::json!(custom_db)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.passwords.pgp_enabled")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );

    // 切到不保存：Keepass 组禁用，数据库/PGP 不可操作；Apply 写 provider。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-passwords-provider-memory", cx);
        window.render_frame(cx);
        window.click("settings-passwords-db-browse", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-passwords-browse-dialog")
                .is_none()
        );
        window.click("settings-passwords-actions", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-passwords-actions-menu").is_none());
        window.click("settings-passwords-pgp-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("pgp_enabled", cx)),
            Some("true".to_string())
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.passwords.provider")
            .unwrap(),
        keyide_platform::serde_json::json!("memory_only")
    );

    // 放弃草稿恢复已保存值。
    set_password_input(
        cx,
        handle,
        &pages_entity,
        "keepass_db",
        "C:/scratch/other.kdbx",
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(pages_entity.read(cx).passwords_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.passwords",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).passwords_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("provider", cx)),
            Some("memory_only".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("keepass_db", cx)),
            Some(custom_db.clone())
        );
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.passwords_value("pgp_enabled", cx)),
            Some("true".to_string())
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_passwords_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.passwords_value("provider", cx)),
            Some("memory_only".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.passwords_value("keepass_db", cx)),
            Some(custom_db.clone())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.passwords_value("pgp_enabled", cx)),
            Some("true".to_string())
        );
    });

    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn passwords_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.passwords.png`（客户区 884×692）。
    let (handle, _view, _pages, base) = open_passwords_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-passwords-page")
            .expect("密码页")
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
        assert_eq!(
            rel("settings-passwords-provider-keepass"),
            (24., 25., 16., 16.)
        );
        assert_eq!(rel("settings-passwords-db-field"), (112., 54., 456., 28.));
        assert_eq!(rel("settings-passwords-db-browse"), (540., 56., 24., 24.));
        assert_eq!(rel("settings-passwords-actions"), (572., 56., 24., 24.));
        assert_eq!(
            rel("settings-passwords-pgp-checkbox"),
            (48., 100., 16., 16.)
        );
        assert_eq!(rel("settings-passwords-pgp-combo"), (437., 94., 159., 28.));
        assert_eq!(
            rel("settings-passwords-provider-memory"),
            (24., 134., 16., 16.)
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
