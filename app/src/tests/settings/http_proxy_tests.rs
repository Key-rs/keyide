use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::credentials::MemoryCredentialStore;
use keyide_product_idea::settings_pages::IdeaSettingsPagesController;
use keyide_ui::api::settings::ui::SettingsView;
use std::sync::Arc;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_http_proxy_window(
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
            view.select_page("system-settings.http-proxy", true, cx)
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

fn open_http_proxy_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-http-proxy-{}-{tag}",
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
    cx.update(|cx| {
        let app = keyide_ui::api::host::host_application(cx).expect("应用");
        app.set_credential_store(Arc::new(MemoryCredentialStore::new()));
    });
    add_http_proxy_window(cx, width, height)
}

fn set_proxy_input(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
    field: &str,
    text: &str,
) {
    let input = pages_entity
        .read_with(cx, |pages, _| pages.http_proxy_input(field))
        .expect("代理输入框");
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn http_proxy_page_controls_modes_validation_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_http_proxy_window(cx, 1040., 800., "behavior");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("本地监听");
    let port = listener.local_addr().unwrap().port().to_string();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-http-proxy-page").is_some());
        for id in [
            "settings-http-proxy-mode-direct",
            "settings-http-proxy-mode-auto",
            "settings-http-proxy-mode-manual",
            "settings-http-proxy-system-link",
            "settings-http-proxy-pac-checkbox",
            "settings-http-proxy-pac-field",
            "settings-http-proxy-clear-passwords",
            "settings-http-proxy-protocol-http",
            "settings-http-proxy-protocol-socks",
            "settings-http-proxy-host-field",
            "settings-http-proxy-port",
            "settings-http-proxy-port-up",
            "settings-http-proxy-port-down",
            "settings-http-proxy-exceptions-field",
            "settings-http-proxy-auth",
            "settings-http-proxy-login-field",
            "settings-http-proxy-password-field",
            "settings-http-proxy-remember",
            "settings-http-proxy-check-connection",
        ] {
            assert!(window.try_find(id).is_some(), "缺少 HTTP 代理页控件 {id}");
        }
        // 默认：自动检测（ProxyConfiguration.autodetect）、PAC 关、HTTP、端口 80、未认证。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            let value = |key| pages.http_proxy_value(key, cx);
            value("mode").as_deref() == Some("auto")
                && value("pac_enabled").as_deref() == Some("false")
                && value("pac_url").as_deref() == Some("")
                && value("protocol").as_deref() == Some("http")
                && value("host").as_deref() == Some("")
                && value("port").as_deref() == Some("80")
                && value("exceptions").as_deref() == Some("")
                && value("auth").as_deref() == Some("false")
                && value("login").as_deref() == Some("")
                && value("password").as_deref() == Some("")
                && value("remember").as_deref() == Some("false")
                && !pages.http_proxy_is_dirty(cx)
        }));

        // 系统代理设置链接。
        window.click("settings-http-proxy-system-link", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("系统代理"),
            "系统代理链接应给出提示：{message}"
        );

        // 切到手动模式，空主机校验阻止 Apply。
        window.click("settings-http-proxy-mode-manual", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-check-connection", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("主机名为空"),
            "空主机检查连接应校验失败：{message}"
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("主机名为空"),
            "空主机 Apply 应校验失败：{message}"
        );
        assert_eq!(
            view.read(cx).error_page(),
            Some("system-settings.http-proxy")
        );

        // 切换 SOCKS/HTTP 与端口 spinner +/-。
        window.click("settings-http-proxy-protocol-socks", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-protocol-http", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-port-up", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-port-up", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-port-down", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("port", cx)),
            Some("81".to_string())
        );
    })
    .unwrap();

    let expected_port = port.clone();
    set_proxy_input(cx, handle, &pages_entity, "host", "127.0.0.1");
    set_proxy_input(cx, handle, &pages_entity, "port", &expected_port);
    set_proxy_input(
        cx,
        handle,
        &pages_entity,
        "exceptions",
        "*.example.com, 192.168.*",
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 本地监听端口连接检查成功。
        window.click("settings-http-proxy-check-connection", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("连接成功"),
            "本地端口检查连接应成功：{message}"
        );

        // 代理身份验证校验。
        window.click("settings-http-proxy-auth", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("登录名为空"), "登录名校验：{message}");
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "login", "alice");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("密码为空"), "密码校验：{message}");
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "password", "s3cret");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-remember", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-check-connection", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).http_proxy_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    for (key, expected) in [
        ("mode", "manual".to_string()),
        ("protocol", "http".to_string()),
        ("host", "127.0.0.1".to_string()),
        ("port", expected_port.clone()),
        ("exceptions", "*.example.com, 192.168.*".to_string()),
        ("auth", "true".to_string()),
        ("login", "alice".to_string()),
        ("remember", "true".to_string()),
    ] {
        let raw = settings
            .get_raw(&format!("idea.settings.system-settings.http-proxy.{key}"))
            .unwrap();
        let actual = match raw {
            keyide_platform::serde_json::Value::String(text) => text,
            keyide_platform::serde_json::Value::Bool(value) => value.to_string(),
            other => other.to_string(),
        };
        assert_eq!(actual, expected, "Apply 持久化 {key}");
    }
    assert_eq!(
        application
            .credential_store()
            .get("keyide.http-proxy", &format!("127.0.0.1:{expected_port}"))
            .unwrap(),
        Some("s3cret".to_string())
    );

    // 自动模式 + PAC URL 校验；切模式后 Apply 清理当前凭据。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-mode-auto", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-pac-checkbox", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("URL 为空"), "PAC URL 空校验：{message}");
        window.click("settings-http-proxy-clear-passwords", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("已清除代理密码"),
            "清除密码提示：{message}"
        );
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "pac_url", "ftp://invalid");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("URL 无效"), "PAC URL 无效校验：{message}");
    })
    .unwrap();
    set_proxy_input(
        cx,
        handle,
        &pages_entity,
        "pac_url",
        "https://example.com/wpad.pac",
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| assert!(!pages_entity.read(cx).http_proxy_is_dirty(cx)));
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.http-proxy.mode")
            .unwrap(),
        keyide_platform::serde_json::json!("auto")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.http-proxy.pac_enabled")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.http-proxy.pac_url")
            .unwrap(),
        keyide_platform::serde_json::json!("https://example.com/wpad.pac")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.http-proxy.auth")
            .unwrap(),
        keyide_platform::serde_json::json!(false)
    );
    assert_eq!(
        application
            .credential_store()
            .get("keyide.http-proxy", &format!("127.0.0.1:{expected_port}"))
            .unwrap(),
        None
    );

    // 放弃草稿恢复已保存值。
    set_proxy_input(
        cx,
        handle,
        &pages_entity,
        "pac_url",
        "https://other.example/pac",
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(pages_entity.read(cx).http_proxy_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.http-proxy",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).http_proxy_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("pac_url", cx)),
            Some("https://example.com/wpad.pac".to_string())
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_http_proxy_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("mode", cx)),
            Some("auto".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("pac_enabled", cx)),
            Some("true".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("pac_url", cx)),
            Some("https://example.com/wpad.pac".to_string())
        );
    });
}

