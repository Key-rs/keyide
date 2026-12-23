use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, point, px,
    size,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

const PREFIX: &str = "idea.settings.tools-actions-on-save";

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_actions_on_save_window(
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
            view.select_page("tools.actions-on-save", true, cx)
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

fn open_actions_on_save_window(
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
        "keyide-settings-actions-on-save-{}-{tag}",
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
    add_actions_on_save_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn node_label(window: &Window, id: &str) -> Option<String> {
    window
        .try_find(id.to_string())
        .and_then(|snapshot| snapshot.label().map(str::to_string))
}

fn persisted(cx: &mut gpui_kit::App, key: &str) -> Option<Value> {
    persisted_in_scope(cx, key, SettingScope::Project)
}

fn persisted_in_scope(cx: &mut gpui_kit::App, key: &str, scope: SettingScope) -> Option<Value> {
    let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
    project
        .settings_service()
        .get_raw_in(&format!("{PREFIX}.{key}"), scope)
        .expect("读取设置")
}

fn rel_bounds(window: &Window, origin_x: f32, origin_y: f32, id: &str) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id.to_string())
        .unwrap_or_else(|| panic!("缺少 {id}"))
        .bounds();
    (
        f32::from(b.origin.x) - origin_x,
        f32::from(b.origin.y) - origin_y,
        f32::from(b.size.width),
        f32::from(b.size.height),
    )
}

/// 与页面相同的真实文件类型解析：`FileTypeRegistry` 全部注册类型，过滤 `unknown`/空名，
/// 按名称忽略大小写排序后同名去重保留首个。
fn real_file_type_names(cx: &gpui_kit::App) -> Vec<String> {
    let registry = keyide_ui::api::language::file_types(cx);
    let mut descriptors: Vec<(String, String)> = registry
        .descriptors()
        .into_iter()
        .filter(|descriptor| descriptor.id != "unknown" && !descriptor.name.trim().is_empty())
        .map(|descriptor| (descriptor.name.trim().to_string(), descriptor.id))
        .collect();
    descriptors.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    let mut seen = std::collections::BTreeSet::new();
    descriptors
        .into_iter()
        .filter_map(|(name, _)| seen.insert(name.clone()).then_some(name))
        .collect()
}

fn assert_theme_color(actual: keyide_ui::api::kit::Hsla, expected: u32) {
    let rgba = keyide_ui::api::kit::Rgba::from(actual);
    let bytes = [rgba.r, rgba.g, rgba.b, rgba.a].map(|channel| (channel * 255.0).round() as i32);
    let want = [
        ((expected >> 24) & 0xff) as i32,
        ((expected >> 16) & 0xff) as i32,
        ((expected >> 8) & 0xff) as i32,
        (expected & 0xff) as i32,
    ];
    assert!(
        bytes
            .iter()
            .zip(want)
            .all(|(got, expected)| (*got - expected).abs() <= 1),
        "颜色不匹配: 实际 {bytes:?}, 期望 {want:?}"
    );
}

