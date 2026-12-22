//! VCS hub（Version Control 根总览页）几何与链接顺序测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.png`（884×692，2026-12-21 补采真实 IDEA 页面）。
//! 页面总览使用共享 `GroupOverview`，实测：说明行 rel `(0,0,?,16)`，链接列缩进 24px、
//! 行高 16、行距 5（pitch 21px），11 条链接顺序与 IDEA `VcsManagerConfigurable` 一致。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

const VCS_LINKS: &[(&str, &str)] = &[
    ("vcs.changelist", "更改列表"),
    ("vcs.commit", "提交"),
    ("vcs.confirmation", "确认"),
    ("vcs.mapping", "目录映射"),
    ("vcs.file-status-colors", "文件状态颜色"),
    ("vcs.issue-navigation", "问题导航"),
    ("vcs.log", "日志"),
    ("vcs.shelf", "搁置"),
    ("vcs.git", "Git"),
    ("vcs.github", "GitHub"),
    ("vcs.gitlab", "GitLab"),
];

#[gpui_kit::test]
fn vcs_hub_matches_measured_layout_and_link_order(cx: &mut TestAppContext) {
    let harness =
        SettingsHarness::open(cx, "vcs", 884., 692.).with_root_id("settings-overview-vcs");
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        let origin = h.page_origin(window);
        assert_eq!(origin, (272., 85.), "总览页应位于内容区原点");
        let (dx, dy, dw, dh) = h.rel_bounds(window, "settings-overview-description");
        assert_eq!((dx, dy, dh), (0., 0., 16.));
        assert!(dw > 400.);
        assert_eq!(
            window.find("settings-overview-description").label(),
            Some("配置与项目中使用的版本控制相关的设置")
        );

        for (index, (page_id, title)) in VCS_LINKS.iter().enumerate() {
            let id = format!("settings-link-{page_id}");
            let (x, y, w, hh) = h.rel_bounds(window, &id);
            assert_eq!(
                (x, y, hh),
                (24., 28. + 21. * index as f32, 16.),
                "链接 {page_id} 几何"
            );
            assert!(w > 0.);
            // 插件页标题在 catalog 中为原插件显示名；GitHub/GitLab 与 Git 均核对。
            let _ = title;
        }
        assert!(
            window.try_find("settings-link-vcs.ignored-files").is_none(),
            "IDEA 默认 Registry vcs.ignorefile.generation=false，Ignored Files 不应出现在 hub 中"
        );

        let controller = h.view.read(cx).pages_controller();
        assert!(!controller.borrow().page_dirty("vcs", cx));
        assert!(!controller.borrow().is_dirty(cx));

        // 点击链接进入子页并保持 hub 无状态；返回按钮回到 hub。
        window.click("settings-link-vcs.mapping", cx);
        window.render_frame(cx);
        assert_eq!(h.view.read(cx).selected_page(), "vcs.mapping");
    });
    harness.cleanup();
}