#[gpui_kit::test]
fn http_proxy_exceptions_dialog_remember_credentials_and_edge_validation(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_http_proxy_window(cx, 1040., 800., "edge");
    let message = |window: &mut Window| {
        window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string()
    };

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 自动模式下 PAC 复选可用；切到直接/手动后禁用控件不响应点击。
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("pac_enabled", cx)),
            Some("false".to_string())
        );
        window.click("settings-http-proxy-pac-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("pac_enabled", cx)),
            Some("true".to_string())
        );
        window.click("settings-http-proxy-pac-checkbox", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-mode-direct", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-pac-checkbox", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-protocol-socks", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-port-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("pac_enabled", cx)),
            Some("false".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("protocol", cx)),
            Some("http".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("port", cx)),
            Some("80".to_string())
        );

        // 直接模式下例外主机展开按钮禁用，不打开对话框。
        window.click("settings-http-proxy-exceptions-expand", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).http_proxy_exceptions_dialog_open());

        // 手动模式下可切换 SOCKS、端口步进与例外对话框。
        window.click("settings-http-proxy-mode-manual", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-protocol-socks", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("protocol", cx)),
            Some("socks".to_string())
        );
        window.click("settings-http-proxy-port-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("port", cx)),
            Some("81".to_string())
        );
        window.click("settings-http-proxy-port-down", cx);
        window.render_frame(cx);
        window.click("settings-http-proxy-exceptions-expand", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).http_proxy_exceptions_dialog_open());
        window.render_frame(cx);
    })
    .unwrap();
    let dialog_input =
        pages_entity.read_with(cx, |pages, _| pages.http_proxy_exceptions_dialog_input());
    cx.update_window(handle, |_, window, cx| {
        dialog_input.update(cx, |input, cx| {
            input.set_value("localhost, *.corp.example\n192.168.*", window, cx);
        });
        window.render_frame(cx);
        window.click("settings-http-proxy-exceptions-confirm", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).http_proxy_exceptions_dialog_open());
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("exceptions", cx)),
            Some("localhost, *.corp.example, 192.168.*".to_string())
        );
    });
    // 再次打开后取消不修改字段。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-exceptions-expand", cx);
        window.render_frame(cx);
        dialog_input.update(cx, |input, cx| {
            input.set_value("changed.example", window, cx);
        });
        window.render_frame(cx);
        window.click("settings-http-proxy-exceptions-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).http_proxy_exceptions_dialog_open());
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("exceptions", cx)),
            Some("localhost, *.corp.example, 192.168.*".to_string())
        );
    });

    // 主机/端口校验错误态。
    set_proxy_input(cx, handle, &pages_entity, "host", "bad host");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-check-connection", cx);
        window.render_frame(cx);
        assert!(message(window).contains("主机值无效"));
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "host", "127.0.0.1");
    set_proxy_input(cx, handle, &pages_entity, "port", "70000");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-check-connection", cx);
        window.render_frame(cx);
        assert!(message(window).contains("端口号无效"));
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "port", "8080");

    // 认证但未勾选「记住」：Apply 不写入凭据库；重开窗口不读回密码。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-auth", cx);
        window.render_frame(cx);
    })
    .unwrap();
    set_proxy_input(cx, handle, &pages_entity, "login", "bob");
    set_proxy_input(cx, handle, &pages_entity, "password", "pw2");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).http_proxy_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.http_proxy_value("remember", cx)),
            Some("false".to_string())
        );
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    assert_eq!(
        application
            .credential_store()
            .get("keyide.http-proxy", "127.0.0.1:8080")
            .unwrap(),
        None
    );
    let (handle2, _view2, pages2) = add_http_proxy_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("mode", cx)),
            Some("manual".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("auth", cx)),
            Some("true".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("login", cx)),
            Some("bob".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.http_proxy_value("password", cx)),
            Some(String::new())
        );
    });

    // 勾选「记住」后写入凭据并在同一会话读回；取消记住后 Apply 删除凭据。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-remember", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        application
            .credential_store()
            .get("keyide.http-proxy", "127.0.0.1:8080")
            .unwrap(),
        Some("pw2".to_string())
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-http-proxy-remember", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        application
            .credential_store()
            .get("keyide.http-proxy", "127.0.0.1:8080")
            .unwrap(),
        None
    );
}

