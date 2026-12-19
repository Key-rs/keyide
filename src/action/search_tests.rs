use super::*;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn candidates_flatten_the_action_search_tree_with_first_wins_dedup(cx: &mut TestAppContext) {
    // 走全装配 `crate::app::init` 而不是单调 `crate::action::install`：后者取不到面板
    // 注册表，窗口组退化成空槽，9 条 Activate* 就不在候选里——总数 29 的后半截就没了
    // （与 carrier.rs 现有测试同因）。候选总数 29 的数法（期望从表数、不从函数回算）：
    //   `catalog::entries` 的 22 条 Stub 里 1 条 `MENU_ONLY`（`ExportImportGroup`，
    //   catalog.rs:89）不进 ActionSearch；12·4 把 `SaveFileAsTemplate` 重判回
    //   `MENU_SEARCH`（原 `MENU_ONLY` 是按推测的空容器给的），它由 12·3 后的 28 增补进来；
    //   2A（切片 12·3）后 `FileExportGroup` 是 popup `Member::Group`（catalog.rs:204-209）——
    //   `tree` 对它产的是 `Node::Submenu` 节点不是叶子行，候选只收 `Node::Item`
    //   （组行进面板是平台 `GotoActionModel.java` 的 `isGroupAction()` 差形，本树暂不产，
    //   与裁定 R4 同源），⇒ 叶子 id 20 条（`ExportToHTML` 进、`FileExportGroup` 不进，
    //   `unverified:整组待抄` 10 个占位组共用但按 id 去重只算 1 条）；另加 9 条
    //   `Activate*ToolWindow`（`views::entries` 按 `plugin::Registry` 现算）。
    //   `shortcut_only` 共六条——kit 的 `ClosePanel`/`ToggleZoom`、12·2 的
    //   `GotoAction`（"查找操作"）与 P1.3c 的三条编辑器交互动作——位集全空，不进候选。
    //   ⇒ 20 + 9 = 29。
    cx.update(crate::app::init);
    cx.read(|cx| {
            let all = candidates(cx);
            assert_eq!(
                all.len(),
                39,
                "候选总数 39（20 叶子 + 15 条 Activate* + 恢复默认布局 + 构建/重新构建/清理），实测 {} 条",
                all.len()
            );
            let placeholder = all
                .iter()
                .find(|cand| cand.id.as_str() == "unverified:整组待抄")
                .expect("占位行该在候选里");
            assert_eq!(
                placeholder.group, "编辑(E)",
                "同一 id 在 10 个占位组里出现，组名取首次路径（EditMenu 是第一个占位组）"
            );
            assert_eq!(
                all.iter()
                    .filter(|cand| cand.id.as_str() == "unverified:整组待抄")
                    .count(),
                1,
                "同一 id 只留首次出现"
            );
            let recent = all
                .iter()
                .find(|cand| cand.id.as_str() == "RecentProjectListGroup")
                .expect("打开组该在候选里");
            assert_eq!(recent.title, "最近的项目(R)", "标题逐字取自 catalog.rs:61");
            assert_eq!(
                recent.group, "文件(F)",
                "FileOpenGroup 是非 popup 容器，摊平后组链只剩顶层"
            );
            assert!(!recent.enabled, "Stub 行照进候选，但恒灰（spec §1 全列）");
            let export = all
                .iter()
                .find(|cand| cand.id.as_str() == "ExportToHTML")
                .expect("导出子项该在候选里");
            assert_eq!(
                export.group, "文件(F) | 导出",
                "全仓唯一两段组链：顶层文件(F)（catalog.rs 的 FileMenu 组标题）+ popup 导出\
                 （FileExportGroup 的组标题），walk 用 \" | \" 连接——这是计划 12·1 预告的钉子，\
                 变异改连接符或丢嵌套 push 时全仓只有本条会红"
            );
            let terminal = all
                .iter()
                .find(|cand| cand.id.as_str() == "ActivateTerminalToolWindow")
                .expect("终端该在候选里");
            assert_eq!(
                terminal.title, "终端",
                "标题逐字取自 src/plugins/terminal.rs:18"
            );
            assert_eq!(terminal.group, "窗口(W)");
            assert!(terminal.enabled, "Live 行在候选里是可用的");
            // 12·4 重判的进榜钉子：`SaveFileAsTemplate` 位集由 `MENU_ONLY` 改回 `MENU_SEARCH`
            // 后（重判口径见 catalog.rs 的 `MENU_ONLY` 文档注释），候选里该多出这一条——
            // FileMenu 直接子项 ⇒ 组链单段，Stub 恒灰。期望三条都从表数，不从函数回算。
            let template = all
                .iter()
                .find(|cand| cand.id.as_str() == "SaveFileAsTemplate")
                .expect("12·4 重判后该进候选");
            assert_eq!(template.title, "将文件另存为模板(L)…");
            assert_eq!(
                template.group, "文件(F)",
                "FileMenu 直接子项，组链单段（与 OpenFile 同组）"
            );
            assert!(!template.enabled, "Stub 行照进候选，但恒灰（spec §1 全列）");
        });
}
