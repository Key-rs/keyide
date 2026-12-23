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

fn add_editor_console_window(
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
            view.select_page("editor.general.console", true, cx)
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

fn open_editor_console_window(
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
        "keyide-settings-editor-console-{}-{tag}",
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
    add_editor_console_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.editor.general.console.{field}")
}

fn set_input(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let input = pages
        .read(cx)
        .editor_console_input(field, cx)
        .unwrap_or_else(|| panic!("缺少 editor.general.console 输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn input_value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .editor_console_input(field, cx)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default()
}

fn add_pattern(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    add_id: &'static str,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    window.click(add_id, cx);
    window.render_frame(cx);
    set_input(pages, "dialog", value, window, cx);
    window.render_frame(cx);
    window.click("settings-console-dialog-ok", cx);
    window.render_frame(cx);
}

fn rel_bounds(
    window: &Window,
    origin_x: f32,
    origin_y: f32,
    id: &'static str,
) -> (f32, f32, f32, f32) {
    let bounds = window
        .try_find(id)
        .unwrap_or_else(|| panic!("缺少 {id}"))
        .bounds();
    (
        f32::from(bounds.origin.x) - origin_x,
        f32::from(bounds.origin.y) - origin_y,
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
}

fn label_of(window: &Window, id: &'static str) -> Option<String> {
    window
        .try_find(id)
        .and_then(|node| node.label().map(str::to_string))
}

#[gpui_kit::test]
fn editor_console_page_controls_defaults_linkage_encoding_fold_lists(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_editor_console_window(cx, 1040., 800., "controls");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.general.console")
        }),
        Some(582.)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for id in [
            "settings-console-page",
            "settings-console-row-soft-wraps",
            "settings-console-soft-wraps",
            "settings-console-soft-wraps-label",
            "settings-console-history-label",
            "settings-console-history-limit",
            "settings-console-override-cycle",
            "settings-console-override-cycle-label",
            "settings-console-cycle-size",
            "settings-console-kb-label",
            "settings-console-encoding-label",
            "settings-console-encoding",
            "settings-console-fold-title",
            "settings-console-fold-box",
            "settings-console-fold-toolbar",
            "settings-console-fold-add",
            "settings-console-fold-remove",
            "settings-console-fold-edit",
            "settings-console-fold-list",
            "settings-console-fold-empty",
            "settings-console-exceptions-title",
            "settings-console-exceptions-box",
            "settings-console-exceptions-toolbar",
            "settings-console-exceptions-add",
            "settings-console-exceptions-remove",
            "settings-console-exceptions-edit",
            "settings-console-exceptions-list",
            "settings-console-exceptions-empty",
        ] {
            assert!(window.try_find(id).is_some(), "缺少控制台页控件 {id}");
        }
        assert!(
            window
                .try_find("settings-generic-page-editor.general.console")
                .is_none()
        );

        // 默认值与空态（核心平台无 Java plugin 栈折叠规则，正/负列表均为空）。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("use_soft_wraps", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .editor_console_value("override_cycle_buffer_size", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_console_value("default_console_encoding", cx),
                Some(String::new())
            );
            assert_eq!(
                pages
                    .editor_console_value("encoding_display", cx)
                    .as_deref(),
                Some("<系统默认: UTF-8>")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some("[]")
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some("[]")
            );
            assert_eq!(
                pages.editor_console_value("positive_count", cx).as_deref(),
                Some("0")
            );
            assert_eq!(
                pages.editor_console_value("negative_count", cx).as_deref(),
                Some("0")
            );
            assert_eq!(pages.editor_console_value("selected_positive", cx), None);
            assert_eq!(pages.editor_console_value("selected_negative", cx), None);
            assert_eq!(
                pages.editor_console_value("dialog_open", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_console_value("encoding_open", cx).as_deref(),
                Some("false")
            );
            assert!(!pages.editor_console_is_dirty(cx));
        }
        assert_eq!(input_value(&pages_entity, "history", cx), "300");
        assert_eq!(input_value(&pages_entity, "cycle", cx), "1024");
        assert_eq!(
            label_of(window, "settings-console-fold-empty").as_deref(),
            Some("不折叠任何内容")
        );
        assert_eq!(
            label_of(window, "settings-console-exceptions-empty").as_deref(),
            Some("无异常")
        );

        // 默认未勾选覆盖循环缓冲区：数值框禁用，点击无效。
        window.click("settings-console-cycle-size", cx);
        window.render_frame(cx);
        assert_eq!(input_value(&pages_entity, "cycle", cx), "1024");
        // 无选中行时 − / ✎ 禁用，点击无效。
        window.click("settings-console-fold-remove", cx);
        window.click("settings-console-fold-edit", cx);
        window.click("settings-console-exceptions-remove", cx);
        window.click("settings-console-exceptions-edit", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_open", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("positive_count", cx)
                .as_deref(),
            Some("0")
        );

        // 软换行复选框：切换即脏、再点回即净。
        window.click("settings-console-soft-wraps", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("use_soft_wraps", cx)
                .as_deref(),
            Some("true")
        );
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));
        window.click("settings-console-soft-wraps", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("use_soft_wraps", cx)
                .as_deref(),
            Some("false")
        );
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));

        // 历史大小字段按源码 isFieldModified 语义：trim 后解析整数比较，解析失败不脏。
        for clean in ["300 ", "0300", "abc", "300"] {
            set_input(&pages_entity, "history", clean, window, cx);
            window.render_frame(cx);
            assert!(
                !pages_entity.read(cx).editor_console_is_dirty(cx),
                "历史文本 {clean:?} 不应标脏"
            );
        }
        set_input(&pages_entity, "history", "301", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));
        set_input(&pages_entity, "history", "300", window, cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));

        // 覆盖循环缓冲区联动：勾选后数值框实时启用并可编辑，取消后禁用但保留文本；
        // 警告仅在勾选且数值 <=0 或 >20480 时显示。
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("override_cycle_buffer_size", cx)
                .as_deref(),
            Some("true")
        );
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));
        set_input(&pages_entity, "cycle", "0", window, cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, "settings-console-cycle-warning").as_deref(),
            Some("警告: 不受限的缓冲区大小会导致性能下降")
        );
        set_input(&pages_entity, "cycle", "20481", window, cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, "settings-console-cycle-warning").as_deref(),
            Some("警告: 过大的缓冲区大小会导致性能下降")
        );
        for no_warning in ["20480", "abc", ""] {
            set_input(&pages_entity, "cycle", no_warning, window, cx);
            window.render_frame(cx);
            assert!(
                window.try_find("settings-console-cycle-warning").is_none(),
                "循环大小 {no_warning:?} 不应显示警告"
            );
        }
        set_input(&pages_entity, "cycle", "5", window, cx);
        window.render_frame(cx);
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("override_cycle_buffer_size", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(input_value(&pages_entity, "cycle", cx), "5");
        // 数值字段即使未勾选覆盖也按源码参与脏态比较。
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));
        set_input(&pages_entity, "cycle", "1024", window, cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));
        // 取消勾选后警告隐藏，即使数值为 0。
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "cycle", "0", window, cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-console-cycle-warning").is_some());
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-console-cycle-warning").is_none());
        set_input(&pages_entity, "cycle", "1024", window, cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));

        // 默认编码下拉：系统默认 + 收藏夹/更多分隔 + 真实支持的 UTF-8 / ISO-8859-1。
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("encoding_open", cx)
                .as_deref(),
            Some("true")
        );
        for id in [
            "settings-console-encoding-menu",
            "settings-console-encoding-default",
            "settings-console-encoding-separator-favorites",
            "settings-console-encoding-option-UTF-8",
            "settings-console-encoding-separator-more",
            "settings-console-encoding-option-ISO-8859-1",
        ] {
            assert!(window.try_find(id).is_some(), "缺少编码下拉节点 {id}");
        }
        assert_eq!(
            label_of(window, "settings-console-encoding-default").as_deref(),
            Some("<系统默认: UTF-8>")
        );
        assert_eq!(
            label_of(window, "settings-console-encoding-separator-favorites").as_deref(),
            Some("收藏夹")
        );
        assert_eq!(
            label_of(window, "settings-console-encoding-separator-more").as_deref(),
            Some("更多")
        );
        // 点击下拉外遮罩关闭。
        window.click("settings-console-encoding-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("encoding_open", cx)
                .as_deref(),
            Some("false")
        );
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));

        // 选显式 UTF-8：即便与系统默认显示同一字符集也算修改。
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        window.click("settings-console-encoding-option-UTF-8", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .editor_console_value("default_console_encoding", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages
                    .editor_console_value("encoding_display", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages.editor_console_value("encoding_open", cx).as_deref(),
                Some("false")
            );
            assert!(pages.editor_console_is_dirty(cx));
        }
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        window.click("settings-console-encoding-option-ISO-8859-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("default_console_encoding", cx)
                .as_deref(),
            Some("ISO-8859-1")
        );
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        window.click("settings-console-encoding-default", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("default_console_encoding", cx),
                Some(String::new())
            );
            assert_eq!(
                pages
                    .editor_console_value("encoding_display", cx)
                    .as_deref(),
                Some("<系统默认: UTF-8>")
            );
            assert!(!pages.editor_console_is_dirty(cx));
        }

        // 正向折叠列表：+ 弹层（空串不可确认、错误提示、纯空格合法）、追加不排序。
        window.click("settings-console-fold-add", cx);
        window.render_frame(cx);
        for id in [
            "settings-console-dialog-layer",
            "settings-console-dialog-backdrop",
            "settings-console-dialog",
            "settings-console-dialog-title",
            "settings-console-dialog-prompt",
            "settings-console-dialog-input",
            "settings-console-dialog-error",
            "settings-console-dialog-cancel",
            "settings-console-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少折叠模式弹层节点 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("dialog_open", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_console_value("dialog_target", cx).as_deref(),
                Some("positive")
            );
            assert_eq!(
                pages.editor_console_value("dialog_editing", cx).as_deref(),
                Some("")
            );
        }
        assert_eq!(
            label_of(window, "settings-console-dialog-title").as_deref(),
            Some("折叠模式")
        );
        assert_eq!(
            label_of(window, "settings-console-dialog-prompt").as_deref(),
            Some("输入要折叠的控制台行的子字符串:")
        );
        assert_eq!(
            label_of(window, "settings-console-dialog-error").as_deref(),
            Some("控制台折叠规则字符串不能为空")
        );
        // 空输入时 OK 禁用：点击不关闭弹层。
        window.click("settings-console-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_open", cx)
                .as_deref(),
            Some("true")
        );
        // 纯空格合法（不 trim）。
        set_input(&pages_entity, "dialog", "  ", window, cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-console-dialog-error").is_none());
        window.click("settings-console-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("dialog_open", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_console_value("positive_count", cx).as_deref(),
                Some("1")
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_positive", cx)
                    .as_deref(),
                Some("0")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  "]).to_string().as_str())
            );
            assert!(pages.editor_console_is_dirty(cx));
        }
        assert!(window.try_find("settings-console-fold-row-0").is_some());
        assert!(window.try_find("settings-console-fold-empty").is_none());

        // 再添加一条：追加到末尾不排序，选中新行。
        add_pattern(
            &pages_entity,
            "settings-console-fold-add",
            "at foo.",
            window,
            cx,
        );
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("positive_count", cx).as_deref(),
                Some("2")
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_positive", cx)
                    .as_deref(),
                Some("1")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  ", "at foo."]).to_string().as_str())
            );
        }
        // ✎ 编辑：预填当前行文本，确认原地替换并保留同索引选中。
        window.click("settings-console-fold-row-1", cx);
        window.render_frame(cx);
        window.click("settings-console-fold-edit", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_editing", cx)
                .as_deref(),
            Some("1")
        );
        assert_eq!(input_value(&pages_entity, "dialog", cx), "at foo.");
        set_input(&pages_entity, "dialog", "BETA", window, cx);
        window.render_frame(cx);
        window.click("settings-console-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  ", "BETA"]).to_string().as_str())
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_positive", cx)
                    .as_deref(),
                Some("1")
            );
        }
        // 取消编辑不改列表。
        window.click("settings-console-fold-row-0", cx);
        window.render_frame(cx);
        window.click("settings-console-fold-edit", cx);
        window.render_frame(cx);
        assert_eq!(input_value(&pages_entity, "dialog", cx), "  ");
        set_input(&pages_entity, "dialog", "TMP", window, cx);
        window.render_frame(cx);
        window.click("settings-console-dialog-cancel", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_open", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("positive_patterns", cx)
                .as_deref(),
            Some(json!(["  ", "BETA"]).to_string().as_str())
        );
        // 遮罩点击取消添加。
        window.click("settings-console-fold-add", cx);
        window.render_frame(cx);
        window.click("settings-console-dialog-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_open", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("positive_count", cx)
                .as_deref(),
            Some("2")
        );
        // 双击行直接进入编辑。
        window.double_click("settings-console-fold-row-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_editing", cx)
                .as_deref(),
            Some("1")
        );
        assert_eq!(input_value(&pages_entity, "dialog", cx), "BETA");
        window.click("settings-console-dialog-cancel", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_open", cx)
                .as_deref(),
            Some("false")
        );

        // 负向异常列表独立增删，提示文案为负向。
        window.click("settings-console-exceptions-add", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("dialog_target", cx)
                .as_deref(),
            Some("negative")
        );
        assert_eq!(
            label_of(window, "settings-console-dialog-prompt").as_deref(),
            Some("输入不想折叠的控制台行的子字符串:")
        );
        set_input(&pages_entity, "dialog", "ignore", window, cx);
        window.render_frame(cx);
        window.click("settings-console-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_console_value("negative_count", cx).as_deref(),
                Some("1")
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_negative", cx)
                    .as_deref(),
                Some("0")
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some(json!(["ignore"]).to_string().as_str())
            );
        }

        // 删除选中行：选中回落同索引/末项，删空恢复空态。
        window.click("settings-console-fold-row-1", cx);
        window.render_frame(cx);
        window.click("settings-console-fold-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("positive_patterns", cx)
                .as_deref(),
            Some(json!(["  "]).to_string().as_str())
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("selected_positive", cx)
                .as_deref(),
            Some("0")
        );
        window.click("settings-console-fold-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("positive_patterns", cx)
                .as_deref(),
            Some("[]")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("selected_positive", cx),
            None
        );
        assert!(window.try_find("settings-console-fold-empty").is_some());
        window.click("settings-console-exceptions-row-0", cx);
        window.render_frame(cx);
        window.click("settings-console-exceptions-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_console_value("negative_patterns", cx)
                .as_deref(),
            Some("[]")
        );
        assert!(
            window
                .try_find("settings-console-exceptions-empty")
                .is_some()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_console_page_apply_persist_discard_reopen_clamp_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_editor_console_window(cx, 1040., 800., "apply");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-console-soft-wraps", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "history", "5000", window, cx);
        window.render_frame(cx);
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "cycle", "-5", window, cx);
        window.render_frame(cx);
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        window.click("settings-console-encoding-option-UTF-8", cx);
        window.render_frame(cx);
        add_pattern(&pages_entity, "settings-console-fold-add", "  ", window, cx);
        add_pattern(
            &pages_entity,
            "settings-console-fold-add",
            "at foo.",
            window,
            cx,
        );
        add_pattern(
            &pages_entity,
            "settings-console-exceptions-add",
            "ignore",
            window,
            cx,
        );
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_console_is_dirty(cx));
            assert_eq!(
                pages.editor_console_value("use_soft_wraps", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("override_cycle_buffer_size", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("default_console_encoding", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  ", "at foo."]).to_string().as_str())
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some(json!(["ignore"]).to_string().as_str())
            );
        }

        // 7 个 raw 键全部写入 Application 作用域（Project 层不写）。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        for (field, expected) in [
            ("use_soft_wraps", json!(true)),
            ("command_history_limit", json!(1000)),
            ("override_cycle_buffer_size", json!(true)),
            ("cycle_buffer_size_kb", json!(0)),
            ("default_console_encoding", json!("UTF-8")),
            ("positive_patterns", json!(["  ", "at foo."])),
            ("negative_patterns", json!(["ignore"])),
        ] {
            let key = storage_key(field);
            assert_eq!(
                service.get_raw(&key).unwrap(),
                expected,
                "raw 键 {key} 应持久化"
            );
            assert_eq!(
                service.get_raw_in(&key, SettingScope::Application).unwrap(),
                Some(expected.clone()),
                "raw 键 {key} 应位于 Application 作用域"
            );
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            assert_eq!(
                project
                    .settings_service()
                    .get_raw_in(&key, SettingScope::Project)
                    .unwrap(),
                None,
                "raw 键 {key} 不应写入 Project 作用域"
            );
        }
    })
    .unwrap();

    // Apply 后数值字段异步规范化回写为夹取后的已保存值并清脏。
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(input_value(&pages_entity, "history", cx), "1000");
        assert_eq!(input_value(&pages_entity, "cycle", cx), "0");
        assert!(!pages_entity.read(cx).editor_console_is_dirty(cx));

        // 修改所有控件后放弃草稿：恢复上次 Apply 的值，不改磁盘。
        window.click("settings-console-soft-wraps", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "history", "6000", window, cx);
        window.render_frame(cx);
        window.click("settings-console-override-cycle", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "cycle", "99", window, cx);
        window.render_frame(cx);
        window.click("settings-console-encoding", cx);
        window.render_frame(cx);
        window.click("settings-console-encoding-option-ISO-8859-1", cx);
        window.render_frame(cx);
        add_pattern(
            &pages_entity,
            "settings-console-fold-add",
            "temp",
            window,
            cx,
        );
        assert!(pages_entity.read(cx).editor_console_is_dirty(cx));

        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.general.console", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_console_is_dirty(cx));
            assert_eq!(
                pages.editor_console_value("use_soft_wraps", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("override_cycle_buffer_size", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("default_console_encoding", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  ", "at foo."]).to_string().as_str())
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some(json!(["ignore"]).to_string().as_str())
            );
            assert_eq!(pages.editor_console_value("selected_positive", cx), None);
            assert_eq!(pages.editor_console_value("selected_negative", cx), None);
            assert_eq!(
                pages.editor_console_value("dialog_open", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_console_value("encoding_open", cx).as_deref(),
                Some("false")
            );
        }
        assert_eq!(input_value(&pages_entity, "history", cx), "1000");
        assert_eq!(input_value(&pages_entity, "cycle", cx), "0");
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        assert_eq!(
            service
                .get_raw(&storage_key("command_history_limit"))
                .unwrap(),
            json!(1000)
        );
        assert_eq!(
            service.get_raw(&storage_key("positive_patterns")).unwrap(),
            json!(["  ", "at foo."])
        );
    })
    .unwrap();

    // 重开窗口读回持久化值。
    let (handle2, view2, pages2) = add_editor_console_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.editor_console_is_dirty(cx));
            assert_eq!(
                pages.editor_console_value("use_soft_wraps", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("override_cycle_buffer_size", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_console_value("default_console_encoding", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages
                    .editor_console_value("encoding_display", cx)
                    .as_deref(),
                Some("UTF-8")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["  ", "at foo."]).to_string().as_str())
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some(json!(["ignore"]).to_string().as_str())
            );
        }
        assert_eq!(input_value(&pages2, "history", cx), "1000");
        assert_eq!(input_value(&pages2, "cycle", cx), "0");

        // 预置未知编码与含空串/重复/乱序规则：加载过滤空串、排序保留重复、未知编码退化系统默认。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        service
            .set_raw(
                &storage_key("default_console_encoding"),
                SettingScope::Application,
                json!("BOGUS"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("positive_patterns"),
                SettingScope::Application,
                json!(["", "B", "a", "B"]),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("negative_patterns"),
                SettingScope::Application,
                json!(["", "keep"]),
            )
            .unwrap();
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.general.console", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.editor_console_is_dirty(cx));
            assert_eq!(
                pages.editor_console_value("default_console_encoding", cx),
                Some(String::new())
            );
            assert_eq!(
                pages
                    .editor_console_value("encoding_display", cx)
                    .as_deref(),
                Some("<系统默认: UTF-8>")
            );
            assert_eq!(
                pages
                    .editor_console_value("positive_patterns", cx)
                    .as_deref(),
                Some(json!(["a", "B", "B"]).to_string().as_str())
            );
            assert_eq!(
                pages
                    .editor_console_value("negative_patterns", cx)
                    .as_deref(),
                Some(json!(["keep"]).to_string().as_str())
            );
        }

        // 集合比较语义：重复添加已有项不标脏（源码 quirk）；删除重复回落不标脏。
        add_pattern(&pages2, "settings-console-fold-add", "B", window, cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.editor_console_value("positive_count", cx).as_deref(),
                Some("4")
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_positive", cx)
                    .as_deref(),
                Some("3")
            );
            assert!(!pages.editor_console_is_dirty(cx));
        }
        window.click("settings-console-fold-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.editor_console_value("positive_count", cx).as_deref(),
                Some("3")
            );
            assert_eq!(
                pages
                    .editor_console_value("selected_positive", cx)
                    .as_deref(),
                Some("2")
            );
            assert!(!pages.editor_console_is_dirty(cx));
        }

        // Apply 将展示列表的排序顺序写回（即使仅改标量）；未知编码 raw 未被改写。
        window.click("settings-console-soft-wraps", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages2.read(cx).editor_console_is_dirty(cx));
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        assert_eq!(
            service.get_raw(&storage_key("positive_patterns")).unwrap(),
            json!(["a", "B", "B"])
        );
        assert_eq!(
            service.get_raw(&storage_key("negative_patterns")).unwrap(),
            json!(["keep"])
        );
        assert_eq!(
            service
                .get_raw(&storage_key("default_console_encoding"))
                .unwrap(),
            json!("BOGUS")
        );

        // 历史下限夹取：-5 -> 0（循环缓冲区已由 -5 -> 0 覆盖）。
        set_input(&pages2, "history", "-5", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            service
                .get_raw(&storage_key("command_history_limit"))
                .unwrap(),
            json!(0)
        );

        // 非法数字文本按源码 isFieldModified：解析失败不脏、不写；合法且相同不脏。
        for clean in ["0 ", "000", "abc", "0"] {
            set_input(&pages2, "history", clean, window, cx);
            window.render_frame(cx);
            assert!(
                !pages2.read(cx).editor_console_is_dirty(cx),
                "历史文本 {clean:?} 不应标脏"
            );
        }
        set_input(&pages2, "history", "1", window, cx);
        window.render_frame(cx);
        assert!(pages2.read(cx).editor_console_is_dirty(cx));
        set_input(&pages2, "history", "0", window, cx);
        window.render_frame(cx);
        assert!(!pages2.read(cx).editor_console_is_dirty(cx));
        set_input(&pages2, "cycle", "abc", window, cx);
        window.render_frame(cx);
        assert!(!pages2.read(cx).editor_console_is_dirty(cx));
        set_input(&pages2, "cycle", "0", window, cx);
        window.render_frame(cx);

        // schema 严格按类型校验：非法写入被 set_raw 拒绝且不破坏已存值。
        for (field, invalid) in [
            ("use_soft_wraps", json!("yes")),
            ("command_history_limit", json!("300")),
            ("command_history_limit", json!(300.5)),
            ("override_cycle_buffer_size", json!(1)),
            ("cycle_buffer_size_kb", json!(true)),
            ("default_console_encoding", json!(1)),
            ("positive_patterns", json!(["ok", 2])),
            ("positive_patterns", json!("x")),
            ("negative_patterns", json!({"bad": true})),
        ] {
            let key = storage_key(field);
            assert!(
                service
                    .set_raw(&key, SettingScope::Application, invalid)
                    .is_err(),
                "非法类型写入 {key} 应被 schema 拒绝"
            );
        }
        assert_eq!(
            service.get_raw(&storage_key("positive_patterns")).unwrap(),
            json!(["a", "B", "B"])
        );
        assert_eq!(
            service
                .get_raw(&storage_key("command_history_limit"))
                .unwrap(),
            json!(0)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_console_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.general.console.png`（884×692，Isolated Dark）。
    let (handle, view, _pages) = open_editor_console_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.general.console")
        }),
        Some(582.)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-console-page")
            .expect("控制台页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (582., 679.)
        );
        let rel = |window: &Window, id: &'static str| rel_bounds(window, ox, oy, id);

        // 顶部 4 行控件绝对坐标（页面相对）。
        assert_eq!(
            rel(window, "settings-console-soft-wraps"),
            (0., 0., 16., 16.)
        );
        let soft_label = rel(window, "settings-console-soft-wraps-label");
        assert_eq!((soft_label.0, soft_label.1, soft_label.3), (24., 0., 16.));
        assert!(soft_label.2 > 0.);
        let history_label = rel(window, "settings-console-history-label");
        assert_eq!(
            (history_label.0, history_label.1, history_label.3),
            (0., 29., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-history-limit"),
            (193., 29., 66., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-override-cycle"),
            (0., 74., 16., 16.)
        );
        let override_label = rel(window, "settings-console-override-cycle-label");
        assert_eq!(
            (override_label.0, override_label.1, override_label.3),
            (24., 69., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-cycle-size"),
            (287., 69., 66., 28.)
        );
        let kb_label = rel(window, "settings-console-kb-label");
        assert_eq!((kb_label.0, kb_label.1, kb_label.3), (360., 69., 28.));
        let encoding_label = rel(window, "settings-console-encoding-label");
        assert_eq!(
            (encoding_label.0, encoding_label.1, encoding_label.3),
            (0., 109., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-encoding"),
            (108., 109., 191., 28.)
        );

        // 正向折叠面板（空态默认）。
        assert_eq!(
            rel(window, "settings-console-fold-title"),
            (0., 151., 582., 16.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-box"),
            (0., 169., 582., 239.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-toolbar"),
            (1., 170., 580., 25.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-add"),
            (2., 170., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-remove"),
            (28., 170., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-edit"),
            (54., 170., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-list"),
            (1., 195., 580., 212.)
        );
        let fold_empty = rel(window, "settings-console-fold-empty");
        assert_eq!((fold_empty.0, fold_empty.2, fold_empty.3), (1., 580., 16.));
        assert!((fold_empty.1 - 260.333).abs() <= 0.5);
        assert!(((fold_empty.0 + fold_empty.2 / 2.) - 291.).abs() <= 1.);
        assert_eq!(
            label_of(window, "settings-console-fold-empty").as_deref(),
            Some("不折叠任何内容")
        );

        // 负向异常面板（空态）。
        assert_eq!(
            rel(window, "settings-console-exceptions-title"),
            (0., 422., 582., 16.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-box"),
            (0., 440., 582., 239.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-toolbar"),
            (1., 441., 580., 25.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-add"),
            (2., 441., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-remove"),
            (28., 441., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-edit"),
            (54., 441., 24., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-exceptions-list"),
            (1., 466., 580., 212.)
        );
        let exceptions_empty = rel(window, "settings-console-exceptions-empty");
        assert_eq!(
            (exceptions_empty.0, exceptions_empty.2, exceptions_empty.3),
            (1., 580., 16.)
        );
        assert!((exceptions_empty.1 - 531.333).abs() <= 0.5);
        assert!(((exceptions_empty.0 + exceptions_empty.2 / 2.) - 291.).abs() <= 1.);
        assert_eq!(
            label_of(window, "settings-console-exceptions-empty").as_deref(),
            Some("无异常")
        );

        // 种子 12 条规则后：行盒 24px、行顶 inset 4、文本左内缩 1px，内部滚动容器存在，整页仍 582 宽。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        let seeded: Vec<String> = (0..12).map(|index| format!("rule-{index:02}")).collect();
        service
            .set_raw(
                &storage_key("positive_patterns"),
                SettingScope::Application,
                json!(seeded),
            )
            .unwrap();
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.general.console", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find("settings-console-fold-empty").is_none());
        assert_eq!(
            rel(window, "settings-console-fold-row-0"),
            (1., 199., 580., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-row-1"),
            (1., 223., 580., 24.)
        );
        assert_eq!(
            rel(window, "settings-console-fold-scroll"),
            (1., 195., 580., 212.)
        );
        assert_eq!(
            label_of(window, "settings-console-fold-row-0").as_deref(),
            Some("rule-00")
        );
        let page = window
            .try_find("settings-console-page")
            .expect("控制台页")
            .bounds();
        assert_eq!(f32::from(page.size.width), 582.);
        assert!(window.try_find("settings-scroll").is_some());

        // 「折叠模式」弹层在页面内且遮罩可点击取消。
        window.click("settings-console-fold-add", cx);
        window.render_frame(cx);
        for id in [
            "settings-console-dialog-backdrop",
            "settings-console-dialog",
            "settings-console-dialog-title",
            "settings-console-dialog-prompt",
            "settings-console-dialog-input",
            "settings-console-dialog-error",
            "settings-console-dialog-cancel",
            "settings-console-dialog-ok",
        ] {
            let bounds = rel(window, id);
            assert!(
                bounds.0 >= 0.
                    && bounds.1 >= 0.
                    && bounds.0 + bounds.2 <= 582.01
                    && bounds.1 + bounds.3 <= 679.01,
                "弹层节点 {id} 超出页面: {bounds:?}"
            );
        }
        assert_eq!(
            rel(window, "settings-console-dialog"),
            (91., 130., 400., 176.)
        );
        window.click("settings-console-dialog-backdrop", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-console-dialog").is_none());
        assert!(
            window
                .try_find("settings-console-dialog-backdrop")
                .is_none()
        );
    })
    .unwrap();
}