#[gpui_kit::test]
fn http_proxy_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.http-proxy.png`（客户区 884×692）。
    let (handle, _view, _pages) = open_http_proxy_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-http-proxy-page")
            .expect("HTTP 代理页")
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
        assert_eq!(f32::from(page.size.width), 582.0);
        assert_eq!(rel("settings-http-proxy-mode-direct"), (0., 6., 16., 16.));
        assert_eq!(rel("settings-http-proxy-mode-auto"), (0., 35., 16., 16.));
        assert_eq!(rel("settings-http-proxy-pac-field"), (260., 64., 322., 28.));
        assert_eq!(
            rel("settings-http-proxy-clear-passwords"),
            (24., 127., 124., 28.)
        );
        assert_eq!(rel("settings-http-proxy-mode-manual"), (0., 167., 16., 16.));
        assert_eq!(
            rel("settings-http-proxy-protocol-http"),
            (24., 196., 16., 16.)
        );
        assert_eq!(
            rel("settings-http-proxy-protocol-socks"),
            (94., 196., 16., 16.)
        );
        // 中文标签列宽 130（英文参考 85），三行手动字段整体右移 45px，右边仍与参考一致（x=854）。
        assert_eq!(
            rel("settings-http-proxy-host-field"),
            (154., 225., 428., 28.)
        );
        assert_eq!(rel("settings-http-proxy-port"), (154., 265., 93., 28.));
        assert_eq!(
            rel("settings-http-proxy-exceptions-field"),
            (154., 305., 428., 28.)
        );
        assert_eq!(rel("settings-http-proxy-auth"), (24., 366., 16., 16.));
        assert_eq!(
            rel("settings-http-proxy-login-field"),
            (113., 395., 469., 28.)
        );
        assert_eq!(
            rel("settings-http-proxy-password-field"),
            (113., 435., 469., 28.)
        );
        assert_eq!(rel("settings-http-proxy-remember"), (113., 475., 16., 16.));
        assert_eq!(
            rel("settings-http-proxy-check-connection"),
            (0., 504., 132., 28.)
        );
    })
    .unwrap();
}
