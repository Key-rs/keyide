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

fn add_scopes_window(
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
        view.update(cx, |view, cx| view.select_page("scopes", true, cx));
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

fn open_scopes_window(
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
        "keyide-settings-scopes-{}-{tag}",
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
    let (handle, view, pages) = add_scopes_window(cx, width, height);
    (handle, view, pages, base)
}

fn set_scope_input(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    text: &str,
) {
    let input = pages_entity
        .read_with(cx, |pages, cx| pages.scopes_input(field, cx))
        .expect("作用域输入框");
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn scopes_page_controls_add_validate_copy_save_move_apply_persist_and_reset(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity, base) = open_scopes_window(cx, 1040., 800., "behavior");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for id in [
            "settings-scopes-page",
            "settings-scopes-left",
            "settings-scopes-toolbar",
            "settings-scopes-add",
            "settings-scopes-remove",
            "settings-scopes-copy",
            "settings-scopes-save-as",
            "settings-scopes-overflow",
            "settings-scopes-divider",
            "settings-scopes-right",
            "settings-scopes-empty-left",
            "settings-scopes-empty-right",
        ] {
            assert!(window.try_find(id).is_some(), "缺少作用域页控件 {id}");
        }
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.scopes_value("names", cx).as_deref() == Some("")
                && pages.scopes_value("shared", cx).as_deref() == Some("")
                && pages.scopes_value("patterns", cx).as_deref() == Some("")
                && !pages.scopes_is_dirty(cx)
        }));
        assert_eq!(pages_entity.read(cx).scopes_selected(cx), None);

        // 空态下删除/复制/另存为禁用；溢出菜单项也禁用。
        window.click("settings-scopes-remove", cx);
        window.click("settings-scopes-copy", cx);
        window.click("settings-scopes-save-as", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "none");
        window.click("settings-scopes-overflow", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "overflow_menu");
        assert!(window.try_find("settings-scopes-overflow-menu").is_some());
        window.click("settings-scopes-move-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some(String::new())
        );
        window.click("settings-scopes-overflow", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "none");

        // 添加本地作用域：先打开菜单与对话框。
        window.click("settings-scopes-add", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "add_menu");
        assert!(window.try_find("settings-scopes-add-menu").is_some());
        window.click("settings-scopes-add-local", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "add_dialog");
        assert!(window.try_find("settings-scopes-dialog").is_some());
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "dialog", "   ");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-dialog-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-scopes-dialog-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("不能为空"), "空名校验：{error}");
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "dialog", "非项目文件");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-dialog-confirm", cx);
        window.render_frame(cx);
        let error = window
            .find("settings-scopes-dialog-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(error.contains("预定义"), "预定义名校验：{error}");
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "dialog", "我的作用域");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-dialog-confirm", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_popup(cx), "none");
        assert_eq!(pages_entity.read(cx).scopes_selected(cx), Some(0));
        assert!(window.try_find("settings-scopes-row-0").is_some());
        assert!(window.try_find("settings-scopes-empty-left").is_none());
        assert!(window.try_find("settings-scopes-shared").is_some());
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("我的作用域".to_string())
        );
        assert!(pages_entity.read_with(cx, |p, cx| p.scopes_is_dirty(cx)));
    });

    // 编辑名称/模式与共享复选。
    set_scope_input(cx, handle, &pages_entity, "name", "改名作用域");
    set_scope_input(cx, handle, &pages_entity, "pattern", "file[*]:*.rs");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-shared", cx);
        window.render_frame(cx);
        window.click("settings-scopes-shared-help", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains(".idea"));
        // 重复/预定义/空名校验阻止 Apply 并定位页。
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("改名作用域".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("patterns", cx)),
            Some("file[*]:*.rs".to_string())
        );
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("shared", cx)),
            Some("true".to_string())
        );
    });
    set_scope_input(cx, handle, &pages_entity, "name", "  ");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("作用域名称不能为空。"), "{message}");
        assert_eq!(view.read(cx).error_page(), Some("scopes"));
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "name", "改名作用域");

    // 添加共享作用域（默认未命名单名唯一）。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-add", cx);
        window.render_frame(cx);
        window.click("settings-scopes-add-shared", cx);
        window.render_frame(cx);
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "dialog", "第二个作用域");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-dialog-confirm", cx);
        window.render_frame(cx);
        // 选中行 0 后复制配置：插入「未命名」并继承模式。
        window.click("settings-scopes-row-0", cx);
        window.render_frame(cx);
        window.click("settings-scopes-copy", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).scopes_selected(cx), Some(1));
        assert!(window.try_find("settings-scopes-row-2").is_some());
        // 另存为相反作用域。
        window.click("settings-scopes-save-as", cx);
        window.render_frame(cx);
    })
    .unwrap();
    set_scope_input(cx, handle, &pages_entity, "dialog", "另存共享");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-dialog-confirm", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let p = pages_entity.read(cx);
        assert_eq!(
            p.scopes_value("names", cx),
            Some("改名作用域;未命名;第二个作用域;另存共享".to_string())
        );
        assert_eq!(
            p.scopes_value("shared", cx),
            Some("true;true;true;false".to_string())
        );
        assert_eq!(
            p.scopes_value("patterns", cx),
            Some("file[*]:*.rs;file[*]:*.rs;;file[*]:*.rs".to_string())
        );
        assert_eq!(p.scopes_selected(cx), Some(3));
    });

    // 溢出菜单上移/下移 & 删除。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-scopes-row-1", cx);
        window.render_frame(cx);
        window.click("settings-scopes-overflow", cx);
        window.render_frame(cx);
        window.click("settings-scopes-move-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("未命名;改名作用域;第二个作用域;另存共享".to_string())
        );
        assert_eq!(pages_entity.read(cx).scopes_selected(cx), Some(0));
        window.click("settings-scopes-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("改名作用域;第二个作用域;另存共享".to_string())
        );
        // Apply 持久化。
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| assert!(!pages_entity.read_with(cx, |p, cx| p.scopes_is_dirty(cx))));
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings.get_raw("idea.settings.scopes.names").unwrap(),
        keyide_platform::serde_json::json!(["改名作用域", "第二个作用域", "另存共享"])
    );
    assert_eq!(
        settings.get_raw("idea.settings.scopes.shared").unwrap(),
        keyide_platform::serde_json::json!([true, true, false])
    );
    assert_eq!(
        settings.get_raw("idea.settings.scopes.patterns").unwrap(),
        keyide_platform::serde_json::json!(["file[*]:*.rs", "", "file[*]:*.rs"])
    );

    // 修改后放弃恢复已保存值。
    set_scope_input(cx, handle, &pages_entity, "name", "临时名字");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |p, cx| p.scopes_is_dirty(cx)));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("scopes", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read_with(cx, |p, cx| p.scopes_is_dirty(cx)));
        assert_eq!(
            pages_entity.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("改名作用域;第二个作用域;另存共享".to_string())
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_scopes_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            pages2.read_with(cx, |p, cx| p.scopes_value("names", cx)),
            Some("改名作用域;第二个作用域;另存共享".to_string())
        );
        assert_eq!(
            pages2.read_with(cx, |p, cx| p.scopes_value("shared", cx)),
            Some("true;true;false".to_string())
        );
    })
    .unwrap();

    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn scopes_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/scopes.png`（客户区 884×692）。
    let (handle, _view, _pages, base) = open_scopes_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let abs = |id: &'static str| {
            let b = window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds();
            (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        assert_eq!(abs("settings-scopes-left"), (256., 76., 125., 565.));
        assert_eq!(abs("settings-scopes-right"), (382., 76., 502., 565.));
        assert_eq!(abs("settings-scopes-divider"), (381., 76., 1., 565.));
        assert_eq!(abs("settings-scopes-toolbar"), (256., 76., 125., 23.));
        assert_eq!(abs("settings-scopes-empty-left").0, 256.);
        assert_eq!(abs("settings-scopes-empty-left").1, 275.);
        assert_eq!(abs("settings-scopes-empty-left").2, 125.);
        assert_eq!(abs("settings-scopes-empty-right").0, 382.);
        assert_eq!(abs("settings-scopes-empty-right").1, 350.);
        assert_eq!(abs("settings-scopes-empty-right").2, 502.);
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
