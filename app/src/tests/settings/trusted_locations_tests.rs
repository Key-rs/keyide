use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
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

fn add_trusted_locations_window(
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
            view.select_page("trusted-locations", true, cx)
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

fn open_trusted_locations_window(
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
        "keyide-settings-trusted-locations-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: Some(root),
                env_folder: None,
            },
            config,
            &[],
        );
    });
    cx.run_until_parked();
    add_trusted_locations_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn persisted_store(cx: &mut gpui_kit::App, suffix: &str) -> keyide_platform::serde_json::Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw(&format!("idea.settings.trusted-locations.{suffix}"))
        .unwrap_or(json!([]))
}

fn persisted_trusted_paths(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    persisted_store(cx, "trusted_paths")
}

fn persisted_explicit_paths(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    persisted_store(cx, "explicit_trusted_paths")
}

fn rel_bounds(
    window: &Window,
    origin_x: f32,
    origin_y: f32,
    id: &'static str,
) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id)
        .unwrap_or_else(|| panic!("缺少 {id}"))
        .bounds();
    (
        f32::from(b.origin.x) - origin_x,
        f32::from(b.origin.y) - origin_y,
        f32::from(b.size.width),
        f32::from(b.size.height),
    )
}

#[gpui_kit::test]
fn trusted_locations_page_add_move_remove_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_trusted_locations_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-trusted-locations-page").is_some());
        for id in [
            "settings-trusted-locations-title",
            "settings-trusted-locations-box",
            "settings-trusted-locations-toolbar",
            "settings-trusted-locations-add",
            "settings-trusted-locations-remove",
            "settings-trusted-locations-up",
            "settings-trusted-locations-down",
            "settings-trusted-locations-empty",
        ] {
            assert!(window.try_find(id).is_some(), "缺少受信任位置页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 0);
            assert_eq!(pages.trusted_locations_selected(cx), None);
            assert!(!pages.trusted_locations_is_dirty(cx));
            assert!(!pages.trusted_locations_dialog_open(cx));
        }

        // 空态禁用按钮点击无效。
        window.click("settings-trusted-locations-remove", cx);
        window.click("settings-trusted-locations-up", cx);
        window.click("settings-trusted-locations-down", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).trusted_locations_len(cx), 0);
        assert!(!pages_entity.read(cx).trusted_locations_dialog_open(cx));

        // 打开对话框后取消不产生条目。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).trusted_locations_dialog_open(cx));
        for id in [
            "settings-trusted-locations-dialog",
            "settings-trusted-locations-dialog-path",
            "settings-trusted-locations-dialog-cancel",
            "settings-trusted-locations-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少新建位置对话框 {id}");
        }
        window.click("settings-trusted-locations-dialog-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).trusted_locations_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).trusted_locations_len(cx), 0);

        // 新增 A：空表插入 index 0。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("C:\\A", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 1);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\A")
            );
            assert_eq!(pages.trusted_locations_selected(cx), None);
            assert!(pages.trusted_locations_is_dirty(cx));
        }
        assert!(
            !window
                .try_find("settings-trusted-locations-empty")
                .is_some()
        );

        // 新增 B：无选中时插入 max(len-1,0)=0，因此 B 在 A 前。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("C:\\B", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 2);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\B")
            );
            assert_eq!(
                pages.trusted_locations_item(1, cx).as_deref(),
                Some("C:\\A")
            );
        }

        // 选中第 1 行（A）后新增 "~/C"：插入到选中索引前，~ 展开为用户主目录，原选中项右移。
        window.click("settings-trusted-locations-row-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).trusted_locations_selected(cx),
            Some(1)
        );
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("~/C", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 3);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\B")
            );
            let expanded = pages.trusted_locations_item(1, cx).expect("展开后的路径");
            assert!(expanded.ends_with("/C"), "路径应展开 ~：{expanded}");
            assert!(!expanded.starts_with('~'));
            assert_eq!(
                pages.trusted_locations_item(2, cx).as_deref(),
                Some("C:\\A")
            );
            assert_eq!(pages.trusted_locations_selected(cx), Some(2));
        }

        // 选中第 1 行（展开后的 C），上移一次；首行后上移禁用；再下移两次到末尾。
        window.click("settings-trusted-locations-row-1", cx);
        window.render_frame(cx);
        let c_path = pages_entity
            .read(cx)
            .trusted_locations_item(1, cx)
            .expect("C 路径");
        window.click("settings-trusted-locations-up", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_selected(cx), Some(0));
            assert_eq!(pages.trusted_locations_item(0, cx), Some(c_path.clone()));
        }
        window.click("settings-trusted-locations-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).trusted_locations_selected(cx),
            Some(0)
        );
        window.click("settings-trusted-locations-down", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).trusted_locations_selected(cx),
            Some(1)
        );
        window.click("settings-trusted-locations-down", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_selected(cx), Some(2));
            assert_eq!(pages.trusted_locations_item(2, cx), Some(c_path));
        }

        // 移除选中末行 C。
        window.click("settings-trusted-locations-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 2);
            assert_eq!(pages.trusted_locations_selected(cx), None);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\B")
            );
            assert_eq!(
                pages.trusted_locations_item(1, cx).as_deref(),
                Some("C:\\A")
            );
        }

        // 无选中新增 D：长度 2 时插入 index 1（max(len-1,0)）。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("C:\\D", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 3);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\B")
            );
            assert_eq!(
                pages.trusted_locations_item(1, cx).as_deref(),
                Some("C:\\D")
            );
            assert_eq!(
                pages.trusted_locations_item(2, cx).as_deref(),
                Some("C:\\A")
            );
        }

        // Apply 持久化到 trusted_paths，explicit 保持空；mark_saved 后清脏并清选中。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).trusted_locations_is_dirty(cx));
        assert_eq!(pages_entity.read(cx).trusted_locations_selected(cx), None);
        assert_eq!(
            persisted_trusted_paths(cx),
            json!(["C:\\B", "C:\\D", "C:\\A"])
        );
        assert_eq!(persisted_explicit_paths(cx), json!([]));

        // 草稿移动后放弃恢复已保存顺序。
        window.click("settings-trusted-locations-row-1", cx);
        window.render_frame(cx);
        window.click("settings-trusted-locations-up", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\D")
            );
            assert!(pages.trusted_locations_is_dirty(cx));
        }
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("trusted-locations", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.trusted_locations_is_dirty(cx));
            assert_eq!(pages.trusted_locations_selected(cx), None);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\B")
            );
            assert_eq!(
                pages.trusted_locations_item(1, cx).as_deref(),
                Some("C:\\D")
            );
            assert_eq!(
                pages.trusted_locations_item(2, cx).as_deref(),
                Some("C:\\A")
            );
        }
    })
    .unwrap();

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_trusted_locations_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.trusted_locations_len(cx), 3);
        assert_eq!(pages.trusted_locations_selected(cx), None);
        assert!(!pages.trusted_locations_is_dirty(cx));
        assert_eq!(
            pages.trusted_locations_item(0, cx).as_deref(),
            Some("C:\\B")
        );
        assert_eq!(
            pages.trusted_locations_item(1, cx).as_deref(),
            Some("C:\\D")
        );
        assert_eq!(
            pages.trusted_locations_item(2, cx).as_deref(),
            Some("C:\\A")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn trusted_locations_explicit_store_routing_merge_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_trusted_locations_window(cx, 1040., 800., "explicit");
    // 向 explicit_trusted_paths 预置一条明确信任路径后重载。
    {
        let application =
            cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
        let service = application.settings_service();
        service
            .set_raw(
                "idea.settings.trusted-locations.explicit_trusted_paths",
                SettingScope::Application,
                json!(["C:\\Explicit"]),
            )
            .expect("写入 explicit 存储");
        assert!(
            service
                .set_raw(
                    "idea.settings.trusted-locations.trusted_paths",
                    SettingScope::Application,
                    json!([1, 2])
                )
                .is_err()
        );
    }
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("trusted-locations", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 1);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\Explicit")
            );
            assert!(!pages.trusted_locations_is_dirty(cx));
        }

        // 新增路径进入用户管理存储；existing explicit 留在 explicit 存储。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("C:\\New", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.trusted_locations_len(cx), 2);
            assert_eq!(
                pages.trusted_locations_item(0, cx).as_deref(),
                Some("C:\\New")
            );
            assert_eq!(
                pages.trusted_locations_item(1, cx).as_deref(),
                Some("C:\\Explicit")
            );
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted_trusted_paths(cx), json!(["C:\\New"]));
        assert_eq!(persisted_explicit_paths(cx), json!(["C:\\Explicit"]));
        assert!(!pages_entity.read(cx).trusted_locations_is_dirty(cx));

        // 移除 explicit 路径并 Apply：只更新 explicit 存储为空。
        window.click("settings-trusted-locations-row-1", cx);
        window.render_frame(cx);
        window.click("settings-trusted-locations-remove", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted_trusted_paths(cx), json!(["C:\\New"]));
        assert_eq!(persisted_explicit_paths(cx), json!([]));
        assert_eq!(pages_entity.read(cx).trusted_locations_len(cx), 1);
        assert_eq!(
            pages_entity
                .read(cx)
                .trusted_locations_item(0, cx)
                .as_deref(),
            Some("C:\\New")
        );

        // 遮罩点击关闭对话框且不改变列表。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        let path_input = pages_entity
            .read(cx)
            .trusted_locations_input("dialog_path", cx)
            .expect("路径输入");
        path_input.update(cx, |input, cx| input.set_value("C:\\Ignored", window, cx));
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-backdrop", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).trusted_locations_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).trusted_locations_len(cx), 1);
    })
    .unwrap();
}

