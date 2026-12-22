//! 结构面板（UIF-7 阶段 3r 起迁入 `keyide_ui::api::panels::structure`；根包保留薄出口与集成测试）。

#[allow(unused_imports)] // 根包过渡期薄出口（F-10 删除）
pub use keyide_ui::api::panels::structure::StructurePanel;

#[cfg(test)]
mod tests {
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext as _, TestAppContext};
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-structure-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[gpui_kit::test]
    fn structure_panel_lists_the_active_tab_outline_and_jumps_on_click(cx: &mut TestAppContext) {
        let root = temp_root("outline");
        let file = root.join("demo.rs");
        std::fs::write(
            &file,
            "struct Point {\n    x: i32,\n}\n\nfn main() {\n    let p = Point { x: 1 };\n    let _ = p;\n}\n",
        )
        .expect("写 Rust 文件");
        let handle = open(cx, &[PanelName("structure")]);
        let session = cx
            .update_window(handle, |_, window, cx| {
                let session = crate::workspace_session::editor(cx).expect("编辑器会话");
                let vfs = crate::workspace_runtime::active_project(cx)
                    .expect("工程")
                    .vfs()
                    .clone();
                session.update(cx, |session, cx| {
                    session
                        .open_file(&file, &vfs, window, cx)
                        .expect("打开文件");
                });
                session
            })
            .unwrap();
        // Tree-sitter 解析在后台任务执行；等待完成后再断言大纲与点击跳转。
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find(("structure-row", 0usize)).is_some(),
                "Structure 面板应显示大纲行"
            );
            window.click(("structure-row", 1usize), cx);
            window.render_frame(cx);
            let editor = session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .clone();
            let selected = editor.read(cx).selected_range();
            let text = std::fs::read_to_string(&file).expect("读文件");
            let main_start = text.find("main").expect("main 位置");
            assert_eq!(
                selected.start, main_start,
                "点击 main 大纲行应把光标放到符号名起点"
            );
        })
        .unwrap();
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn structure_panel_aggregates_markdown_injected_outline_and_jumps_to_host_offset(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("injected-markdown");
        let file = root.join("demo.md");
        let source = "# Outline Title\n\n```rust\npub fn injected_fn() -> i32 {\n    7\n}\n```\n";
        std::fs::write(&file, source).expect("写 Markdown 文件");
        let handle = open(cx, &[PanelName("structure")]);
        let session = cx
            .update_window(handle, |_, window, cx| {
                let session = crate::workspace_session::editor(cx).expect("编辑器会话");
                let vfs = crate::workspace_runtime::active_project(cx)
                    .expect("工程")
                    .vfs()
                    .clone();
                session.update(cx, |session, cx| {
                    session
                        .open_file(&file, &vfs, window, cx)
                        .expect("打开 Markdown 文件");
                });
                session
            })
            .unwrap();
        cx.run_until_parked();
        let (outline, highlights) = cx.read(|cx| {
            let snapshot = session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .syntax_snapshot();
            (snapshot.outline, snapshot.highlights)
        });
        assert!(
            outline
                .iter()
                .any(|symbol| symbol.name == "Outline Title" && symbol.detail.is_none()),
            "Markdown 标题应进入大纲: {outline:?}"
        );
        let injected = outline
            .iter()
            .find(|symbol| symbol.name == "injected_fn")
            .expect("注入 Rust 符号应进入聚合大纲");
        assert_eq!(injected.detail.as_deref(), Some("[rust]"));
        assert!(!highlights.is_empty(), "注入 Rust 高亮应聚合到宿主快照");

        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("structure-row", 0usize)).is_some());
            assert!(window.try_find(("structure-row", 1usize)).is_some());
            // 行顺序按宿主位置排序：标题第一、注入函数第二。
            window.click(("structure-row", 1usize), cx);
            window.render_frame(cx);
        })
        .unwrap();
        let selected = cx.read(|cx| {
            session
                .read(cx)
                .active_tab()
                .expect("活动标签")
                .editor()
                .read(cx)
                .selected_range()
        });
        assert_eq!(
            selected.start,
            source.find("injected_fn").expect("注入符号宿主偏移"),
            "点击注入大纲应定位到 Markdown 代码块内符号起点"
        );
        std::fs::remove_dir_all(root).ok();
    }
}