#[gpui_kit::test]
fn actions_on_save_defaults_file_types_menu_and_dark_tokens(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_actions_on_save_window(cx, 1040., 800., "defaults");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-actions-on-save-page").is_some());
        for id in [
            "settings-actions-on-save-box",
            "settings-actions-on-save-header",
            "settings-actions-on-save-header-line",
            "settings-actions-on-save-column-divider",
            "settings-actions-on-save-header-action",
            "settings-actions-on-save-header-activated",
            "settings-actions-on-save-autosave-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少保存时的操作页控件 {id}");
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-header-action").as_deref(),
            Some("操作")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-header-activated").as_deref(),
            Some("激活条件")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-autosave-link").as_deref(),
            Some("配置自动保存选项…")
        );
        // 旧通用页的 4 个臆造控件与「恢复已保存的值」按钮不再存在。
        assert!(
            window
                .try_find("settings-generic-page-tools.actions-on-save")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-generic-reset-tools.actions-on-save")
                .is_none()
        );

        // 6 行真实 provider/选项 + 标签/注释/右列标签。
        let row_labels = [
            "重新设置代码格式",
            "优化 import",
            "重新排列代码",
            "运行代码清理",
            "构建项目",
            "更新版权声明",
        ];
        for (index, label) in row_labels.iter().enumerate() {
            assert!(
                window
                    .try_find(format!("settings-actions-on-save-row-{index}"))
                    .is_some()
            );
            assert_eq!(
                node_label(window, &format!("settings-actions-on-save-label-{index}")).as_deref(),
                Some(*label),
                "第 {} 行标签",
                index + 1
            );
            let expected_activated = if index == 4 {
                "任何保存和外部更改"
            } else {
                "任何保存"
            };
            assert_eq!(
                node_label(
                    window,
                    &format!("settings-actions-on-save-activated-{index}")
                )
                .as_deref(),
                Some(expected_activated),
                "第 {} 行右列标签",
                index + 1
            );
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-activated-4-line-1").as_deref(),
            Some("任何保存和")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-activated-4-line-2").as_deref(),
            Some("外部更改")
        );

        // 行 1–5 有复选框；无版权配置时第 6 行无复选框，标签与缩进标签同 x，并显示注释。
        for index in 0..5 {
            assert!(
                window
                    .try_find(format!("settings-actions-on-save-checkbox-{index}"))
                    .is_some(),
                "缺少第 {} 行复选框",
                index + 1
            );
            assert_eq!(
                node_label(
                    window,
                    &format!("settings-actions-on-save-checkbox-{index}")
                )
                .as_deref(),
                Some("未勾选")
            );
        }
        assert!(
            window
                .try_find("settings-actions-on-save-checkbox-5")
                .is_none()
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-comment-3").as_deref(),
            Some("应用代码清理检查中的修正")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-comment-4").as_deref(),
            Some("运行/调试时未触发")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-comment-5").as_deref(),
            Some("未配置版权")
        );
        for index in [0usize, 1, 2] {
            assert!(
                window
                    .try_find(format!("settings-actions-on-save-comment-{index}"))
                    .is_none(),
                "默认不应有第 {} 行注释",
                index + 1
            );
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
            Some("所有文件类型")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-1").as_deref(),
            Some("所有文件类型")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-cleanup-profile").as_deref(),
            Some("项目配置文件")
        );
        // 默认未悬停，悬停链接不渲染（行 3/5 无真实目标，永不渲染）。
        for id in [
            "settings-actions-on-save-hover-link-0",
            "settings-actions-on-save-hover-link-3",
            "settings-actions-on-save-hover-link-5",
        ] {
            assert!(window.try_find(id).is_none(), "默认不应显示 {id}");
        }

        // 默认值。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_enabled", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_all_file_types", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_selected_file_types", cx)
                    .as_deref(),
                Some("")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_format_only_changed_lines", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("optimize_imports_enabled", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("optimize_imports_all_file_types", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.actions_on_save_value("rearrange_code", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_enabled", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_profile", cx)
                    .as_deref(),
                Some("")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_link_label", cx)
                    .as_deref(),
                Some("项目配置文件")
            );
            assert_eq!(
                pages.actions_on_save_value("build_project", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("update_copyright", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("copyright_configured", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(pages.actions_on_save_value("open_menu", cx), None);
            assert!(!pages.actions_on_save_is_dirty(cx));
        }

        // 深色（Islands Dark）主题令牌：页面使用这些令牌而非散落硬编码色值。
        let tokens = crate::theme::settings(cx);
        assert_theme_color(tokens.content_bg, 0x19_1A_1C_FF);
        assert_theme_color(tokens.border, 0x26_28_2C_FF);
        assert_theme_color(tokens.text, 0xD1_D3_D9_FF);
        assert_theme_color(tokens.text_secondary, 0x73_76_7C_FF);
        assert_theme_color(tokens.text_disabled, 0x4C_4F_56_FF);
        assert_theme_color(tokens.link, 0x71_A1_FE_FF);
        assert_theme_color(tokens.control_bg, 0x2B_2D_30_FF);
        assert_theme_color(tokens.control_border, 0x5A_5D_63_FF);
        assert_theme_color(tokens.checkbox_checked, 0x35_74_F0_FF);

        // 逐行复选框勾选→dirty / page_dirty，再勾选恢复不脏。
        for (index, key) in [
            (0usize, "reformat_enabled"),
            (1, "optimize_imports_enabled"),
            (2, "rearrange_code"),
            (3, "code_cleanup_enabled"),
            (4, "build_project"),
        ] {
            let checkbox = format!("settings-actions-on-save-checkbox-{index}");
            window.click(checkbox.clone(), cx);
            window.render_frame(cx);
            assert!(
                pages_entity.read(cx).actions_on_save_is_dirty(cx),
                "勾选第 {} 行应 dirty",
                index + 1
            );
            assert_eq!(
                pages_entity
                    .read(cx)
                    .actions_on_save_value(key, cx)
                    .as_deref(),
                Some("true")
            );
            let controller = view.read(cx).pages_controller();
            assert!(controller.borrow().page_dirty("tools.actions-on-save", cx));
            assert_eq!(node_label(window, &checkbox).as_deref(), Some("已勾选"));
            window.click(checkbox.clone(), cx);
            window.render_frame(cx);
            assert!(
                !pages_entity.read(cx).actions_on_save_is_dirty(cx),
                "回勾第 {} 行应恢复不脏",
                index + 1
            );
            assert_eq!(node_label(window, &checkbox).as_deref(), Some("未勾选"));
        }

        // 行 1 文件类型下拉：真实注册表条目、根/子复选框与链接文字联动、warning 注释。
        let expected_types = real_file_type_names(cx);
        assert!(
            !expected_types.is_empty(),
            "真实 FileTypeRegistry 应至少注册一个文件类型"
        );
        window.click("settings-actions-on-save-file-types-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("open_menu", cx)
                .as_deref(),
            Some("reformat_file_types")
        );
        assert!(
            window
                .try_find("settings-actions-on-save-file-types-menu")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-actions-on-save-menu-backdrop")
                .is_some()
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-root").as_deref(),
            Some("所有文件类型")
        );
        for (index, name) in expected_types.iter().enumerate() {
            let option = format!("settings-actions-on-save-file-type-option-{index}");
            assert!(
                window.try_find(option.clone()).is_some(),
                "缺少真实文件类型选项 {index} ({name})"
            );
            assert_eq!(
                node_label(window, option.as_str()).as_deref(),
                Some(name.as_str())
            );
        }
        // 取消根勾选：selected 保持空，链接文字变为「选择文件类型」。
        window.click("settings-actions-on-save-file-types-root", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_all_file_types", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_link_label", cx)
                .as_deref(),
            Some("选择文件类型")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
            Some("选择文件类型")
        );
        // 遮罩关闭菜单；勾选行 1 复选框后出现 warning 注释「未选择文件类型」。
        window.click_at(
            "settings-actions-on-save-menu-backdrop",
            point(px(4.), px(4.)),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).actions_on_save_value("open_menu", cx),
            None
        );
        window.click("settings-actions-on-save-checkbox-0", cx);
        window.render_frame(cx);
        assert_eq!(
            node_label(window, "settings-actions-on-save-comment-0").as_deref(),
            Some("未选择文件类型")
        );
        // 重新打开并勾选真实文件类型：链接文字变为「文件: {name}」，warning 消失。
        window.click("settings-actions-on-save-file-types-0", cx);
        window.render_frame(cx);
        window.click("settings-actions-on-save-file-type-option-0", cx);
        window.render_frame(cx);
        let first_type = expected_types[0].clone();
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
            Some(format!("文件: {first_type}").as_str())
        );
        assert!(
            window
                .try_find("settings-actions-on-save-comment-0")
                .is_none(),
            "选择文件类型后 warning 注释应消失"
        );
        if expected_types.len() >= 2 {
            window.click("settings-actions-on-save-file-type-option-1", cx);
            window.render_frame(cx);
            let selected_value = pages_entity
                .read(cx)
                .actions_on_save_value("reformat_selected_file_types", cx)
                .expect("已选文件类型");
            assert!(
                selected_value.contains(&expected_types[0])
                    && selected_value.contains(&expected_types[1]),
                "应同时选中两个真实文件类型: {selected_value}"
            );
            let first_sorted = selected_value.split(',').next().unwrap_or_default();
            assert_eq!(
                node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
                Some(format!("文件: {first_sorted}，其他 1 个").as_str())
            );
        }
        // 根重新勾选：all=true、selected 清空、链接文字回到「所有文件类型」。
        window.click("settings-actions-on-save-file-types-root", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_all_file_types", cx)
                .as_deref(),
            Some("true")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_selected_file_types", cx)
                .as_deref(),
            Some("")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
            Some("所有文件类型")
        );
        window.click_at(
            "settings-actions-on-save-menu-backdrop",
            point(px(4.), px(4.)),
            cx,
        );
        window.render_frame(cx);
        // 取消行 1 复选框，回到默认全未选状态（不脏）。
        window.click("settings-actions-on-save-checkbox-0", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).actions_on_save_is_dirty(cx));

        // 行 2 优化 import 下拉同样基于真实注册表；打开/关闭不改变其它行。
        window.click("settings-actions-on-save-file-types-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("open_menu", cx)
                .as_deref(),
            Some("optimize_imports_file_types")
        );
        assert!(
            window
                .try_find("settings-actions-on-save-file-type-option-0")
                .is_some()
        );
        window.click_at(
            "settings-actions-on-save-menu-backdrop",
            point(px(4.), px(4.)),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).actions_on_save_value("open_menu", cx),
            None
        );

        // 行 4 代码清理 profile 下拉：真实数据源当前只有「项目配置文件」一项。
        window.click("settings-actions-on-save-cleanup-profile", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("open_menu", cx)
                .as_deref(),
            Some("code_cleanup_profile")
        );
        assert!(
            window
                .try_find("settings-actions-on-save-cleanup-profile-menu")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-actions-on-save-cleanup-profile-option-project")
                .is_some()
        );
        window.click(
            "settings-actions-on-save-cleanup-profile-option-project",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).actions_on_save_value("open_menu", cx),
            None
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("code_cleanup_profile", cx)
                .as_deref(),
            Some("")
        );
        assert!(!pages_entity.read(cx).actions_on_save_is_dirty(cx));

        // 底部链接跳转到真实存在的 system-settings 分组页（页面必须为 clean，避免脏页确认）。
        window.click("settings-actions-on-save-autosave-link", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "system-settings");
    })
    .unwrap();
}

