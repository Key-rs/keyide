use super::*;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn candidates_flatten_the_action_search_tree_with_first_wins_dedup(cx: &mut TestAppContext) {
    // 全装配后命令面板候选 = 526 条：12 组 IDEA Community 递归菜单里 507 个可搜索叶子动作
    // （全部 MENU_SEARCH，去重后 507）+ 非菜单动作（编辑器/构建/重置布局等）+ 窗口组成员。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let all = candidates(cx);
        assert_eq!(
            all.len(),
            526,
            "候选总数 526（507 菜单叶子 + 其余可搜索入口 + 窗口组成员），实测 {} 条",
            all.len()
        );
        assert!(
            all.iter()
                .all(|cand| !cand.id.as_str().starts_with("unverified:")),
            "取消占位合成行后候选里不得再有 unverified: id"
        );
        assert!(
            all.iter().all(|cand| !cand.title.contains("待抄")),
            "候选标题里不得再出现（成员待抄）"
        );
        let open = all
            .iter()
            .find(|cand| cand.id.as_str() == "OpenFile")
            .expect("打开(O)… 该在候选里");
        assert_eq!(open.title, "打开(O)…");
        assert_eq!(open.group, "文件(F)");
        assert!(open.enabled, "OpenFile 是 Live（打开文件夹）");
        let export = all
            .iter()
            .find(|cand| cand.id.as_str() == "ExportToHTML")
            .expect("导出子项该在候选里");
        assert_eq!(
            export.group, "文件(F) | 导出",
            "两段组链：顶层文件(F) + popup 导出（FileExportGroup 标题）"
        );
        assert!(!export.enabled, "ExportToHTML 仍为 Stub（深层后端未接线）");
        assert!(
            all.iter()
                .all(|cand| cand.id.as_str() != "SaveFileAsTemplate"
                    && cand.id.as_str() != "ExportImportGroup"),
            "子菜单组本身不再是叶子候选"
        );
        let prune = all
            .iter()
            .find(|cand| cand.id.as_str() == "LocalHistory.ShowProjectHistory")
            .expect("本地历史子动作该在候选里");
        assert_eq!(prune.group, "文件(F) | 本地历史记录(H)");
        assert!(prune.enabled, "本地历史子动作已接真实窗口服务（Live）");
        let terminal = all
            .iter()
            .find(|cand| cand.id.as_str() == "ActivateTerminalToolWindow")
            .expect("终端该在候选里");
        assert_eq!(terminal.title, "终端");
        // R2-07：View ▸ 工具窗口(T) 与 窗口(W) 共享同一批工具窗动作，first-wins 归到先出现的
        // 「视图(V) | 工具窗口(T)」；窗口菜单仍保留同一成员（见 catalog 窗口组断言）。
        assert_eq!(terminal.group, "视图(V) | 工具窗口(T)");
        assert!(terminal.enabled, "Live 行在候选里是可用的");
    });
}