#[gpui_kit::test]
fn trusted_locations_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/trusted-locations.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_trusted_locations_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("trusted-locations")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-trusted-locations-page")
            .expect("受信任位置页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |id: &'static str| rel_bounds(window, ox, oy, id);
        assert_eq!(rel("settings-trusted-locations-title"), (0., 1., 596., 17.));
        assert_eq!(rel("settings-trusted-locations-box"), (0., 29., 596., 511.));
        assert_eq!(
            rel("settings-trusted-locations-toolbar"),
            (1., 30., 594., 25.)
        );
        assert_eq!(rel("settings-trusted-locations-add"), (2., 30., 24., 24.));
        assert_eq!(
            rel("settings-trusted-locations-remove"),
            (28., 30., 24., 24.)
        );
        assert_eq!(rel("settings-trusted-locations-up"), (54., 30., 24., 24.));
        assert_eq!(rel("settings-trusted-locations-down"), (80., 30., 24., 24.));
        let empty = rel("settings-trusted-locations-empty");
        assert_eq!((empty.1, empty.3), (212., 16.));
        assert!((empty.0 + empty.2 / 2. - 298.).abs() <= 1.0);

        // 新建位置对话框 380×136 与路径输入框。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-trusted-locations-dialog"),
            (108., 132., 380., 136.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-trusted-locations-dialog-path"),
            (121., 169., 354., 28.)
        );
        window.click("settings-trusted-locations-dialog-cancel", cx);
        window.render_frame(cx);

        // 新增一行后：列表区顶 4px，行高 24、内宽 594。
        window.click("settings-trusted-locations-add", cx);
        window.render_frame(cx);
        window.click("settings-trusted-locations-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-trusted-locations-row-0"),
            (1., 59., 594., 24.)
        );
    })
    .unwrap();
}
