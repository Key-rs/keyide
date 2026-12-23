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

fn add_date_format_window(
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
            view.select_page("system-settings.date-format", true, cx)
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

fn open_date_format_window(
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
        "keyide-settings-date-format-{}-{tag}",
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
    add_date_format_window(cx, width, height)
}

fn set_pattern(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    text: &str,
) {
    let input = pages_entity.read_with(cx, |pages, cx| pages.date_format_input(cx));
    cx.update_window(handle, |_, window, cx| {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
        window.render_frame(cx);
        window.render_frame(cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn date_format_page_controls_defaults_linkage_validation_apply_persist_and_reset(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity) = open_date_format_window(cx, 1040., 760., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-date-format-page").is_some());
        for id in [
            "settings-date-format-override",
            "settings-date-format-field",
            "settings-date-format-use24",
            "settings-date-format-preview",
            "settings-date-format-pretty",
            "settings-date-format-pretty-comment",
        ] {
            assert!(window.try_find(id).is_some(), "缺少日期格式页控件 {id}");
        }
        // 默认值对齐 DateTimeFormatManager：不覆盖系统格式、24 小时制、dd MMM yyyy、美化格式开启。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            !pages.date_format_override(cx)
                && pages.date_format_use_24(cx)
                && pages.date_format_pretty(cx)
                && !pages.date_format_is_dirty(cx)
        }));
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.date_format_pattern(cx)),
            "dd MMM yyyy"
        );
        assert_eq!(
            window.find("settings-date-format-preview").label(),
            Some("31 12月 2100 23:59")
        );

        // 勾选覆盖系统格式后启用缩进组，切 12 小时制预览更新。
        window.click("settings-date-format-override", cx);
        window.render_frame(cx);
        window.click("settings-date-format-use24", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.date_format_override(cx)
                && !pages.date_format_use_24(cx)
                && pages.date_format_is_dirty(cx)
        }));
        assert_eq!(
            window.find("settings-date-format-preview").label(),
            Some("31 12月 2100 11:59 下午")
        );

        // 含时间模式字母 → 实时校验错误 + Apply 被阻止。
        window.render_frame(cx);
    })
    .unwrap();
    set_pattern(cx, handle, &pages_entity, "yyyy HH");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let error = window
            .find("settings-date-format-error")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            error.contains("时间模式"),
            "时间模式字母应触发校验错误：{error}"
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("时间模式"),
            "Apply 应显示日期模式校验错误：{message}"
        );
        assert_eq!(
            view.read(cx).error_page(),
            Some("system-settings.date-format")
        );
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert!(
        settings
            .get_raw("idea.settings.system-settings.date-format.date_format_pattern")
            .map(|value| value.as_str() != Some("yyyy HH"))
            .unwrap_or(true),
        "非法日期模式不得落盘"
    );

    // 带引号的有效模式 + 关闭美化格式 → Apply 持久化。
    set_pattern(cx, handle, &pages_entity, "yyyy'年'MM'月'dd'日'");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-date-format-preview").label(),
            Some("2100年12月31日 11:59 下午")
        );
        assert!(window.try_find("settings-date-format-error").is_none());
        window.click("settings-date-format-pretty", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).date_format_is_dirty(cx));
    });
    for (key, expected) in [
        ("override_system_date_format", "true"),
        ("use_24_hour_time", "false"),
        ("date_format_pattern", "yyyy'年'MM'月'dd'日'"),
        ("pretty_formatting", "false"),
    ] {
        let raw = settings
            .get_raw(&format!("idea.settings.system-settings.date-format.{key}"))
            .unwrap();
        let actual = match raw {
            keyide_platform::serde_json::Value::String(text) => text,
            keyide_platform::serde_json::Value::Bool(value) => value.to_string(),
            other => other.to_string(),
        };
        assert_eq!(actual, expected, "Apply 持久化 {key}");
    }

    // 放弃草稿恢复已保存值与输入框文本。
    set_pattern(cx, handle, &pages_entity, "dd.MM.yyyy");
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-date-format-pretty", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).date_format_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.date-format",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).date_format_is_dirty(cx));
        assert_eq!(
            pages_entity.read_with(cx, |pages, cx| pages.date_format_pattern(cx)),
            "yyyy'年'MM'月'dd'日'"
        );
        assert!(!pages_entity.read(cx).date_format_pretty(cx));
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_date_format_window(cx, 1040., 760.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(pages2.read(cx).date_format_override(cx));
        assert!(!pages2.read(cx).date_format_use_24(cx));
        assert!(!pages2.read(cx).date_format_pretty(cx));
        assert_eq!(
            pages2.read_with(cx, |pages, cx| pages.date_format_pattern(cx)),
            "yyyy'年'MM'月'dd'日'"
        );
    });
}

#[gpui_kit::test]
fn date_format_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.date-format.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_date_format_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-date-format-page")
            .expect("日期格式页")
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
        assert_eq!(rel("settings-date-format-override"), (0., 0., 16., 16.));
        assert_eq!(rel("settings-date-format-field"), (103., 29., 176., 28.));
        assert_eq!(rel("settings-date-format-use24"), (24., 69., 16., 16.));
        let preview = bounds("settings-date-format-preview");
        assert_eq!(
            (
                f32::from(preview.origin.x - page.origin.x),
                f32::from(preview.origin.y - page.origin.y),
                f32::from(preview.size.height)
            ),
            (24., 98., 15.)
        );
        assert_eq!(rel("settings-date-format-pretty"), (0., 133., 16., 16.));
        let comment = bounds("settings-date-format-pretty-comment");
        assert_eq!(
            (
                f32::from(comment.origin.x - page.origin.x),
                f32::from(comment.origin.y - page.origin.y),
                f32::from(comment.size.height)
            ),
            (24., 156., 15.)
        );
    })
    .unwrap();
}