#[gpui_kit::test]
fn actions_on_save_apply_project_scope_discard_reopen_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_actions_on_save_window(cx, 1040., 800., "persist");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).actions_on_save_is_dirty(cx));

        let real_types = real_file_type_names(cx);
        assert!(!real_types.is_empty(), "真实文件类型注册表应非空");
        let first_type = real_types[0].clone();

        // 勾选 Reformat 并选择第一个真实文件类型。
        window.click("settings-actions-on-save-checkbox-0", cx);
        window.render_frame(cx);
        window.click("settings-actions-on-save-file-types-0", cx);
        window.render_frame(cx);
        window.click("settings-actions-on-save-file-types-root", cx);
        window.render_frame(cx);
        window.click("settings-actions-on-save-file-type-option-0", cx);
        window.render_frame(cx);
        window.click_at(
            "settings-actions-on-save-menu-backdrop",
            point(px(4.), px(4.)),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_all_file_types", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .actions_on_save_value("reformat_selected_file_types", cx)
                .as_deref(),
            Some(first_type.as_str())
        );

        // 勾选 Optimize / Rearrange / Cleanup / Build。
        for id in [
            "settings-actions-on-save-checkbox-1",
            "settings-actions-on-save-checkbox-2",
            "settings-actions-on-save-checkbox-3",
            "settings-actions-on-save-checkbox-4",
        ] {
            window.click(id, cx);
            window.render_frame(cx);
        }
        assert!(pages_entity.read(cx).actions_on_save_is_dirty(cx));

        // 旧通用页键（若当前仍注册）预置为 Application 值；新页不读取/不迁移/不删除。
        let old_key = "idea.settings.tools.actions-on-save.reformat";
        let old_wrote = {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            project
                .settings_service()
                .set_raw(old_key, SettingScope::Application, json!(true))
                .is_ok()
        };

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).actions_on_save_is_dirty(cx));

        assert_eq!(
            persisted(cx, "reformat_options"),
            Some(json!({
                "enabled": true,
                "all_file_types": false,
                "selected_file_types": [first_type],
                "format_only_changed_lines": false,
            }))
        );
        assert_eq!(
            persisted(cx, "optimize_imports_options"),
            Some(json!({
                "enabled": true,
                "all_file_types": true,
                "selected_file_types": [],
            }))
        );
        assert_eq!(persisted(cx, "rearrange_code"), Some(json!(true)));
        assert_eq!(
            persisted(cx, "code_cleanup_options"),
            Some(json!({
                "enabled": true,
                "profile": null,
            }))
        );
        assert_eq!(persisted(cx, "build_project"), Some(json!(true)));
        assert_eq!(persisted(cx, "update_copyright"), None);
        for key in [
            "reformat_options",
            "optimize_imports_options",
            "rearrange_code",
            "code_cleanup_options",
            "build_project",
            "update_copyright",
        ] {
            assert_eq!(
                persisted_in_scope(cx, key, SettingScope::Application),
                None,
                "Project 页不应写入 Application 作用域: {key}"
            );
        }
        if old_wrote {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            assert_eq!(
                project
                    .settings_service()
                    .get_raw_in(old_key, SettingScope::Application)
                    .expect("读取旧通用键"),
                Some(json!(true)),
                "旧通用键不应被新页迁移或删除"
            );
        }

        // 修改草稿后放弃：恢复已保存值、清脏、持久化不变。
        window.click("settings-actions-on-save-checkbox-0", cx);
        window.render_frame(cx);
        window.click("settings-actions-on-save-checkbox-2", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).actions_on_save_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("tools.actions-on-save", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.actions_on_save_is_dirty(cx));
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_enabled", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_all_file_types", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_selected_file_types", cx)
                    .as_deref(),
                Some(first_type.as_str())
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_link_label", cx)
                    .as_deref(),
                Some(format!("文件: {first_type}").as_str())
            );
            assert_eq!(
                pages.actions_on_save_value("rearrange_code", cx).as_deref(),
                Some("true")
            );
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-0").as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-2").as_deref(),
            Some("已勾选")
        );

        // schema 校验：非法形状/类型被拒绝。
        let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
        let service = project.settings_service();
        for (key, value) in [
            ("reformat_options", json!("bad")),
            ("reformat_options", json!({"enabled": "yes"})),
            ("reformat_options", json!({"all_file_types": 1})),
            (
                "reformat_options",
                json!({"selected_file_types": ["Rust", 1]}),
            ),
            (
                "reformat_options",
                json!({"format_only_changed_lines": "no"}),
            ),
            ("optimize_imports_options", json!([])),
            ("optimize_imports_options", json!({"enabled": 0})),
            (
                "optimize_imports_options",
                json!({"selected_file_types": "Rust"}),
            ),
            ("rearrange_code", json!("true")),
            ("code_cleanup_options", json!(false)),
            ("code_cleanup_options", json!({"enabled": 1})),
            ("code_cleanup_options", json!({"profile": 5})),
            ("build_project", json!(1)),
            ("update_copyright", json!("false")),
        ] {
            let full_key = format!("{PREFIX}.{key}");
            assert!(
                service
                    .set_raw(&full_key, SettingScope::Project, value.clone())
                    .is_err(),
                "非法值应被拒绝: {key} {value}"
            );
        }

        // 预置未知具名 profile：加载显示回退「项目配置文件」，草稿保留原名；选择真实
        // 「项目配置文件」后变脏，Apply 写回 null（源码 getSelectedProfile 回退语义）。
        service
            .set_raw(
                &format!("{PREFIX}.code_cleanup_options"),
                SettingScope::Project,
                json!({"enabled": false, "profile": "SomeProfile"}),
            )
            .expect("预置具名 profile");
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("tools.actions-on-save", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.actions_on_save_is_dirty(cx));
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_profile", cx)
                    .as_deref(),
                Some("SomeProfile")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_link_label", cx)
                    .as_deref(),
                Some("项目配置文件")
            );
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-cleanup-profile").as_deref(),
            Some("项目配置文件")
        );
        window.click("settings-actions-on-save-cleanup-profile", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-actions-on-save-cleanup-profile-option-project")
                .is_some()
        );
        window.click(
            "settings-actions-on-save-cleanup-profile-option-project",
            cx,
        );
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_profile", cx)
                    .as_deref(),
                Some("")
            );
            assert!(pages.actions_on_save_is_dirty(cx));
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted(cx, "code_cleanup_options"),
            Some(json!({"enabled": false, "profile": null}))
        );
        assert!(!pages_entity.read(cx).actions_on_save_is_dirty(cx));
    })
    .unwrap();

    // 重开窗口读回 Project 作用域持久化值。
    let (handle2, _view2, pages2) = add_actions_on_save_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let first_type = real_file_type_names(cx)
            .into_iter()
            .next()
            .expect("真实文件类型");
        let expected_reformat = format!("文件: {first_type}");
        {
            let pages = pages2.read(cx);
            assert!(!pages.actions_on_save_is_dirty(cx));
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_enabled", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_all_file_types", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_selected_file_types", cx)
                    .as_deref(),
                Some(first_type.as_str())
            );
            assert_eq!(
                pages
                    .actions_on_save_value("reformat_link_label", cx)
                    .as_deref(),
                Some(expected_reformat.as_str())
            );
            assert_eq!(
                pages
                    .actions_on_save_value("optimize_imports_enabled", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.actions_on_save_value("rearrange_code", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_enabled", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("code_cleanup_profile", cx)
                    .as_deref(),
                Some("")
            );
            assert_eq!(
                pages.actions_on_save_value("build_project", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .actions_on_save_value("update_copyright", cx)
                    .as_deref(),
                Some("false")
            );
        }
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-0").as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-1").as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-2").as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-3").as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-checkbox-4").as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            node_label(window, "settings-actions-on-save-file-types-0").as_deref(),
            Some(expected_reformat.as_str())
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn actions_on_save_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/tools.actions-on-save.png`（884×692，Islands Dark）。
    // 参考图侧栏 x286（页面 565 宽）；keyide 设置壳侧栏 255，页原点 (272,85)、页宽 596；
    // 右列 162 锚定右缘，左列内部 432（§4.4 换算坐标）。
    let (handle, view, _pages) = open_actions_on_save_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("tools.actions-on-save")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-actions-on-save-page")
            .expect("保存时的操作页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |id: &str| rel_bounds(window, ox, oy, id);

        // 表格盒 596×519（1px 边框）、表头 25（内容 24 + 底线 1）、列分隔线 (433,2,1,22)。
        assert_eq!(rel("settings-actions-on-save-box"), (0., 0., 596., 519.));
        assert_eq!(rel("settings-actions-on-save-header"), (1., 1., 594., 25.));
        assert_eq!(
            rel("settings-actions-on-save-header-line"),
            (1., 25., 594., 1.)
        );
        assert_eq!(
            rel("settings-actions-on-save-column-divider"),
            (433., 2., 1., 22.)
        );
        let action_header = rel("settings-actions-on-save-header-action");
        assert_eq!(
            (action_header.0, action_header.1, action_header.3),
            (9., 5., 16.)
        );
        let activated_header = rel("settings-actions-on-save-header-activated");
        assert_eq!(
            (activated_header.0, activated_header.1, activated_header.3),
            (441., 5., 16.)
        );

        // 6 行等行高 52，行盒 rel (1, 26+52i, 594, 52)；标签 rel x33、行顶+6。
        for index in 0..6usize {
            let row_top = 26. + 52. * index as f32;
            assert_eq!(
                rel(&format!("settings-actions-on-save-row-{index}")),
                (1., row_top, 594., 52.),
                "第 {} 行行盒",
                index + 1
            );
            let label = rel(&format!("settings-actions-on-save-label-{index}"));
            assert_eq!(
                (label.0, label.1, label.3),
                (33., row_top + 6., 16.),
                "第 {} 行标签位置",
                index + 1
            );
        }

        // 行 1–5 复选框 rel x9..24（16×16），行顶 +6；第 6 行无复选框。
        for index in 0..5usize {
            let row_top = 26. + 52. * index as f32;
            assert_eq!(
                rel(&format!("settings-actions-on-save-checkbox-{index}")),
                (9., row_top + 6., 16., 16.),
                "第 {} 行复选框",
                index + 1
            );
        }
        assert!(
            window
                .try_find("settings-actions-on-save-checkbox-5")
                .is_none()
        );

        // 注释 rel x33、行顶 +29（墨迹约 +32）：行 4/5/6 固定注释；行 6 空版权标签同 x33。
        for (index, expected) in [
            (3usize, "应用代码清理检查中的修正"),
            (4, "运行/调试时未触发"),
            (5, "未配置版权"),
        ] {
            let row_top = 26. + 52. * index as f32;
            let comment = rel(&format!("settings-actions-on-save-comment-{index}"));
            assert_eq!(
                (comment.0, comment.1, comment.3),
                (33., row_top + 29., 15.),
                "第 {} 行注释位置",
                index + 1
            );
            assert_eq!(
                node_label(window, &format!("settings-actions-on-save-comment-{index}")).as_deref(),
                Some(expected)
            );
        }
        let empty_copyright_label = rel("settings-actions-on-save-label-5");
        assert_eq!(
            (empty_copyright_label.0, empty_copyright_label.1),
            (33., 26. + 52. * 5. + 6.)
        );

        // 下拉链接：组件右缘 rel x424（Action 列内容右界，abs x696），箭头 16×16 位于
        // rel x408..424（墨迹 x412..419），行顶 +6。行 1/2/4 有下拉；行 3/5/6 无。
        for (id, arrow_id, row_index) in [
            (
                "settings-actions-on-save-file-types-0",
                "settings-actions-on-save-file-types-0-arrow",
                0usize,
            ),
            (
                "settings-actions-on-save-file-types-1",
                "settings-actions-on-save-file-types-1-arrow",
                1,
            ),
            (
                "settings-actions-on-save-cleanup-profile",
                "settings-actions-on-save-cleanup-profile-arrow",
                3,
            ),
        ] {
            let row_top = 26. + 52. * row_index as f32;
            let link = rel(id);
            assert_eq!(
                (link.0 + link.2, link.1, link.3),
                (424., row_top + 6., 16.),
                "下拉链接 {id} 右缘/高度"
            );
            assert!(link.0 < 408., "下拉文字应位于箭头左侧");
            assert_eq!(
                rel(arrow_id),
                (408., row_top + 6., 16., 16.),
                "下拉箭头 {arrow_id}"
            );
        }
        assert!(
            window
                .try_find("settings-actions-on-save-links-2")
                .is_none(),
            "行 3 无下拉/悬停链接"
        );
        assert!(
            window
                .try_find("settings-actions-on-save-links-4")
                .is_none(),
            "行 5 无下拉/悬停链接（不渲染假编译器设置跳转）"
        );

        // 右列标签 rel x441（右列内距 8）、行顶 +6；行 5 两行行距 17。
        for index in [0usize, 1, 2, 3, 5] {
            let row_top = 26. + 52. * index as f32;
            let activated = rel(&format!("settings-actions-on-save-activated-{index}"));
            assert_eq!(
                (activated.0, activated.1, activated.3),
                (441., row_top + 6., 16.),
                "第 {} 行右列标签",
                index + 1
            );
        }
        let build_row_top = 26. + 52. * 4.;
        let line1 = rel("settings-actions-on-save-activated-4-line-1");
        let line2 = rel("settings-actions-on-save-activated-4-line-2");
        assert_eq!((line1.0, line1.1, line1.3), (441., build_row_top + 6., 17.));
        assert_eq!(
            (line2.0, line2.1, line2.3),
            (441., build_row_top + 6. + 17., 17.)
        );

        // 默认无悬停链接；空版权行/无真实目标行不渲染假链接。
        for id in [
            "settings-actions-on-save-hover-link-0",
            "settings-actions-on-save-hover-link-3",
            "settings-actions-on-save-hover-link-5",
        ] {
            assert!(window.try_find(id).is_none(), "默认不应渲染 {id}");
        }

        // 底部链接：左 rel x0（字形左 bearing 1）、行盒顶 rel y523（表底 519 + 4），高 16。
        let autosave = rel("settings-actions-on-save-autosave-link");
        assert_eq!((autosave.0, autosave.1, autosave.3), (0., 523., 16.));
        assert!(autosave.1 >= 519., "底部链接不得与表格盒重叠");
        assert_eq!(
            node_label(window, "settings-actions-on-save-autosave-link").as_deref(),
            Some("配置自动保存选项…")
        );
    })
    .unwrap();
}
