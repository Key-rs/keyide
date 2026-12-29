use super::*;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn candidates_flatten_the_action_search_tree_with_first_wins_dedup(cx: &mut TestAppContext) {
    // 项目结构、终端等动作可见于多个菜单，命令面板只应保留第一次出现的分组。
    cx.update(crate::app::init);
    cx.read(|cx| {
        let all = candidates(cx);
        let mut seen = std::collections::HashSet::new();
        assert!(
            all.iter()
                .all(|candidate| seen.insert(candidate.id.as_str()))
        );
        let structure = all
            .iter()
            .find(|candidate| candidate.id.as_str() == "ShowProjectStructureSettings")
            .expect("项目结构应可搜到");
        assert_eq!(structure.group, "文件(F)");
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
        let template = all
            .iter()
            .find(|cand| cand.id.as_str() == "SaveFileAsTemplate")
            .expect("另存为模板是文件菜单动作");
        assert_eq!(template.group, "文件(F)");
        assert!(!template.enabled);
        assert!(
            all.iter()
                .all(|cand| cand.id.as_str() != "ExportImportGroup")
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
        // 工具窗口动作归在「视图 ▸ 工具窗口」，而非窗口管理菜单。
        assert_eq!(terminal.group, "视图(V) | 工具窗口(T)");
        assert!(terminal.enabled, "Live 行在候选里是可用的");
    });
}
